use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

pub fn check_index(root: &Path) -> io::Result<()> {
    let index = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--git-path", "index"])
        .output()?;
    if !index.status.success() {
        return Err(io::Error::other(
            "cannot locate Git index (use --tree for a plain directory)",
        ));
    }
    let bytes = index.stdout.strip_suffix(b"\n").unwrap_or(&index.stdout);
    let path = root.join(std::ffi::OsStr::from_bytes(bytes));
    match path.metadata() {
        Ok(info) if info.is_file() && info.len() <= 96 << 20 => Ok(()),
        Ok(_) => Err(io::Error::other(
            "expected a regular Git index of at most 96 MiB",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn watch_memory() {
    std::thread::spawn(|| loop {
        let limit = if cfg!(target_os = "linux") {
            512 << 10
        } else {
            512 << 20
        };
        // getrusage writes the entire struct on success.
        let mut usage = std::mem::MaybeUninit::uninit();
        if unsafe {
            libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) != 0
                || usage.assume_init().ru_maxrss > limit
        } {
            eprintln!("cannot stay within 512 MiB RSS budget");
            std::process::exit(1);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    });
}
