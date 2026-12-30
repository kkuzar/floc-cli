mod budget;
mod catalog;
mod input;
mod scanner;

use crossbeam_channel::{bounded, Receiver, SendTimeoutError};
use scanner::{Language, Lines, Scanner};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::CString;
use std::fs::{File, Metadata};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const BUFFER_SIZE: usize = 64 << 10;
const SNIFF_SIZE: usize = 8 << 10;
const POLL: Duration = Duration::from_millis(50);
const USAGE: &str = "Usage: floc-rust --show-lang\n       floc-rust scan [--profile all|core-v1] [--language NAME] [--workers W] [--json] [--by-file]\n       [--manifest PATH | --tree] [--precheck] [--max-files N] [--verify] [ROOT]";

static CANCELLED: AtomicBool = AtomicBool::new(false);

extern "C" fn cancel(_: libc::c_int) {
    CANCELLED.store(true, Ordering::Relaxed);
}

fn cancelled() -> bool {
    CANCELLED.load(Ordering::Relaxed)
}

fn install_signals() -> io::Result<()> {
    // The handler only writes an atomic flag. Avoid restarting blocking reads.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = cancel as *const () as libc::sighandler_t;
        libc::sigemptyset(&mut action.sa_mask);
        if libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut()) != 0
            || libc::sigaction(libc::SIGTERM, &action, std::ptr::null_mut()) != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

struct Options {
    core: bool,
    forced: Option<&'static catalog::Rule>,
    root: PathBuf,
    manifest: Option<PathBuf>,
    tree: bool,
    json: bool,
    by_file: bool,
    precheck: bool,
    verify: bool,
    workers: usize,
    max_files: usize,
}

impl Options {
    fn parse() -> Result<Option<Self>, String> {
        let mut args = std::env::args_os().skip(1);
        let command = args.next();
        if matches!(
            command.as_deref().and_then(|s| s.to_str()),
            Some("-h" | "--help")
        ) {
            return Ok(None);
        }
        if command.as_deref().and_then(|s| s.to_str()) != Some("scan") {
            return Err("expected the scan command".into());
        }

        let mut options = Self {
            core: false,
            forced: None,
            root: ".".into(),
            manifest: None,
            tree: false,
            json: false,
            by_file: false,
            precheck: false,
            verify: false,
            workers: thread::available_parallelism().map_or(1, |n| n.get().min(4)),
            max_files: 250_000,
        };
        while let Some(arg) = args.next() {
            let Some(name) = arg.to_str() else {
                options.root = arg.into();
                if args.next().is_some() {
                    return Err("expected a single root after options".into());
                }
                break;
            };
            let (flag, inline) = name
                .split_once('=')
                .map_or((name, None), |(f, v)| (f, Some(v)));
            let mut value = || {
                inline
                    .map(Into::into)
                    .or_else(|| args.next())
                    .ok_or_else(|| format!("{flag} requires a value"))
            };
            match flag {
                "-h" | "--help" => return Ok(None),
                "--profile" => {
                    options.core = match value()?.to_str() {
                        Some("core-v1") => true,
                        Some("all") => false,
                        _ => return Err("expected all or core-v1".into()),
                    };
                }
                "--language" => {
                    let name = value()?;
                    options.forced =
                        Some(name.to_str().and_then(catalog::named).ok_or_else(|| {
                            format!("unknown language {name:?}, see --show-lang")
                        })?);
                }
                "--workers" | "--max-files" => {
                    let max = if flag == "--workers" { 8 } else { 500_000 };
                    let number = value()?
                        .to_str()
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|n| (1..=max).contains(n))
                        .ok_or_else(|| format!("{flag} requires an integer from 1 to {max}"))?;
                    if flag == "--workers" {
                        options.workers = number;
                    } else {
                        options.max_files = number;
                    }
                }
                "--manifest" => options.manifest = Some(value()?.into()),
                "--tree" if inline.is_none() => options.tree = true,
                "--json" if inline.is_none() => options.json = true,
                "--by-file" if inline.is_none() => options.by_file = true,
                "--precheck" if inline.is_none() => options.precheck = true,
                "--verify" if inline.is_none() => options.verify = true,
                "--" => {
                    if let Some(root) = args.next() {
                        options.root = root.into();
                    }
                    if args.next().is_some() {
                        return Err("expected a single root after options".into());
                    }
                    break;
                }
                _ if name.starts_with('-') => return Err(format!("unknown option: {name}")),
                _ => {
                    options.root = arg.into();
                    if args.next().is_some() {
                        return Err("expected a single root after options".into());
                    }
                    break;
                }
            }
        }
        if options.tree && options.manifest.is_some() {
            return Err("--manifest and --tree are mutually exclusive".into());
        }
        if options.core && options.forced.is_some() {
            return Err("--language requires the all profile".into());
        }
        Ok(Some(options))
    }
}

