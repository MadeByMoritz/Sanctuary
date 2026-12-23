// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Root-only, fixed-scope local system restore points. Paths never come
//! from a user interface: the store, the saved directories and the guarded
//! files are fixed here.
//!
//! A point is `<store>/<date>-<time>-<kind>/` with `system.tar.zst` and
//! `meta` (size, guard digests, archive digest). `restore` unpacks a point
//! next to the system as `<store>/pending`; the exchange itself happens in
//! the initramfs ([`crate::exchange`]).
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const PARTS: [&str; 3] = ["usr", "etc", "var/lib/dpkg"];
const GUARDS: [&str; 9] = [
    "etc/machine-id",
    "etc/fstab",
    "etc/crypttab",
    "etc/passwd",
    "etc/group",
    "etc/shadow",
    "etc/gshadow",
    "etc/subuid",
    "etc/subgid",
];
const KINDS: [&str; 3] = ["manual", "daily", "apt"];
const TAR: [&str; 5] = [
    "--zstd",
    "--numeric-owner",
    "--acls",
    "--xattrs",
    "--xattrs-include=*",
];
const RESERVE: u64 = 3 * 1024 * 1024 * 1024;
const KEEP: usize = 4;
const ENVIRONMENT: [(&str, &str); 3] = [
    ("PATH", "/usr/sbin:/usr/bin:/sbin:/bin"),
    ("LC_ALL", "C"),
    ("ZSTD_NBTHREADS", "2"),
];

type Res<T> = Result<T, String>;
/// Digest of every guarded file; `None` for one that is missing.
type Guard = BTreeMap<String, Option<String>>;

#[derive(serde::Serialize, serde::Deserialize)]
struct Meta {
    size: u64,
    guard: Guard,
    sha: String,
}

fn check(ok: bool, text: &str) -> Res<()> {
    if ok { Ok(()) } else { Err(text.to_owned()) }
}

fn io<T>(result: io::Result<T>, what: &Path) -> Res<T> {
    result.map_err(|e| format!("{}: {e}", what.display()))
}

/// `[0-9]{8}-[0-9]{6}-(manual|daily|apt)`, nothing else.
fn valid(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() > 16
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'-'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'-'
        && KINDS.contains(&&name[16..])
}

fn digest(path: &Path) -> Res<String> {
    let mut file = io(File::open(path), path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let n = io(file.read(&mut buffer), path)?;
        if n == 0 {
            return Ok(hex::encode(hash.finalize()));
        }
        hash.update(&buffer[..n]);
    }
}

fn run(program: &str, args: &[&std::ffi::OsStr]) -> Res<Vec<u8>> {
    let out = Command::new(program)
        .args(args)
        .env_clear()
        .envs(ENVIRONMENT)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    check(out.status.success(), &format!("{program} failed"))?;
    Ok(out.stdout)
}

fn sync() {
    // SAFETY: sync(2) takes no arguments and cannot fail.
    unsafe { libc::sync() }
}

/// Date and time of now in local time: `("20261222", "031500")`.
fn stamp() -> Res<(String, String)> {
    // SAFETY: time(2) with a null pointer only returns the time.
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut out = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: both pointers are valid for the call; the result is only
    // read after localtime_r reported success.
    let tm = unsafe {
        if libc::localtime_r(&now, out.as_mut_ptr()).is_null() {
            return Err("No local time".into());
        }
        out.assume_init()
    };
    Ok((
        format!(
            "{:04}{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday
        ),
        format!("{:02}{:02}{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec),
    ))
}

/// Exclusive lock of the whole file that ends with the process, the way
/// `flock(1)` takes it.
fn flock(file: &File) -> Res<()> {
    // SAFETY: the descriptor is open for the duration of the call.
    let result = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    check(
        result == 0,
        "Sanctuary is already working on restore points",
    )
}

/// The record lock dpkg and APT take on their lock files.
fn record_lock(path: &Path) -> Res<File> {
    let file = io(
        OpenOptions::new().append(true).create(true).open(path),
        path,
    )?;
    // SAFETY: an all-zero flock is valid; the fields set below describe a
    // write lock on the whole file.
    let mut lock: libc::flock = unsafe { std::mem::zeroed() };
    lock.l_type = libc::F_WRLCK as libc::c_short;
    lock.l_whence = libc::SEEK_SET as libc::c_short;
    // SAFETY: the descriptor is open and `lock` lives through the call.
    let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &lock) };
    check(result == 0, "The package manager is busy")?;
    Ok(file)
}

