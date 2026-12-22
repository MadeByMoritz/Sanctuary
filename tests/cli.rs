// SPDX-License-Identifier: LicenseRef-MOL-1.0
use serde::Deserialize;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct PlanOutput {
    plan_hash: String,
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sanctuary"))
        .args(args)
        .output()
        .expect("run sanctuary CLI")
}

fn utf8(path: &Path) -> &str {
    path.to_str().expect("temporary path is UTF-8")
}

#[test]
fn cli_plan_backup_verify_and_restore_flow() {
    let temporary = tempdir().unwrap();
    let source = temporary.path().join("source");
    let repository = temporary.path().join("repository");
    let destination = temporary.path().join("restored");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("nested")).unwrap();
    fs::write(source.join("nested/data.txt"), b"verified backup").unwrap();

    let plan = run(&[
        "plan",
        "--source",
        utf8(&source),
        "--repository",
        utf8(&repository),
        "--json",
    ]);
    assert!(
        plan.status.success(),
        "{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    let plan: PlanOutput = serde_json::from_slice(&plan.stdout).unwrap();

    let backup = run(&[
        "backup",
        "--source",
        utf8(&source),
        "--repository",
        utf8(&repository),
        "--confirm",
        &plan.plan_hash,
    ]);
    assert!(
        backup.status.success(),
        "{}",
        String::from_utf8_lossy(&backup.stderr)
    );
    let snapshot = Uuid::parse_str(std::str::from_utf8(&backup.stdout).unwrap().trim()).unwrap();
    let snapshot = snapshot.to_string();

    let verify = run(&[
        "verify",
        "--repository",
        utf8(&repository),
        "--snapshot",
        &snapshot,
        "--json",
    ]);
    assert!(
        verify.status.success(),
        "{}",
        String::from_utf8_lossy(&verify.stderr)
    );

    let dry_run = run(&[
        "restore",
        "--repository",
        utf8(&repository),
        "--snapshot",
        &snapshot,
        "--destination",
        utf8(&destination),
        "--dry-run",
    ]);
    assert!(
        dry_run.status.success(),
        "{}",
        String::from_utf8_lossy(&dry_run.stderr)
    );
    assert!(!destination.exists());

    let restore = run(&[
        "restore",
        "--repository",
        utf8(&repository),
        "--snapshot",
        &snapshot,
        "--destination",
        utf8(&destination),
    ]);
    assert!(
        restore.status.success(),
        "{}",
        String::from_utf8_lossy(&restore.stderr)
    );
    assert_eq!(
        fs::read(destination.join("nested/data.txt")).unwrap(),
        b"verified backup"
    );
}
