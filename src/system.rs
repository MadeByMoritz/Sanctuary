// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Offline, whole-device imaging. No shell is involved in device selection.
use super::console::ask;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, IsTerminal, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 12] = b"SANCTUARY01\0";
const HEADER: u64 = 24;
const DIGEST: u64 = 32;
const CHUNK: usize = 1024 * 1024;
type Res<T> = io::Result<T>;
fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}
fn require(condition: bool, message: &str) -> Res<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
fn field(dir: &Path, name: &str) -> Res<String> {
    Ok(fs::read_to_string(dir.join(name))?.trim().to_owned())
}
fn number(dir: &Path, name: &str) -> Res<u64> {
    field(dir, name)?
        .parse()
        .map_err(|_| invalid("Invalid device metadata"))
}
#[derive(Debug, PartialEq, Eq)]
struct Disk {
    path: PathBuf,
    dev: u64,
    seq: u64,
    size: u64,
    sector: u32,
    model: String,
    serial: String,
    usb: bool,
    readonly: bool,
}
impl Disk {
    fn inspect(name: &str) -> Res<Self> {
        let dir = Path::new("/sys/class/block").join(name);
        let loc = fs::canonicalize(&dir)?;
        require(
            !loc.starts_with("/sys/devices/virtual")
                && !dir.join("partition").try_exists()?
                && dir.join("device").try_exists()?,
            "Physical whole disk required",
        )?;
        let path = Path::new("/dev").join(name);
        let meta = fs::symlink_metadata(&path)?;
        let dev = meta.rdev();
        require(
            meta.file_type().is_block_device()
                && field(&dir, "dev")? == format!("{}:{}", libc::major(dev), libc::minor(dev)),
            "Device identity mismatch",
        )?;
        let size = number(&dir, "size")?
            .checked_mul(512)
            .ok_or_else(|| invalid("Invalid size"))?;
        let sector = u32::try_from(number(&dir, "queue/logical_block_size")?)
            .map_err(|_| invalid("Invalid sector size"))?;
        require(
            size > 0 && matches!(sector, 512 | 4096) && size % u64::from(sector) == 0,
            "Unsupported disk geometry",
        )?;
        let usb = loc.ancestors().any(|a| {
            a.file_name().and_then(|n| n.to_str()).is_some_and(|s| {
                s.strip_prefix("usb")
                    .is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
            })
        });
        let model = field(&dir, "device/model").unwrap_or_default();
        let serial = field(&dir, "device/serial")
            .or_else(|_| field(&dir, "serial"))
            .unwrap_or_default();
        Ok(Self {
            path,
            dev,
            seq: number(&dir, "diskseq").unwrap_or(0),
            size,
            sector,
            model,
            serial,
            usb,
            readonly: number(&dir, "ro")? != 0,
        })
    }
    fn open(&self, write: bool) -> Res<File> {
        require(!write || !self.readonly, "Read-only disk")?;
        // Linux block-device O_EXCL also rejects mounted partitions, active swap and holders.
        let mut f = OpenOptions::new()
            .read(true)
            .write(write)
            .custom_flags(libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&self.path)?;
        require(
            f.metadata()?.rdev() == self.dev
                && f.seek(SeekFrom::End(0))? == self.size
                && *self
                    == Self::inspect(
                        self.path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or_default(),
                    )?,
            "Disk changed",
        )?;
        if write && self.size >= 32768 + 72 && Path::new("/run/sanctuary-live").exists() {
            f.seek(SeekFrom::Start(32768))?;
            let mut descriptor = [0; 72];
            f.read_exact(&mut descriptor)?;
            require(
                !descriptor[40..].starts_with(b"SANCTUARY_"),
                "Recovery medium protected",
            )?;
        }
        f.rewind()?;
        Ok(f)
    }
}
fn disks() -> Res<Vec<Disk>> {
    let mut result = Vec::new();
    for entry in fs::read_dir("/sys/class/block")? {
        let entry = entry?;
        if let Ok(disk) = Disk::inspect(&entry.file_name().to_string_lossy()) {
            result.push(disk);
        }
    }
    result.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(result)
}
fn copy_n(r: &mut impl Read, w: &mut impl Write, n: u64, mut hash: Sha256) -> Res<[u8; 32]> {
    let mut buf = vec![0; CHUNK];
    let mut left = n;
    let mut last = std::time::Instant::now();
    while left != 0 {
        let len = left.min(CHUNK as u64) as usize;
        r.read_exact(&mut buf[..len])?;
        hash.update(&buf[..len]);
        w.write_all(&buf[..len])?;
        left -= len as u64;
        if last.elapsed().as_secs() >= 2 {
            eprint!("\r{} / {} MiB   ", (n - left) >> 20, n >> 20);
            last = std::time::Instant::now();
        }
    }
    if n >= CHUNK as u64 {
        eprintln!("\r{} MiB  OK", n >> 20);
    }
    Ok(hash.finalize().into())
}
fn header(size: u64, sector: u32) -> Vec<u8> {
    [MAGIC.as_slice(), &size.to_le_bytes(), &sector.to_le_bytes()].concat()
}
fn regular(path: &Path) -> Res<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    require(f.metadata()?.is_file(), "Expected a regular file")?;
    Ok(f)
}
fn save(src: &mut File, size: u64, sector: u32, out: &Path) -> Res<()> {
    require(!out.try_exists()?, "Destination already exists")?;
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if Path::new("/run/sanctuary-live").exists() {
        require(
            fs::canonicalize(parent)?.starts_with("/backup"),
            "Save under /backup",
        )?;
    }
    let mut tmp = tempfile::Builder::new()
        .prefix(".sanctuary-image-")
        .tempfile_in(parent)?;
    let f = tmp.as_file_mut();
    f.set_permissions(fs::Permissions::from_mode(0o600))?;
    let head = header(size, sector);
    f.write_all(&head)?;
    let digest = copy_n(src, f, size, Sha256::new_with_prefix(&head))?;
    f.write_all(&digest)?;
    f.sync_all()?;
    validate(f)?;
    tmp.persist_noclobber(out).map_err(|e| e.error)?;
    File::open(parent)?.sync_all()
}
#[derive(Debug)]
struct Image {
    size: u64,
    sector: u32,
    digest: [u8; 32],
}
fn validate(f: &mut File) -> Res<Image> {
    f.rewind()?;
    let mut head = [0; HEADER as usize];
    f.read_exact(&mut head)?;
    require(head.starts_with(MAGIC), "Invalid Sanctuary image")?;
    let size = u64::from_le_bytes(
        head[12..20]
            .try_into()
            .map_err(|_| invalid("Invalid header"))?,
    );
    let sector = u32::from_le_bytes(
        head[20..24]
            .try_into()
            .map_err(|_| invalid("Invalid header"))?,
    );
    require(
        size > 0
            && matches!(sector, 512 | 4096)
            && size % u64::from(sector) == 0
            && size.checked_add(HEADER + DIGEST) == Some(f.metadata()?.len()),
        "Invalid image geometry or length",
    )?;
    let digest = copy_n(f, &mut io::sink(), size, Sha256::new_with_prefix(head))?;
    let mut trailer = [0; 32];
    f.read_exact(&mut trailer)?;
    require(trailer == digest, "Damaged disk image")?;
    Ok(Image {
        size,
        sector,
        digest,
    })
}
fn write_checked(source: &mut File, target: &mut File, image: &Image, prefix: &[u8]) -> Res<()> {
    source.seek(SeekFrom::Start(prefix.len() as u64))?;
    target.rewind()?;
    let actual = copy_n(source, target, image.size, Sha256::new_with_prefix(prefix))?;
    target.sync_all()?;
    require(
        actual == image.digest,
        "Source changed during write. Target incomplete!",
    )?;
    target.rewind()?;
    let check = copy_n(
        target,
        &mut io::sink(),
        image.size,
        Sha256::new_with_prefix(prefix),
    )?;
    require(
        check == image.digest,
        "Read-back failed. Target incomplete!",
    )
}
fn iso(f: &mut File) -> Res<Image> {
    let size = f.metadata()?.len();
    require(
        (1024 * 1024..=4 * 1024 * 1024 * 1024u64).contains(&size) && size % 512 == 0,
        "Invalid image size",
    )?;
    let mut descriptor = [0; 72];
    f.seek(SeekFrom::Start(32768))?;
    f.read_exact(&mut descriptor)?;
    require(
        descriptor.starts_with(b"\x01CD001\x01")
            && (descriptor[40..72].starts_with(b"SANCTUARY_11 ")
                || descriptor[40..72].starts_with(b"SANCTUARY_12 ")),
        "Expected Sanctuary recovery ISO",
    )?;
    f.rewind()?;
    let digest = copy_n(f, &mut io::sink(), size, Sha256::new())?;
    Ok(Image {
        size,
        sector: 512,
        digest,
    })
}
fn choose(de: bool, usb: bool) -> Res<Disk> {
    let list = disks()?;
    for disk in list.iter().filter(|d| !usb || d.usb) {
        println!(
            "{}  {} MiB  {:?} {:?}  {} {}",
            disk.path.display(),
            disk.size >> 20,
            disk.model,
            disk.serial,
            if disk.usb { "USB" } else { "" },
            if disk.readonly { "RO" } else { "" }
        );
    }
    let name = ask(if de {
        "Ganzer Datenträger, z. B. /dev/sdb"
    } else {
        "Whole disk, e.g. /dev/sdb"
    })?;
    list.into_iter()
        .find(|d| (!usb || d.usb) && d.path.as_os_str() == name.as_str())
        .ok_or_else(|| invalid("Unknown or ineligible device"))
}
fn confirm(disk: &Disk, de: bool) -> Res<()> {
    require(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "Interactive terminal required",
    )?;
    let token = format!("ERASE {}", disk.path.display());
    println!(
        "{}\n{}  {} bytes  {:?} {:?}\n{}",
        if de {
            "WARNUNG! Alle Daten auf dem Ziel gehen verloren. Nicht unterbrechen."
        } else {
            "WARNING! All data on target will be lost. Do not interrupt."
        },
        disk.path.display(),
        disk.size,
        disk.model,
        disk.serial,
        token
    );
    require(
        ask(if de {
            "Zum Löschen die letzte Zeile exakt eingeben"
        } else {
            "Type the last line to erase"
        })? == token,
        "Cancelled",
    )
}
fn same_geometry(image: &Image, disk: &Disk) -> Res<()> {
    require(
        disk.size == image.size && disk.sector == image.sector,
        "Target size and logical sector size must match exactly",
    )
}
pub fn menu(de: bool) -> Res<()> {
    let l = |g, e| if de { g } else { e };
    println!(
        "{}",
        l(
            "Offline-Systemabbild · Alle Partitionen eines Laufwerks inklusive freiem Speicher. Unverschlüsselt. Nur vertrauenswürdige Medien verwenden.",
            "Offline disk image · All partitions and free space on one disk. Unencrypted. Only use trusted media."
        )
    );
    let op = ask(l(
        "1 System sichern   2 System wiederherstellen   3 Abbild prüfen   4 Recovery-USB schreiben   0 Zurück",
        "1 Back up disk   2 Restore disk   3 Verify image   4 Write recovery USB   0 Back",
    ))?;
    if op == "1" {
        let disk = choose(de, false)?;
        let out = PathBuf::from(ask(l(
            "Neue .san-Datei auf separatem Laufwerk",
            "New .san file on a separate disk",
        ))?);
        println!("{} → {:?}  {} bytes", disk.path.display(), out, disk.size);
        if ask(l("Zum Sichern JA eingeben", "Type YES to back up"))? != l("JA", "YES") {
            return Ok(());
        }
        let mut src = disk.open(false)?;
        save(&mut src, disk.size, disk.sector, &out)?;
    } else if matches!(op.as_str(), "2" | "3" | "4") {
        let usb = op == "4";
        let path = ask(if usb {
            "Sanctuary ISO"
        } else {
            l("Pfad zur .san-Datei", "Path to .san file")
        })?;
        let mut source = regular(Path::new(&path))?;
        let image = if usb {
            iso(&mut source)?
        } else {
            validate(&mut source)?
        };
        println!(
            "{} bytes · {} B/sector · SHA-256 {}",
            image.size,
            image.sector,
            hex::encode(image.digest)
        );
        if op != "3" {
            let disk = choose(de, usb)?;
            println!("{path:?} → {}", disk.path.display());
            flash(&mut source, &image, &disk, usb, || confirm(&disk, de))?;
        }
    } else {
        return Ok(());
    }
    println!(
        "{}",
        l("Abgeschlossen und geprüft.", "Completed and verified.")
    );
    Ok(())
}