/// Where the points live and what they cover.
pub struct Points {
    root: PathBuf,
    store: PathBuf,
    reserve: u64,
}

impl Points {
    pub fn system() -> Self {
        Self {
            root: PathBuf::from("/"),
            store: PathBuf::from("/var/lib/sanctuary-points"),
            reserve: RESERVE,
        }
    }

    fn identity(&self) -> Res<Guard> {
        let mut files: Vec<PathBuf> = GUARDS.iter().map(|f| self.root.join(f)).collect();
        if let Ok(entries) = fs::read_dir(self.root.join("boot")) {
            let mut kernels: Vec<PathBuf> = entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("vmlinuz-"))
                .map(|e| e.path())
                .collect();
            kernels.sort();
            files.extend(kernels);
        }
        let mut guard = Guard::new();
        for path in files {
            let name = path
                .strip_prefix(&self.root)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            let value = if path.is_file() {
                Some(digest(&path)?)
            } else {
                None
            };
            guard.insert(name, value);
        }
        Ok(guard)
    }

    /// Newest first.
    fn items(&self) -> Res<Vec<PathBuf>> {
        let mut all = vec![];
        for entry in io(fs::read_dir(&self.store), &self.store)? {
            let entry = io(entry, &self.store)?;
            let kind = io(entry.file_type(), &entry.path())?;
            if kind.is_dir() && valid(&entry.file_name().to_string_lossy()) {
                all.push(entry.path());
            }
        }
        all.sort();
        all.reverse();
        Ok(all)
    }

    fn check_layout(&self, mounts: &str) -> Res<()> {
        let device = |p: &Path| io(fs::metadata(p), p).map(|m| m.dev());
        let store = device(&self.store)?;
        check(
            store == device(&self.root)?,
            "Restore points require a shared root filesystem",
        )?;
        for name in PARTS {
            let path = self.root.join(name);
            let plain = path.is_dir()
                && fs::canonicalize(&path).is_ok_and(|real| real == path)
                && device(&path)? == store;
            check(
                plain,
                &format!("Separate or linked system directory: {name}"),
            )?;
        }
        for line in mounts.lines() {
            let Some(target) = line.split_whitespace().nth(4) else {
                continue;
            };
            for name in PARTS {
                let part = self.root.join(name);
                let part = part.to_string_lossy();
                check(
                    target != part && !target.starts_with(&format!("{part}/")),
                    &format!("Nested mount: {target}"),
                )?;
            }
        }
        Ok(())
    }

    fn layout(&self) -> Res<()> {
        let file = Path::new("/proc/self/mountinfo");
        self.check_layout(&io(fs::read_to_string(file), file)?)
    }

    fn space(&self, needed: u64) -> Res<()> {
        let path = std::ffi::CString::new(self.store.as_os_str().as_encoded_bytes())
            .map_err(|e| e.to_string())?;
        let mut out = std::mem::MaybeUninit::<libc::statvfs>::uninit();
        // SAFETY: the path is NUL-terminated and `out` is valid for
        // writing; it is only read after statvfs reported success.
        let stat = unsafe {
            if libc::statvfs(path.as_ptr(), out.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error().to_string());
            }
            out.assume_init()
        };
        let free = stat.f_bavail.saturating_mul(stat.f_frsize);
        check(
            free >= needed.saturating_add(self.reserve),
            "Not enough space (3 GiB reserve)",
        )
    }

    fn pending(&self) -> PathBuf {
        self.store.join("pending")
    }

    fn stage(&self) -> Res<tempfile::TempDir> {
        io(
            tempfile::Builder::new().tempdir_in(&self.store),
            &self.store,
        )
    }

    /// Removes what a run that was killed or lost power left in the store:
    /// its unfinished archive would stay there for good. Nobody else is
    /// working here, the caller holds the lock of the store.
    fn clear_stages(&self) -> Res<()> {
        for entry in io(fs::read_dir(&self.store), &self.store)? {
            let entry = io(entry, &self.store)?;
            let unfinished = entry.file_name().to_string_lossy().starts_with(".tmp")
                && io(entry.file_type(), &entry.path())?.is_dir();
            if unfinished {
                io(fs::remove_dir_all(entry.path()), &entry.path())?;
            }
        }
        Ok(())
    }

    fn create(&self, kind: &str) -> Res<()> {
        self.layout()?;
        check(!self.pending().exists(), "Pending restore")?;
        self.clear_stages()?;
        let (day, time) = stamp()?;
        let existing = self.items()?;
        let name_of = |p: &PathBuf| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        if kind == "apt"
            && existing
                .iter()
                .map(name_of)
                .any(|n| n.starts_with(&format!("{day}-")) && n.ends_with("-apt"))
        {
            return Ok(());
        }
        let dest = self.store.join(format!("{day}-{time}-{kind}"));
        check(!dest.exists(), "Duplicate point")?;
        let roots: Vec<PathBuf> = PARTS.iter().map(|n| self.root.join(n)).collect();
        let mut args: Vec<&std::ffi::OsStr> = ["-sx", "-B1", "--apparent-size"]
            .iter()
            .map(std::ffi::OsStr::new)
            .collect();
        args.extend(roots.iter().map(|r| r.as_os_str()));
        let mut size = 0u64;
        for line in String::from_utf8_lossy(&run("du", &args)?).lines() {
            let bytes = line
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok());
            size = size.saturating_add(bytes.ok_or("Unreadable size")?);
        }
        self.space(size + size / 10)?;
        let before = self.identity()?;
        let stage = self.stage()?;
        let archive = stage.path().join("system.tar.zst");
        let mut args: Vec<&std::ffi::OsStr> = TAR.iter().map(std::ffi::OsStr::new).collect();
        args.extend(
            ["--one-file-system", "-cf"]
                .iter()
                .map(std::ffi::OsStr::new),
        );
        args.push(archive.as_os_str());
        args.push(std::ffi::OsStr::new("-C"));
        args.push(self.root.as_os_str());
        args.extend(PARTS.iter().map(std::ffi::OsStr::new));
        run("tar", &args)?;
        check(self.identity()? == before, "System changed during backup")?;
        let meta = Meta {
            size,
            guard: before,
            sha: digest(&archive)?,
        };
        let file = stage.path().join("meta");
        io(
            fs::write(&file, serde_json::to_vec(&meta).map_err(|e| e.to_string())?),
            &file,
        )?;
        sync();
        let stage = stage.keep();
        if let Err(e) = fs::rename(&stage, &dest) {
            let _ = fs::remove_dir_all(&stage);
            return Err(format!("{}: {e}", dest.display()));
        }
        for old in existing.iter().skip(KEEP - 1) {
            io(fs::remove_dir_all(old), old)?;
        }
        Ok(())
    }

    fn prepare(&self, name: &str) -> Res<()> {
        let src = self.store.join(name);
        check(
            valid(name) && self.items()?.contains(&src),
            "Unknown restore point",
        )?;
        self.layout()?;
        check(!self.pending().exists(), "Pending restore")?;
        let archive = src.join("system.tar.zst");
        let file = src.join("meta");
        let meta: Meta = serde_json::from_slice(&io(fs::read(&file), &file)?)
            .map_err(|_| "Damaged restore point".to_owned())?;
        check(
            meta.guard == self.identity()?,
            "Kernel, account or mount configuration differs",
        )?;
        check(meta.sha == digest(&archive)?, "Damaged restore point")?;
        self.space(meta.size + meta.size / 10)?;
        let stage = self.stage()?;
        let mut args: Vec<&std::ffi::OsStr> = TAR.iter().map(std::ffi::OsStr::new).collect();
        args.extend(
            ["--same-owner", "--same-permissions", "-xf"]
                .iter()
                .map(std::ffi::OsStr::new),
        );
        args.push(archive.as_os_str());
        args.push(std::ffi::OsStr::new("-C"));
        args.push(stage.path().as_os_str());
        run("tar", &args)?;
        for f in ["usr/bin/sh", "etc/passwd", "var/lib/dpkg/status"] {
            check(stage.path().join(f).is_file(), "Incomplete restore point")?;
        }
        check(
            self.identity()? == meta.guard,
            "System changed during restore",
        )?;
        let file = stage.path().join("point");
        io(fs::write(&file, name), &file)?;
        let mut order = String::new();
        for n in PARTS {
            let (now, then) = (self.root.join(n), stage.path().join(n));
            order += &format!(
                "{} {}\n",
                io(fs::metadata(&now), &now)?.ino(),
                io(fs::metadata(&then), &then)?.ino()
            );
        }
        let file = stage.path().join("order");
        io(fs::write(&file, order), &file)?;
        sync();
        let previous = self.store.join("previous");
        if previous.exists() {
            io(fs::remove_dir_all(&previous), &previous)?;
        }
        let stage = stage.keep();
        if let Err(e) = fs::rename(&stage, self.pending()) {
            let _ = fs::remove_dir_all(&stage);
            return Err(format!("{}: {e}", self.pending().display()));
        }
        sync();
        Ok(())
    }

    /// The state in the lines the frontend reads: switch, scheduled point
    /// and last restored point, then every point with the size of its archive.
    fn list(&self) -> Res<String> {
        let read = |p: PathBuf| fs::read_to_string(p).ok();
        let scheduled = read(self.pending().join("point")).filter(|t| !t.is_empty());
        let last = read(self.store.join("last")).map(|t| t.trim().to_owned());
        let mut out = format!(
            "{} {} {}\n",
            u8::from(self.store.join("enabled").exists()),
            scheduled.as_deref().unwrap_or("-"),
            last.as_deref().unwrap_or("-"),
        );
        for point in self.items()? {
            // A point without its archive is damaged and says so when it is
            // asked for; it must not keep all the others from being listed.
            let archive = point.join("system.tar.zst");
            let size = fs::metadata(&archive).map_or(0, |m| m.len());
            let name = point.file_name().unwrap_or_default().to_string_lossy();
            out += &format!("{name} {size}\n");
        }
        Ok(out)
    }

    fn timer(&self, verb: &str) -> Res<()> {
        run(
            "systemctl",
            &[verb, "sanctuary-points.timer"].map(std::ffi::OsStr::new),
        )
        .map(drop)
    }

    fn act(&self, action: &str, rest: &[String]) -> Res<()> {
        let pending = self.pending();
        let enabled = self.store.join("enabled");
        match action {
            "list" => print!("{}", self.list()?),
            "cancel" => {
                check(
                    pending.exists() && !pending.join("started").exists(),
                    "Cannot cancel",
                )?;
                let gone = self.store.join("cancelled");
                io(fs::rename(&pending, &gone), &pending)?;
                io(fs::remove_dir_all(&gone), &gone)?;
            }
            "disable" => {
                match fs::remove_file(&enabled) {
                    Err(e) if e.kind() != io::ErrorKind::NotFound => {
                        return Err(format!("{}: {e}", enabled.display()));
                    }
                    _ => {}
                }
                self.timer("stop")?;
            }
            "manual" | "apt" | "daily" | "restore" | "enable" => {
                // APT owns the frontend lock in its pre-invoke hook. Manual
                // and timer operations must not race package configuration
                // or upgrades.
                let _frontend = if action == "apt" {
                    None
                } else {
                    Some(record_lock(&self.root.join("var/lib/dpkg/lock-frontend"))?)
                };
                let _dpkg = record_lock(&self.root.join("var/lib/dpkg/lock"))?;
                check(!pending.exists(), "Restore scheduled")?;
                if action == "restore" {
                    check(rest.len() == 1, "Point required")?;
                    let release = io(
                        fs::read_to_string("/proc/sys/kernel/osrelease"),
                        Path::new("/proc/sys/kernel/osrelease"),
                    )?;
                    let image = format!("/boot/initrd.img-{}", release.trim());
                    let entries = run("lsinitramfs", &[std::ffi::OsStr::new(&image)])?;
                    check(
                        String::from_utf8_lossy(&entries)
                            .lines()
                            .any(|e| e.ends_with("scripts/local-bottom/sanctuary")),
                        "Missing initramfs hook",
                    )?;
                    self.prepare(&rest[0])?;
                } else {
                    self.create(if action == "enable" { "manual" } else { action })?;
                    if action == "enable" {
                        io(File::create(&enabled).map(drop), &enabled)?;
                        if let Err(e) = self.timer("start") {
                            let _ = fs::remove_file(&enabled);
                            return Err(e);
                        }
                    }
                }
            }
            _ => return Err("Unknown action".into()),
        }
        Ok(())
    }
}

