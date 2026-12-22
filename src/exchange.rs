// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Only used from initramfs. An interrupted exchange is resumed by inode pair.
use std::{
    ffi::CString,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};
const PARTS: [&str; 3] = ["usr", "etc", "var/lib/dpkg"];
fn check(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other("Unexpected recovery state"))
    }
}
pub fn boot() -> io::Result<()> {
    let root = Path::new("/root");
    check(
        Path::new("/scripts/functions").exists()
            && root.metadata()?.dev() != Path::new("/").metadata()?.dev(),
    )?;
    let store = root.join("var/lib/sanctuary-points").symlink_metadata()?;
    check(store.is_dir() && store.uid() == 0 && store.mode() & 0o077 == 0)?;
    apply(root, usize::MAX)
}
fn apply(root: &Path, limit: usize) -> io::Result<()> {
    let base = root.join("var/lib/sanctuary-points");
    let staged = base.join("pending");
    let order = fs::read_to_string(staged.join("order"))?;
    let rows: Vec<_> = order.lines().collect();
    check(rows.len() == PARTS.len())?;
    let mut swaps = vec![];
    for (n, row) in PARTS.iter().zip(rows) {
        let a = root.join(n);
        let b = staged.join(n);
        let left = a.symlink_metadata()?;
        let right = b.symlink_metadata()?;
        check(
            left.is_dir()
                && right.is_dir()
                && left.dev() == right.dev()
                && left.dev() == root.metadata()?.dev(),
        )?;
        if row == format!("{} {}", left.ino(), right.ino()) {
            swaps.push((
                CString::new(a.as_os_str().as_bytes())?,
                CString::new(b.as_os_str().as_bytes())?,
            ));
        } else {
            check(row == format!("{} {}", right.ino(), left.ino()))?;
        }
    }
    let dir = fs::File::open(&base)?;
    fs::File::create(staged.join("started"))?.sync_all()?;
    for (index, (a, b)) in swaps.iter().enumerate() {
        check(index < limit)?;
        // SAFETY: NUL-terminated paths live through the syscall. No unlink fallback.
        if unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                a.as_ptr(),
                libc::AT_FDCWD,
                b.as_ptr(),
                libc::RENAME_EXCHANGE,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: dir is an open directory on the filesystem being exchanged.
        if unsafe { libc::syncfs(std::os::fd::AsRawFd::as_raw_fd(&dir)) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    fs::copy(staged.join("point"), base.join("last"))?;
    fs::rename(staged, base.join("previous"))?;
    dir.sync_all()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_after_interruption() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let r = temp.path();
        let stage = r.join("var/lib/sanctuary-points/pending");
        let mut order = String::new();
        for p in PARTS {
            let a = r.join(p);
            let b = stage.join(p);
            fs::create_dir_all(&a)?;
            fs::create_dir_all(&b)?;
            fs::write(b.join("marker"), "new")?;
            order += &format!("{} {}\n", a.metadata()?.ino(), b.metadata()?.ino());
        }
        fs::write(stage.join("point"), "test")?;
        fs::write(stage.join("order"), "bad")?;
        assert!(apply(r, 3).is_err());
        assert!(!r.join("usr/marker").exists());
        fs::write(stage.join("order"), order)?;
        assert!(apply(r, 1).is_err());
        apply(r, 3)?;
        for p in PARTS {
            assert!(r.join(p).join("marker").exists());
        }
        assert!(!stage.exists());
        Ok(())
    }
}