#[derive(Clone, Copy, Default, Serialize)]
struct Totals {
    files: u64,
    bytes: u64,
    #[serde(flatten)]
    lines: Lines,
}

fn add(left: &mut u64, right: u64) -> io::Result<()> {
    *left = left
        .checked_add(right)
        .ok_or_else(|| io::Error::other("count overflow"))?;
    Ok(())
}

impl Totals {
    fn merge(&mut self, other: Self) -> io::Result<()> {
        add(&mut self.files, other.files)?;
        add(&mut self.bytes, other.bytes)?;
        add(&mut self.lines.code, other.lines.code)?;
        add(&mut self.lines.comment, other.lines.comment)?;
        add(&mut self.lines.blank, other.lines.blank)
    }
}

#[derive(Clone, Copy)]
enum Skip {
    Language,
    Binary,
    Encoding,
    Nonregular,
    Error,
}

impl Skip {
    const ALL: [Self; 5] = [
        Self::Language,
        Self::Binary,
        Self::Encoding,
        Self::Nonregular,
        Self::Error,
    ];
    fn name(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Binary => "binary",
            Self::Encoding => "encoding",
            Self::Nonregular => "nonregular",
            Self::Error => "error",
        }
    }
}

enum Count {
    Skip(Skip),
    Text {
        language: &'static str,
        bytes: u64,
        lines: Lines,
        diagnostic: Option<(u64, &'static str)>,
    },
}

#[derive(Default)]
struct Worker {
    totals: BTreeMap<&'static str, Totals>,
    skipped: [u64; 5],
    rows: Vec<Row>,
}

struct Row {
    index: usize,
    language: &'static str,
    bytes: u64,
    lines: Lines,
}

#[derive(Serialize)]
struct FileRow<'a> {
    path: &'a str,
    language: &'static str,
    bytes: u64,
    #[serde(flatten)]
    lines: Lines,
}

fn extension(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').map(|(_, suffix)| suffix)
}

fn unsupported_extension(path: &str) -> bool {
    !matches!(extension(path), Some("go" | "rs" | "py" | "c") | None)
}

fn language(path: &str, prefix: &[u8]) -> Option<Language> {
    match extension(path) {
        Some("go") => Some(Language::Go),
        Some("rs") => Some(Language::Rust),
        Some("py") => Some(Language::Python),
        Some("c") => Some(Language::C),
        Some(_) => None,
        None => {
            let end = prefix.iter().position(|&b| b == b'\n');
            if end.is_none() && prefix.len() == SNIFF_SIZE {
                return None;
            }
            let first = &prefix[..end.unwrap_or(prefix.len())];
            let line = first.strip_suffix(b"\r").unwrap_or(first);
            match line {
                b"#!/usr/bin/python"
                | b"#!/usr/bin/python3"
                | b"#!/usr/bin/env python"
                | b"#!/usr/bin/env python3" => Some(Language::Python),
                _ => None,
            }
        }
    }
}