/// `points <list|manual|daily|apt|enable|disable|cancel|restore POINT>`.
pub fn main(args: &[String]) -> Res<()> {
    // SAFETY: geteuid(2) has no arguments and cannot fail.
    check(unsafe { libc::geteuid() } == 0, "Administrator required")?;
    // SAFETY: umask(2) only sets the file mode mask of this process.
    unsafe { libc::umask(0o077) };
    let points = Points::system();
    let (action, rest) = args.split_first().ok_or("Unknown action")?;
    if matches!(action.as_str(), "daily" | "apt") && !points.store.join("enabled").exists() {
        return Ok(());
    }
    match fs::DirBuilder::new().mode(0o700).create(&points.store) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
            return Err(format!("{}: {e}", points.store.display()));
        }
        _ => {}
    }
    let store = io(fs::symlink_metadata(&points.store), &points.store)?;
    check(
        store.is_dir() && store.uid() == 0 && store.mode() & 0o077 == 0,
        "Unsafe storage",
    )?;
    let file = points.store.join("lock");
    let lock = io(
        OpenOptions::new().append(true).create(true).open(&file),
        &file,
    )?;
    flock(&lock)?;
    points.act(action, rest)?;
    if matches!(
        action.as_str(),
        "manual" | "enable" | "disable" | "cancel" | "restore"
    ) {
        points.act("list", &[])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Points) {
        let temp = tempfile::tempdir().expect("temporary directory");
        // The checks compare resolved paths, and /tmp may be a link.
        let root = fs::canonicalize(temp.path()).expect("resolved path");
        let store = root.join("var/lib/sanctuary-points");
        fs::create_dir_all(&store).expect("store");
        for f in [
            "etc/passwd",
            "usr/bin/sh",
            "var/lib/dpkg/status",
            "home/test/note",
        ] {
            let path = root.join(f);
            fs::create_dir_all(path.parent().expect("parent")).expect("directory");
            fs::write(path, "before").expect("file");
        }
        let points = Points {
            root,
            store,
            reserve: 0,
        };
        (temp, points)
    }

    fn name(points: &Points) -> String {
        let first = points.items().expect("points").remove(0);
        first
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn names_are_strict() {
        assert!(valid("20261222-031500-manual"));
        assert!(valid("20000101-000000-apt"));
        assert!(!valid("20261222-031500-other"));
        assert!(!valid("2026122-0315000-daily"));
        assert!(!valid("../../tmp"));
        assert!(!valid("20261222-031500-manual/.."));
    }

    #[test]
    fn nested_mount_before_last_entry() {
        let (_temp, points) = fixture();
        let mounts = format!(
            "1 0 0:1 / {}/usr/local rw\n2 0 0:2 / /tmp rw",
            points.root.display()
        );
        let error = points.check_layout(&mounts).expect_err("nested mount");
        assert!(error.contains("Nested mount"), "{error}");
        points
            .check_layout("2 0 0:2 / /tmp rw")
            .expect("plain layout");
    }

    #[test]
    fn roundtrip() {
        let (_temp, points) = fixture();
        std::os::unix::fs::symlink("sh", points.root.join("usr/bin/link")).expect("link");
        points.create("manual").expect("point");
        let source = points.root.join("usr/bin/sh");
        fs::write(&source, "after").expect("change");
        points.prepare(&name(&points)).expect("staged");
        let stage = points.pending();
        assert_eq!(
            fs::read_to_string(stage.join("usr/bin/link")).expect("link"),
            "before"
        );
        assert!(!stage.join("home").exists());
        assert_eq!(fs::read_to_string(&source).expect("source"), "after");
        let order = fs::read_to_string(stage.join("order")).expect("order");
        assert_eq!(order.lines().count(), 3);
        assert_eq!(
            fs::read_to_string(stage.join("point")).expect("point"),
            name(&points)
        );
        assert!(points.create("daily").is_err());
        let listed = points.list().expect("list");
        assert!(
            listed.starts_with(&format!("0 {} -\n", name(&points))),
            "{listed}"
        );
    }

    #[test]
    fn changed_credentials_and_corruption() {
        let (_temp, points) = fixture();
        points.create("daily").expect("point");
        let point = name(&points);
        let account = points.root.join("etc/passwd");
        fs::write(&account, "changed").expect("change");
        let error = points.prepare(&point).expect_err("changed account");
        assert!(error.contains("account"), "{error}");
        fs::write(&account, "before").expect("restore");
        fs::write(points.store.join(&point).join("system.tar.zst"), b"bad").expect("damage");
        let error = points.prepare(&point).expect_err("damaged archive");
        assert!(error.contains("Damaged"), "{error}");
        assert!(!points.pending().exists());
    }

    #[test]
    fn a_point_without_its_archive_does_not_hide_the_others() {
        let (_temp, points) = fixture();
        points.create("daily").expect("point");
        let good = name(&points);
        let empty = "20990101-000000-manual";
        fs::create_dir(points.store.join(empty)).expect("empty point");
        let listed = points.list().expect("list");
        assert!(listed.contains(&format!("{empty} 0\n")), "{listed}");
        assert!(listed.contains(&format!("{good} ")), "{listed}");
        assert!(points.prepare(empty).is_err());
        assert!(!points.pending().exists());
    }

    #[test]
    fn what_a_killed_run_left_is_cleared() {
        let (_temp, points) = fixture();
        let stage = points.store.join(".tmpAbCdEf");
        fs::create_dir(&stage).expect("stage");
        fs::write(stage.join("system.tar.zst"), b"half").expect("half an archive");
        points.create("daily").expect("point");
        assert!(!stage.exists());
        assert_eq!(points.items().expect("points").len(), 1);
    }

    #[test]
    fn retention_and_hook() {
        let (_temp, points) = fixture();
        for i in 1..=4 {
            fs::create_dir(points.store.join(format!("2000010{i}-000000-manual"))).expect("old");
        }
        fs::create_dir(points.store.join("other")).expect("other");
        points.create("apt").expect("first of the day");
        points.create("apt").expect("second is skipped");
        assert_eq!(points.items().expect("points").len(), 4);
        assert!(points.store.join("other").exists());
        assert!(!points.store.join("20000101-000000-manual").exists());
        assert!(points.prepare("../../tmp").is_err());
    }
}
