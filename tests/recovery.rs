// SPDX-License-Identifier: LicenseRef-MOL-1.0
use sanctuary::*;
use std::{fs, path::Path, process::Command};

#[test]
fn selective_restore_survives_unrelated_corruption() {
    let root = tempfile::tempdir().unwrap();
    let src = root.path().join("src");
    let repo = root.path().join("repo");
    let dest = root.path().join("dest");
    fs::create_dir_all(src.join("nested")).unwrap();
    fs::write(src.join("nested/wanted"), b"keep").unwrap();
    fs::write(src.join("other"), b"lost").unwrap();
    let plan = create_plan(&src, &repo).unwrap();
    let id = create_backup(&src, &repo, &plan.plan_hash).unwrap();
    for entry in fs::read_dir(repo.join("objects")).unwrap() {
        let path = entry.unwrap().path();
        if fs::read(&path).unwrap() == b"lost" {
            fs::write(path, b"bad").unwrap();
        }
    }
    assert!(verify_snapshot(&repo, id).is_err());
    for bad in ["..", "/nested", "nested/../other", "missing", ""] {
        assert!(restore_selection(&repo, id, &dest, Some(Path::new(bad)), false).is_err());
        assert!(!dest.exists());
    }
    assert!(
        restore_selection(
            &repo,
            id,
            &repo.join("dest"),
            Some(Path::new("nested")),
            false
        )
        .is_err()
    );
    restore_selection(&repo, id, &dest, Some(Path::new("nested")), true).unwrap();
    assert!(!dest.exists());
    restore_selection(&repo, id, &dest, Some(Path::new("nested/wanted")), false).unwrap();
    assert_eq!(fs::read(dest.join("nested/wanted")).unwrap(), b"keep");
    assert!(!dest.join("other").exists());
}

#[test]
fn damaged_manifest_does_not_hide_other_snapshots() {
    let root = tempfile::tempdir().unwrap();
    let src = root.path().join("src");
    let repo = root.path().join("repo");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file"), b"a").unwrap();
    let p = create_plan(&src, &repo).unwrap();
    let id = create_backup(&src, &repo, &p.plan_hash).unwrap();
    let ok = create_backup(&src, &repo, &p.plan_hash).unwrap();
    let path = repo
        .join("snapshots")
        .join(id.to_string())
        .join("manifest.json");
    let mut bytes = fs::read(&path).unwrap();
    bytes.push(b' ');
    fs::write(path, bytes).unwrap();
    assert!(verify_snapshot(&repo, id).is_err());
    let (items, bad) = catalog(&repo).unwrap();
    assert_eq!(bad, 1);
    assert_eq!(items[0].snapshot_id, ok);
    assert_eq!(fs::read_dir(repo.join("objects")).unwrap().count(), 1);
}

#[test]
fn guided_recovery_without_desktop() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = tempfile::tempdir().unwrap();
    let run = |answers: &[u8]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sanctuary"))
            .env_clear()
            .current_dir(dir.path())
            .args(["recovery", "--lang", "de"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(answers).unwrap();
        assert!(child.wait().unwrap().success());
    };
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/probe"), b"data").unwrap();
    run(b"1\nrepo\nsrc\nJA\n");
    run(b"3\nrepo\n1\n");
    run(b"2\nrepo\n1\n\nrestored\nNEIN\n");
    assert!(!dir.path().join("restored").exists());
    run(b"2\nrepo\n1\n\nrestored\nJA\n");
    assert_eq!(
        fs::read(dir.path().join("restored/probe")).unwrap(),
        b"data"
    );
}