fn flash(
    source: &mut File,
    image: &Image,
    disk: &Disk,
    usb: bool,
    authorize: impl FnOnce() -> Res<()>,
) -> Res<()> {
    if usb {
        require(
            disk.usb && disk.sector == 512 && disk.size >= image.size,
            "Expected USB disk with 512-byte sectors and sufficient space",
        )?
    } else {
        same_geometry(image, disk)?;
    }
    let mut target = disk.open(true)?;

    authorize()?;
    let prefix = if usb {
        Vec::new()
    } else {
        header(image.size, image.sector)
    };
    if usb && disk.size - image.size >= 32768 {
        target.seek(SeekFrom::End(-32768))?;
        target.write_all(&[0; 32768])?;
    }

    write_checked(source, &mut target, image, &prefix)
}
impl Disk {
    fn key(&self) -> String {
        hex::encode(Sha256::digest(format!("{self:?}").as_bytes()))
    }
}
pub fn drive(op: &str, key: &str, path: &Path, confirmation: &str) -> Res<()> {
    if op == "list" {
        for d in disks()?.into_iter().filter(|d| d.seq != 0 && !d.readonly) {
            println!(
                "{}\t{}\t{}\t{} MiB · {:?} {:?}",
                d.key(),
                d.path.display(),
                d.usb,
                d.size >> 20,
                d.model,
                d.serial
            );
        }
        return Ok(());
    }
    require(path.is_absolute(), "Absolute path required")?;
    if op == "verify" {
        let image = validate(&mut regular(path)?)?;
        println!(
            "{} bytes · SHA-256 {}",
            image.size,
            hex::encode(image.digest)
        );
        return Ok(());
    }
    require(
        matches!(op, "backup" | "restore" | "usb"),
        "Invalid operation",
    )?;
    let disk = disks()?
        .into_iter()
        .find(|d| d.seq != 0 && d.key() == key)
        .ok_or_else(|| invalid("Drive changed. Refresh list."))?;
    let expected = if op == "backup" { "SAVE" } else { "ERASE" };
    require(
        confirmation == format!("{expected} {}", disk.path.display()),
        "Confirmation mismatch",
    )?;
    if op == "backup" {
        require(
            path.extension().is_some_and(|ext| ext == "san"),
            "Expected .san",
        )?;
        let mut source = disk.open(false)?;
        return save(&mut source, disk.size, disk.sector, path);
    }
    let mut source = regular(path)?;
    let usb = op == "usb";
    let image = if usb {
        iso(&mut source)?
    } else {
        validate(&mut source)?
    };
    flash(&mut source, &image, &disk, usb, || Ok(()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_roundtrip_and_no_overwrite() -> Res<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("disk.san");
        let bytes = vec![42u8; CHUNK + 512];
        let mut src = tempfile::tempfile()?;
        src.write_all(&bytes)?;
        src.rewind()?;
        save(&mut src, bytes.len() as u64, 512, &path)?;
        assert!(save(&mut src, 512, 512, &path).is_err());
        let mut f = regular(&path)?;
        let img = validate(&mut f)?;
        let mut out = tempfile::tempfile()?;
        write_checked(&mut f, &mut out, &img, &header(img.size, img.sector))?;
        out.rewind()?;
        let mut restored = Vec::new();
        out.read_to_end(&mut restored)?;
        assert_eq!(restored, bytes);
        Ok(())
    }
    #[test]
    fn corrupt_truncated_and_extended_images_fail() -> Res<()> {
        let mut f = tempfile::tempfile()?;
        let mut data = header(512, 512);
        data.resize(536, 0);
        data.extend_from_slice(&Sha256::digest(&data));
        f.write_all(&data)?;
        validate(&mut f)?;
        f.write_all(&[0])?;
        assert!(validate(&mut f).is_err());
        f.set_len(data.len() as u64)?;
        f.seek(SeekFrom::Start(30))?;
        f.write_all(&[1])?;
        assert!(validate(&mut f).is_err());
        f.set_len(535)?;
        assert!(validate(&mut f).is_err());
        assert!(iso(&mut f).is_err());
        Ok(())
    }
}