fn open_candidate(root: &File, path: &str) -> io::Result<Option<File>> {
    let mut directory: Option<File> = None;
    let mut components = path.split('/').peekable();
    while let Some(component) = components.next() {
        let name = CString::new(component).map_err(io::Error::other)?;
        let is_parent = components.peek().is_some();
        let base = directory.as_ref().unwrap_or(root);
        let flags = libc::O_RDONLY
            | libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if is_parent { libc::O_DIRECTORY } else { 0 };
        // Open each component relative to a validated directory descriptor.
        let fd = unsafe { libc::openat(base.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(libc::ELOOP | libc::ENOTDIR | libc::ENXIO) => Ok(None),
                _ => Err(error),
            };
        }
        let file = unsafe { File::from_raw_fd(fd) };
        if is_parent {
            directory = Some(file);
        } else {
            return if file.metadata()?.is_file() {
                Ok(Some(file))
            } else {
                Ok(None)
            };
        }
    }
    Err(io::Error::other("empty candidate path"))
}

fn same_file(before: &Metadata, after: &Metadata) -> bool {
    before.dev() == after.dev()
        && before.ino() == after.ino()
        && before.len() == after.len()
        && before.mtime() == after.mtime()
        && before.mtime_nsec() == after.mtime_nsec()
}

fn read_chunk(file: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    loop {
        input::check_cancelled()?;
        match file.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => return result,
        }
    }
}

fn count_once(
    file: &mut File,
    path: &str,
    buffer: &mut [u8],
    options: &Options,
) -> io::Result<Count> {
    let mut length = 0;
    while length < SNIFF_SIZE {
        let read = read_chunk(file, &mut buffer[length..SNIFF_SIZE])?;
        if read == 0 {
            break;
        }
        length += read;
    }
    let raw = &buffer[..length];
    if raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff") {
        return Ok(Count::Skip(Skip::Encoding));
    }
    if raw.contains(&0) {
        return Ok(Count::Skip(Skip::Binary));
    }
    let prefix = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    let rule = if options.core {
        language(path, prefix).and_then(|lang| catalog::named(lang.name()))
    } else {
        options.forced.or_else(|| catalog::detect(path, prefix))
    };
    let Some(rule) = rule else {
        return Ok(Count::Skip(Skip::Language));
    };
    let language = rule.name;
    let mut bytes = length as u64;
    let Some(native) = rule.native else {
        let mut scanner = catalog::Generic::default();
        let mut offset = length - prefix.len();
        loop {
            let consumed = scanner.feed(rule, &buffer[offset..length], false);
            buffer.copy_within(offset + consumed..length, 0);
            length -= offset + consumed;
            offset = 0;
            let n = read_chunk(file, &mut buffer[length..])?;
            if n == 0 {
                scanner.feed(rule, &buffer[..length], true);
                break;
            }
            length += n;
            add(&mut bytes, n as u64)?;
        }
        return Ok(Count::Text {
            language,
            bytes,
            lines: scanner.finish(),
            diagnostic: None,
        });
    };
    let mut diagnostic = None;
    let mut scanner = Scanner::new(native, |line, message| {
        if diagnostic.is_none() {
            diagnostic = Some((line, message));
        }
    });
    scanner.feed(prefix);
    loop {
        let length = read_chunk(file, buffer)?;
        if length == 0 {
            break;
        }
        add(&mut bytes, length as u64)?;
        scanner.feed(&buffer[..length]);
    }
    let lines = scanner.finish();
    Ok(Count::Text {
        language,
        bytes,
        lines,
        diagnostic,
    })
}

