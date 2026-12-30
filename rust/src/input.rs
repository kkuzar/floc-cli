use crate::{cancelled, Options};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

const MAX_PATH: usize = 4096;
const MAX_PATH_BYTES: usize = 32 << 20;

struct Paths {
    entries: Vec<Arc<str>>,
    seen: HashSet<Arc<str>>,
    bytes: usize,
    limit: usize,
}

impl Paths {
    fn push(&mut self, path: &str) -> io::Result<()> {
        check_cancelled()?;
        if self.seen.contains(path) {
            return Ok(());
        }
        if self.entries.len() >= self.limit {
            return Err(invalid(format!(
                "candidate limit exceeded ({})",
                self.limit
            )));
        }
        if path.len() > MAX_PATH || self.bytes + path.len() > MAX_PATH_BYTES {
            return Err(invalid("candidate path size limit exceeded"));
        }
        self.bytes += path.len();
        let entry: Arc<str> = path.into();
        self.seen.insert(entry.clone());
        self.entries.push(entry);
        Ok(())
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub fn check_cancelled() -> io::Result<()> {
    if cancelled() {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "scan cancelled"));
    }
    Ok(())
}

pub fn discover(options: &Options) -> io::Result<Vec<Arc<str>>> {
    if !fs::metadata(&options.root)?.is_dir() {
        return Err(invalid("scan root is not a directory"));
    }
    let mut paths = Paths {
        entries: Vec::new(),
        seen: HashSet::new(),
        bytes: 0,
        limit: options.max_files,
    };
    if let Some(manifest) = &options.manifest {
        read_manifest(File::open(manifest)?, &mut paths, Some(&options.root))?;
    } else if options.tree {
        walk(&options.root, &mut paths)?;
    } else {
        crate::budget::check_index(&options.root)?;
        let mut git = Command::new("git")
            .arg("-C")
            .arg(&options.root)
            .args([
                "-c",
                "index.threads=1",
                "ls-files",
                "-z",
                "--cached",
                "--deduplicate",
                "--",
                ".",
            ])
            .stdout(Stdio::piped())
            .spawn()?;
        let read = read_manifest(git.stdout.take().unwrap(), &mut paths, None);
        if read.is_err() {
            let _ = git.kill();
        }
        let status = git.wait();
        read?;
        if !status?.success() {
            return Err(invalid("git ls-files failed"));
        }
    }
    Ok(paths.entries)
}

fn read_manifest(reader: impl io::Read, paths: &mut Paths, root: Option<&Path>) -> io::Result<()> {
    let mut reader = BufReader::new(reader);
    let mut path = Vec::new();
    loop {
        check_cancelled()?;
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return if path.is_empty() {
                Ok(())
            } else {
                Err(invalid("manifest entry is missing its NUL terminator"))
            };
        }
        let terminator = buffer.iter().position(|&byte| byte == 0);
        let length = terminator.unwrap_or(buffer.len());
        if path.len() + length > MAX_PATH {
            return Err(invalid("candidate path size limit exceeded"));
        }
        path.extend_from_slice(&buffer[..length]);
        reader.consume(length + usize::from(terminator.is_some()));
        if terminator.is_some() {
            let name =
                std::str::from_utf8(&path).map_err(|_| invalid("candidate path is not UTF-8"))?;
            validate(name)?;
            if !paths.seen.contains(name) {
                if let Some(root) = root {
                    reject_symlink_parents(root, name)?;
                }
                paths.push(name)?;
            }
            path.clear();
        }
    }
}

fn validate(path: &str) -> io::Result<()> {
    if path.contains('\\')
        || path
            .split('/')
            .any(|p| matches!(p, "" | "." | ".." | ".git"))
    {
        return Err(invalid(format!("unsafe candidate path: {path:?}")));
    }
    Ok(())
}

fn reject_symlink_parents(root: &Path, path: &str) -> io::Result<()> {
    let Some((parent, _)) = path.rsplit_once('/') else {
        return Ok(());
    };
    let mut directory = root.to_path_buf();
    for component in parent.split('/') {
        directory.push(component);
        match fs::symlink_metadata(&directory) {
            Ok(metadata) if metadata.is_symlink() => {
                return Err(invalid(format!("symlink parent for candidate: {path:?}")));
            }
            Ok(metadata) if metadata.is_dir() => {}
            _ => break,
        }
    }
    Ok(())
}

fn walk(root: &Path, paths: &mut Paths) -> io::Result<()> {
    let mut pending = vec![(PathBuf::new(), 0)];
    let mut pending_bytes = 0;
    let mut directories = 1;
    while let Some((directory, depth)) = pending.pop() {
        check_cancelled()?;
        pending_bytes -= directory.as_os_str().len();
        let absolute = root.join(&directory);
        if !directory.as_os_str().is_empty() && !fs::symlink_metadata(&absolute)?.is_dir() {
            continue;
        }
        for entry in fs::read_dir(absolute)? {
            check_cancelled()?;
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = entry.file_name();
            if name == ".git" || (kind.is_dir() && (name == "node_modules" || name == "target")) {
                continue;
            }
            let relative = directory.join(name);
            let name = relative
                .to_str()
                .ok_or_else(|| invalid("candidate path is not UTF-8"))?;
            validate(name)?;
            if kind.is_dir() {
                pending_bytes += name.len();
                directories += 1;
                if name.len() > MAX_PATH
                    || pending_bytes > MAX_PATH_BYTES
                    || directories > 500_000
                    || depth >= 128
                {
                    return Err(invalid("directory traversal limit exceeded"));
                }
                pending.push((relative, depth + 1));
            } else {
                paths.push(name)?;
            }
        }
    }
    Ok(())
}
