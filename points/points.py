#!/usr/bin/python3 -I
"""Root-only, fixed-scope local system restore points. Never take paths from the UI."""
import datetime
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

ROOT = Path("/")
STORE = ROOT / "var/lib/sanctuary-points"
PARTS = ("usr", "etc", "var/lib/dpkg")
GUARDS = ("etc/machine-id", "etc/fstab", "etc/crypttab", "etc/passwd", "etc/group",
          "etc/shadow", "etc/gshadow", "etc/subuid", "etc/subgid")
VALID = re.compile(r"[0-9]{8}-[0-9]{6}-(manual|daily|apt)")
TAR = ["tar", "--zstd", "--numeric-owner", "--acls", "--xattrs", "--xattrs-include=*"]
RESERVE = 3 * 1024**3
KEEP = 4


def check(ok, text):
    if not ok:
        raise RuntimeError(text)


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def identity():
    files = [ROOT / f for f in GUARDS] + sorted((ROOT / "boot").glob("vmlinuz-*"))
    return {str(p.relative_to(ROOT)): digest(p) if p.is_file() else None for p in files}


def items():
    return sorted((p for p in STORE.iterdir() if VALID.fullmatch(p.name)
                   and p.is_dir() and not p.is_symlink()), reverse=True)


def check_layout():
    check(STORE.stat().st_dev == ROOT.stat().st_dev, "Restore points require a shared root filesystem")
    for name in PARTS:
        path = ROOT / name
        check(path.is_dir() and path.resolve() == path and path.stat().st_dev == STORE.stat().st_dev,
              "Separate or linked system directory: " + name)
    for line in Path("/proc/self/mountinfo").read_text().splitlines():
        target = line.split()[4]
        check(STORE.stat().st_dev == ROOT.stat().st_dev, "Restore points require a shared root filesystem")
    for name in PARTS:
            p = str(ROOT / name)
            check(target != p and not target.startswith(p + "/"), "Nested mount: " + target)


def space(n):
    check(shutil.disk_usage(STORE).free >= n + RESERVE, "Not enough space (3 GiB reserve)")


def create(kind):
    check_layout()
    check(not (STORE / "pending").exists(), "Pending restore")
    now = datetime.datetime.now()
    existing = items()
    if kind == "apt" and any(p.name.startswith(now.strftime("%Y%m%d-")) and
                             p.name.endswith("-apt") for p in existing):
        return
    name = now.strftime("%Y%m%d-%H%M%S-") + kind
    dest = STORE / name
    check(not dest.exists(), "Duplicate point")
    roots = [str(ROOT / n) for n in PARTS]
    size = sum(int(s.split()[0]) for s in subprocess.check_output(
        ["du", "-sx", "-B1", "--apparent-size", *roots], text=True).splitlines())
    space(size + size // 10)
    before = identity()
    with tempfile.TemporaryDirectory(dir=STORE) as temp:
        stage = Path(temp)
        archive = stage / "system.tar.zst"
        run(*TAR, "--one-file-system", "-cf", archive, "-C", ROOT, *PARTS)
        check(identity() == before, "System changed during backup")
        (stage / "meta").write_text(json.dumps(dict(size=size, guard=before, sha=digest(archive))))
        os.sync()
        stage.rename(dest)
    for old in existing[KEEP-1:]:
        shutil.rmtree(old)


def prepare(name):
    check(VALID.fullmatch(name) and STORE / name in items(), "Unknown restore point")
    check_layout()
    check(not (STORE / "pending").exists(), "Pending restore")
    src = STORE / name
    archive = src / "system.tar.zst"
    meta = json.loads((src / "meta").read_text())
    check(meta["guard"] == identity(), "Kernel, account or mount configuration differs")
    check(meta["sha"] == digest(archive), "Damaged restore point")
    space(meta["size"] + meta["size"] // 10)
    with tempfile.TemporaryDirectory(dir=STORE) as temp:
        stage = Path(temp)
        run(*TAR, "--same-owner", "--same-permissions", "-xf", archive, "-C", stage)
        for f in ("usr/bin/sh", "etc/passwd", "var/lib/dpkg/status"):
            check((stage / f).is_file(), "Incomplete restore point")
        check(identity() == meta["guard"], "System changed during restore")
        (stage / "point").write_text(name)
        (stage / "order").write_text("".join(
            f"{(ROOT/n).stat().st_ino} {(stage/n).stat().st_ino}\n" for n in PARTS))
        os.sync()
        if (STORE / "previous").exists():
            shutil.rmtree(STORE / "previous")
        stage.rename(STORE / "pending")
        os.sync()


def main(args):
    check(os.geteuid() == 0, "Administrator required")
    os.umask(0o077)
    os.environ.clear()
    os.environ.update(PATH="/usr/sbin:/usr/bin:/sbin:/bin", LC_ALL="C", ZSTD_NBTHREADS="2")
    cmd, *rest = args
    if cmd in ("daily", "apt") and not (STORE / "enabled").exists():
        return
    STORE.mkdir(mode=0o700, exist_ok=True)
    st = STORE.lstat()
    check(stat.S_ISDIR(st.st_mode) and st.st_uid == 0 and not st.st_mode & 0o077, "Unsafe storage")
    lock = (STORE / "lock").open("a")
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    pending = STORE / "pending"
    enabled = STORE / "enabled"
    if cmd == "list":
        print(int(enabled.exists()), pending.exists() and (pending / "point").read_text() or "-",
              (STORE / "last").read_text().strip() if (STORE / "last").exists() else "-")
        for p in items():
            print(p.name, (p / "system.tar.zst").stat().st_size)
    elif cmd == "cancel":
        check(pending.exists() and not (pending / "started").exists(), "Cannot cancel")
        pending.rename(STORE / "cancelled")
        shutil.rmtree(STORE / "cancelled")
    elif cmd == "disable":
        enabled.unlink(missing_ok=True)
        run("systemctl", "stop", "sanctuary-points.timer")
    elif cmd in ("manual", "apt", "daily", "restore", "enable"):
        # APT owns the frontend lock in its pre-invoke hook. Manual/timer
        # operations must not race package configuration or upgrades.
        if cmd != "apt":
            frontend = (ROOT / "var/lib/dpkg/lock-frontend").open("a")
            fcntl.lockf(frontend, fcntl.LOCK_EX | fcntl.LOCK_NB)
        dpkg = (ROOT / "var/lib/dpkg/lock").open("a")
        fcntl.lockf(dpkg, fcntl.LOCK_EX | fcntl.LOCK_NB)
        check(not pending.exists(), "Restore scheduled")
        if cmd == "restore":
            check(len(rest) == 1, "Point required")
            entries = subprocess.check_output(["lsinitramfs", "/boot/initrd.img-" + os.uname().release],
                                              text=True).splitlines()
            check(any(e.endswith("scripts/local-bottom/sanctuary") for e in entries), "Missing initramfs hook")
            prepare(rest[0])
        else:
            create("manual" if cmd == "enable" else cmd)
            if cmd == "enable":
                enabled.touch()
                try:
                    run("systemctl", "start", "sanctuary-points.timer")
                except Exception:
                    enabled.unlink()
                    raise
    else:
        raise RuntimeError("Unknown action")


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
        if sys.argv[1] in ("manual", "enable", "disable", "cancel", "restore"):
            main(["list"])
    except Exception as error:
        print(error, file=sys.stderr)
        sys.exit(1)