fn count_file(root: &File, path: &str, options: &Options, buffer: &mut [u8]) -> io::Result<Count> {
    if options.forced.is_none()
        && unsupported_extension(path)
        && (options.core || catalog::filename(path).is_none())
    {
        return Ok(Count::Skip(Skip::Language));
    }
    for attempt in 0..=usize::from(options.verify) {
        let first = open_candidate(root, path);
        let mut file = match first {
            Ok(Some(file)) => file,
            Ok(None) if attempt == 0 => return Ok(Count::Skip(Skip::Nonregular)),
            Ok(None) => break,
            Err(error) if attempt == 1 && error.kind() == io::ErrorKind::NotFound => break,
            Err(error) => return Err(error),
        };
        let before = if options.verify {
            Some(file.metadata()?)
        } else {
            None
        };
        let count = count_once(&mut file, path, buffer, options)?;
        if let Some(before) = before {
            let after = file.metadata()?;
            let current = open_candidate(root, path);
            let current = match current {
                Ok(Some(file)) => Some(file.metadata()?),
                Ok(None) => None,
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            if !same_file(&before, &after)
                || !current
                    .as_ref()
                    .is_some_and(|metadata| same_file(&before, metadata))
                || matches!(&count, Count::Text { bytes, .. } if *bytes != before.len())
            {
                continue;
            }
        }
        return Ok(count);
    }
    Err(io::Error::other("unstable file"))
}

fn consume(
    jobs: Receiver<usize>,
    root: &File,
    paths: &[Arc<str>],
    options: &Options,
) -> io::Result<Worker> {
    let mut buffer = vec![0; BUFFER_SIZE];
    let mut worker = Worker::default();
    while !cancelled() {
        let index = match jobs.recv_timeout(POLL) {
            Ok(index) => index,
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
        };
        let path = &paths[index];
        match count_file(root, path, options, &mut buffer) {
            Ok(Count::Skip(reason)) => add(&mut worker.skipped[reason as usize], 1)?,
            Ok(Count::Text {
                language,
                bytes,
                lines,
                diagnostic,
            }) => {
                if let Some((line, diagnostic)) = diagnostic {
                    eprintln!("{path}:{line}: {diagnostic}");
                }
                worker.totals.entry(language).or_default().merge(Totals {
                    files: 1,
                    bytes,
                    lines,
                })?;
                if options.by_file {
                    worker.rows.push(Row {
                        index,
                        language,
                        bytes,
                        lines,
                    });
                }
            }
            Err(_) if cancelled() => break,
            Err(error) => {
                eprintln!("{path}: {error}");
                add(&mut worker.skipped[Skip::Error as usize], 1)?;
            }
        }
    }
    Ok(worker)
}

fn scan(options: &Options, paths: &[Arc<str>]) -> io::Result<(Worker, bool)> {
    let root = File::open(&options.root)?;
    let (sender, receiver) = bounded(options.workers * 2);
    thread::scope(|scope| {
        let mut workers = Vec::new();
        let mut incomplete = false;
        for _ in 0..options.workers {
            let jobs = receiver.clone();
            let root = &root;
            match thread::Builder::new()
                .spawn_scoped(scope, move || consume(jobs, root, paths, options))
            {
                Ok(worker) => workers.push(worker),
                Err(error) => {
                    eprintln!("unable to start worker: {error}");
                    incomplete = true;
                    break;
                }
            }
        }
        drop(receiver);
        if !incomplete {
            'produce: for index in 0..paths.len() {
                while !cancelled() {
                    match sender.send_timeout(index, POLL) {
                        Ok(()) => continue 'produce,
                        Err(SendTimeoutError::Timeout(_)) => {}
                        Err(SendTimeoutError::Disconnected(_)) => {
                            incomplete = true;
                            break;
                        }
                    }
                }
                break;
            }
        }
        drop(sender);

        let mut merged = Worker::default();
        for handle in workers {
            match handle.join() {
                Ok(Ok(mut worker)) => {
                    for (language, subtotal) in worker.totals {
                        merged.totals.entry(language).or_default().merge(subtotal)?;
                    }
                    for (left, right) in merged.skipped.iter_mut().zip(worker.skipped) {
                        add(left, right)?;
                    }
                    merged.rows.append(&mut worker.rows);
                }
                Ok(Err(error)) => {
                    eprintln!("worker failed: {error}");
                    incomplete = true;
                }
                Err(_) => {
                    eprintln!("worker panicked");
                    incomplete = true;
                }
            }
        }
        if cancelled() {
            eprintln!("scan cancelled");
            incomplete = true;
        }
        incomplete |= merged.skipped[Skip::Error as usize] != 0;
        Ok((merged, incomplete))
    })
}

#[derive(Serialize)]
struct Report<'a> {
    candidates: usize,
    skipped: BTreeMap<&'static str, u64>,
    languages: BTreeMap<&'static str, Totals>,
    #[serde(skip_serializing_if = "Option::is_none")]
    files: Option<Vec<FileRow<'a>>>,
}

fn run(options: Options) -> io::Result<bool> {
    install_signals()?;
    let paths = input::discover(&options)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    if options.precheck {
        if options.json {
            writeln!(out, "{{\"candidates\":{}}}", paths.len())?;
        } else {
            writeln!(out, "{} candidates", paths.len())?;
        }
        out.flush()?;
        return Ok(false);
    }
    let (mut counts, incomplete) = scan(&options, &paths)?;
    counts
        .rows
        .sort_unstable_by(|a, b| paths[a.index].cmp(&paths[b.index]));
    let report = Report {
        candidates: paths.len(),
        skipped: Skip::ALL
            .into_iter()
            .zip(counts.skipped)
            .map(|(s, n)| (s.name(), n))
            .collect(),
        languages: counts.totals,
        files: options.by_file.then(|| {
            counts
                .rows
                .into_iter()
                .map(|row| FileRow {
                    path: &paths[row.index],
                    language: row.language,
                    bytes: row.bytes,
                    lines: row.lines,
                })
                .collect()
        }),
    };
    if options.json {
        serde_json::to_writer(&mut out, &report)?;
        writeln!(out)?;
    } else {
        writeln!(out, "Candidates\t{}", report.candidates)?;
        writeln!(out, "Language\tFiles\tBytes\tCode\tComment\tBlank")?;
        for (language, row) in report.languages {
            writeln!(
                out,
                "{language}\t{}\t{}\t{}\t{}\t{}",
                row.files, row.bytes, row.lines.code, row.lines.comment, row.lines.blank
            )?;
        }
        for (reason, count) in report.skipped {
            writeln!(out, "Skipped {reason}\t{count}")?;
        }
        if let Some(files) = report.files {
            writeln!(out, "Path\tLanguage\tBytes\tCode\tComment\tBlank")?;
            for row in files {
                writeln!(
                    out,
                    "{:?}\t{}\t{}\t{}\t{}\t{}",
                    row.path,
                    row.language,
                    row.bytes,
                    row.lines.code,
                    row.lines.comment,
                    row.lines.blank
                )?;
            }
        }
    }
    out.flush()?;
    Ok(incomplete)
}

fn main() -> ExitCode {
    if std::env::args_os().skip(1).eq(["--show-lang"]) {
        let mut out = io::stdout().lock();
        for row in catalog::TABLE.lines() {
            let mut fields = row.split('\t');
            if writeln!(
                out,
                "{}\t{}",
                fields.next().unwrap(),
                fields.next().unwrap()
            )
            .is_err()
            {
                return ExitCode::FAILURE;
            }
        }
        return ExitCode::SUCCESS;
    }
    budget::watch_memory();
    match Options::parse() {
        Ok(Some(options)) => match run(options) {
            Ok(incomplete) => ExitCode::from(u8::from(incomplete)),
            Err(error) => {
                eprintln!("floc-rust: {error}");
                ExitCode::FAILURE
            }
        },
        Ok(None) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("floc-rust: {error}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
