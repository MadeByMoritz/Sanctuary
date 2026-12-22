// SPDX-License-Identifier: LicenseRef-MOL-1.0
pub mod messages;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::{CString, OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use thiserror::Error;
pub use uuid::Uuid;

const SCHEMA_VERSION: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 1_000_000;
const MAX_PATH_DEPTH: usize = 256;
const COPY_BUFFER_SIZE: usize = 64 * 1024;

#[derive(Debug, Error)]
pub enum SanctuaryError {
    #[error("invalid source: expected an existing directory")]
    InvalidSource,
    #[error("repository cannot be inside the source directory")]
    RepositoryInsideSource,
    #[error("the source contains a symbolic link or unsupported filesystem entry")]
    UnsupportedEntry,
    #[error("the source changed while it was being backed up")]
    SourceChanged,
    #[error("the supplied plan hash does not match the current plan")]
    PlanMismatch,
    #[error("a confirmation hash is required before writing a backup")]
    ConfirmationRequired,
    #[error("repository is busy or contains a stale lock file")]
    RepositoryLocked,
    #[error("repository format is missing, invalid, or unsupported")]
    InvalidRepository,
    #[error("invalid snapshot identifier")]
    InvalidSnapshotId,
    #[error("snapshot manifest is invalid or unsupported")]
    InvalidManifest,
    #[error("snapshot integrity check failed")]
    IntegrityFailure,
    #[error("restore destination must not already exist")]
    DestinationExists,
    #[error("restore destination parent must be an existing directory")]
    InvalidDestination,
    #[error("{operation} failed ({kind})")]
    Io {
        operation: &'static str,
        kind: io::ErrorKind,
    },
    #[error("select an existing relative file or directory from the snapshot")]
    InvalidSelection,
    #[error("source, repository and destination must be separate")]
    Overlap,
    #[error("serialization failed")]
    Serialization,
}

impl SanctuaryError {
    fn io(operation: &'static str, error: io::Error) -> Self {
        Self::Io {
            operation,
            kind: error.kind(),
        }
    }
}

pub type Result<T> = std::result::Result<T, SanctuaryError>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PlannedEntry {
    pub path: Vec<String>,
    pub kind: EntryKind,
    pub size: u64,
    pub mode: u32,
    pub device: u64,
    pub inode: u64,
    modified_nanos: Option<u128>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Directory,
    File,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BackupPlan {
    pub schema_version: u32,
    pub source: String,
    pub repository: String,
    pub source_device: u64,
    pub source_inode: u64,
    pub entries: Vec<PlannedEntry>,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PlanOutput {
    pub plan_hash: String,
    pub plan: BackupPlan,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SnapshotManifest {
    pub schema_version: u32,
    pub snapshot_id: Uuid,
    pub created_unix_seconds: u64,
    pub source_label: String,
    pub entries: Vec<ManifestEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ManifestEntry {
    pub path: Vec<String>,
    pub kind: EntryKind,
    pub size: u64,
    pub mode: u32,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SnapshotSummary {
    pub snapshot_id: Uuid,
    pub created_unix_seconds: u64,
    pub entries: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RepositoryMarker {
    schema_version: u32,
    repository_id: Uuid,
}

struct RepositoryLock {
    path: PathBuf,
}

struct TemporaryFile {
    path: PathBuf,
    published: bool,
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl RepositoryLock {
    fn acquire(repository: &Path) -> Result<Self> {
        let path = repository.join(".sanctuary.lock");
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                SanctuaryError::RepositoryLocked
            } else {
                SanctuaryError::io("acquiring repository lock", error)
            }
        })?;
        let lock = Self { path };
        writeln!(file, "{}", std::process::id())
            .map_err(|error| SanctuaryError::io("writing repository lock", error))?;
        file.sync_all()
            .map_err(|error| SanctuaryError::io("syncing repository lock", error))?;
        Ok(lock)
    }
}

impl Drop for RepositoryLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub fn create_plan(source: &Path, repository: &Path) -> Result<PlanOutput> {
    if source.as_os_str().is_empty() || source.is_symlink() {
        return Err(SanctuaryError::InvalidSource);
    }
    if repository.as_os_str().is_empty() || repository.is_symlink() {
        return Err(SanctuaryError::InvalidRepository);
    }
    let source = fs::canonicalize(source).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            SanctuaryError::InvalidSource
        } else {
            SanctuaryError::io("resolving source directory", error)
        }
    })?;
    if !source.is_dir() {
        return Err(SanctuaryError::InvalidSource);
    }
    let repository = resolve_repository_path(repository)?;
    if repository.starts_with(&source) {
        return Err(SanctuaryError::RepositoryInsideSource);
    }

    if source.starts_with(&repository) {
        return Err(SanctuaryError::Overlap);
    }
    let source_directory = open_directory(&source)?;
    let source_metadata = source_directory
        .metadata()
        .map_err(|error| SanctuaryError::io("reading source metadata", error))?;
    let mut entries = Vec::new();
    scan_directory(&source_directory, &[], &mut entries, 0)?;
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    let total_bytes = entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::File)
        .try_fold(0_u64, |total, entry| total.checked_add(entry.size))
        .ok_or(SanctuaryError::InvalidManifest)?;
    let plan = BackupPlan {
        schema_version: SCHEMA_VERSION,
        source: source
            .to_str()
            .ok_or(SanctuaryError::InvalidSource)?
            .to_owned(),
        repository: repository
            .to_str()
            .ok_or(SanctuaryError::InvalidDestination)?
            .to_owned(),
        source_device: metadata_device(&source_metadata),
        source_inode: metadata_inode(&source_metadata),
        entries,
        total_bytes,
    };
    let bytes = serde_json::to_vec(&plan).map_err(|_| SanctuaryError::Serialization)?;
    let plan_hash = hex::encode(Sha256::digest(bytes));
    Ok(PlanOutput { plan_hash, plan })
}

pub fn create_backup(source: &Path, repository: &Path, confirm: &str) -> Result<Uuid> {
    if confirm.is_empty() {
        return Err(SanctuaryError::ConfirmationRequired);
    }
    let plan = create_plan(source, repository)?;
    if !constant_time_eq(confirm.as_bytes(), plan.plan_hash.as_bytes()) {
        return Err(SanctuaryError::PlanMismatch);
    }

    let repository = PathBuf::from(&plan.plan.repository);
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&repository)
        .map_err(|error| SanctuaryError::io("creating repository", error))?;
    let repository = fs::canonicalize(&repository)
        .map_err(|error| SanctuaryError::io("resolving repository", error))?;
    if repository.to_str() != Some(plan.plan.repository.as_str()) {
        return Err(SanctuaryError::PlanMismatch);
    }
    let _lock = RepositoryLock::acquire(&repository)?;
    initialize_repository(&repository)?;
    let objects = repository.join("objects");
    let snapshots = repository.join("snapshots");
    create_directory(&objects, "creating object store")?;
    create_directory(&snapshots, "creating snapshot store")?;

    let current_plan = create_plan(Path::new(&plan.plan.source), &repository)?;
    if current_plan.plan != plan.plan {
        return Err(SanctuaryError::PlanMismatch);
    }
    let source_root = open_directory(Path::new(&plan.plan.source))?;
    let source_metadata = source_root
        .metadata()
        .map_err(|error| SanctuaryError::io("checking source identity", error))?;
    if metadata_device(&source_metadata) != plan.plan.source_device
        || metadata_inode(&source_metadata) != plan.plan.source_inode
    {
        return Err(SanctuaryError::SourceChanged);
    }

    let snapshot_id = Uuid::new_v4();
    let final_snapshot = snapshots.join(snapshot_id.to_string());
    let temp_dir = tempfile::Builder::new()
        .prefix(".staging-")
        .tempdir_in(&snapshots)
        .map_err(|error| SanctuaryError::io("creating snapshot staging directory", error))?;

    let mut manifest_entries = Vec::with_capacity(plan.plan.entries.len());
    for entry in &plan.plan.entries {
        match entry.kind {
            EntryKind::Directory => manifest_entries.push(ManifestEntry {
                path: entry.path.clone(),
                kind: EntryKind::Directory,
                size: 0,
                mode: entry.mode,
                sha256: None,
            }),
            EntryKind::File => {
                let hash = store_object(&source_root, entry, &objects)?;
                manifest_entries.push(ManifestEntry {
                    path: entry.path.clone(),
                    kind: EntryKind::File,
                    size: entry.size,
                    mode: entry.mode,
                    sha256: Some(hash),
                });
            }
        }
    }

    let after_plan = create_plan(Path::new(&plan.plan.source), &repository)?;
    if after_plan.plan != plan.plan {
        return Err(SanctuaryError::SourceChanged);
    }

    let created_unix_seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| SanctuaryError::InvalidManifest)?
        .as_secs();
    let manifest = SnapshotManifest {
        schema_version: SCHEMA_VERSION,
        snapshot_id,
        created_unix_seconds,
        source_label: Path::new(&plan.plan.source)
            .file_name()
            .unwrap_or_else(|| OsStr::new("source"))
            .to_string_lossy()
            .into_owned(),
        entries: manifest_entries,
    };
    validate_manifest(&manifest)?;
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|_| SanctuaryError::Serialization)?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(SanctuaryError::InvalidManifest);
    }
    let manifest_path = temp_dir.path().join("manifest.json");
    write_new_file(&manifest_path, &manifest_bytes, "writing snapshot manifest")?;
    write_new_file(
        &temp_dir.path().join("manifest.sha256"),
        hex::encode(Sha256::digest(&manifest_bytes)).as_bytes(),
        "writing manifest checksum",
    )?;
    File::open(temp_dir.path())
        .and_then(|directory| directory.sync_all())
        .map_err(|error| SanctuaryError::io("syncing snapshot staging directory", error))?;

    sync_directory(&objects)?;
    let staged_path = temp_dir.keep();
    if let Err(error) = rename_noreplace(&staged_path, &final_snapshot) {
        let _ = fs::remove_dir_all(&staged_path);
        return Err(SanctuaryError::io("publishing snapshot", error));
    }
    sync_directory(&snapshots)?;
    Ok(snapshot_id)
}

pub fn list_snapshots(repository: &Path) -> Result<Vec<SnapshotSummary>> {
    let (items, failed) = catalog(repository)?;
    if failed > 0 {
        return Err(SanctuaryError::InvalidManifest);
    }
    Ok(items)
}
/// Recovery can continue with readable snapshots even if one manifest was lost.
pub fn catalog(repository: &Path) -> Result<(Vec<SnapshotSummary>, usize)> {
    let mut failed = 0;
    let repository = validate_repository(repository)?;
    let snapshots = repository.join("snapshots");
    let mut results = Vec::new();
    let entries =
        fs::read_dir(snapshots).map_err(|error| SanctuaryError::io("listing snapshots", error))?;
    for entry in entries {
        let entry = entry.map_err(|error| SanctuaryError::io("reading snapshot entry", error))?;
        if !entry
            .file_type()
            .map_err(|error| SanctuaryError::io("checking snapshot entry", error))?
            .is_dir()
        {
            continue;
        }
        if entry.file_name().to_string_lossy().starts_with(".staging-") {
            continue;
        }
        let name = entry.file_name();
        let Some(snapshot_id) = name
            .to_str()
            .and_then(|s| Uuid::parse_str(s).ok())
            .filter(|id| name == OsStr::new(&id.to_string()))
        else {
            failed += 1;
            continue;
        };
        let Ok(manifest) = read_manifest(&repository, snapshot_id) else {
            failed += 1;
            continue;
        };
        let total_bytes = manifest
            .entries
            .iter()
            .filter(|item| item.kind == EntryKind::File)
            .try_fold(0_u64, |total, item| total.checked_add(item.size))
            .ok_or(SanctuaryError::InvalidManifest)?;
        results.push(SnapshotSummary {
            snapshot_id,
            created_unix_seconds: manifest.created_unix_seconds,
            entries: manifest.entries.len(),
            total_bytes,
        });
    }
    results.sort_by_key(|item| item.created_unix_seconds);
    Ok((results, failed))
}

pub fn verify_snapshot(repository: &Path, snapshot_id: Uuid) -> Result<SnapshotSummary> {
    let repository = validate_repository(repository)?;
    let manifest = read_manifest(&repository, snapshot_id)?;
    verify_manifest(&repository, &manifest)
}

fn verify_manifest(repository: &Path, manifest: &SnapshotManifest) -> Result<SnapshotSummary> {
    let snapshot_id = manifest.snapshot_id;
    for entry in &manifest.entries {
        if let Some(expected_hash) = &entry.sha256 {
            let object_path = repository.join("objects").join(expected_hash);
            let (actual_hash, actual_size) = hash_file(&object_path, "reading backup object")?;
            if actual_hash != *expected_hash || actual_size != entry.size {
                return Err(SanctuaryError::IntegrityFailure);
            }
        }
    }
    let total_bytes = manifest
        .entries
        .iter()
        .filter(|item| item.kind == EntryKind::File)
        .try_fold(0_u64, |total, item| total.checked_add(item.size))
        .ok_or(SanctuaryError::InvalidManifest)?;
    Ok(SnapshotSummary {
        snapshot_id,
        created_unix_seconds: manifest.created_unix_seconds,
        entries: manifest.entries.len(),
        total_bytes,
    })
}

pub fn restore_snapshot(
    repository: &Path,
    snapshot_id: Uuid,
    destination: &Path,
    dry_run: bool,
) -> Result<SnapshotSummary> {
    restore_selection(repository, snapshot_id, destination, None, dry_run)
}

/// Paths are relative to the snapshot root. Never interpret them as commands.
pub fn contents(repository: &Path, id: Uuid) -> Result<Vec<PathBuf>> {
    let repo = validate_repository(repository)?;
    let manifest = read_manifest(&repo, id)?;
    manifest
        .entries
        .iter()
        .map(|e| append_encoded_path(Path::new(""), &e.path))
        .collect()
}

pub fn restore_selection(
    repository: &Path,
    snapshot_id: Uuid,
    destination: &Path,
    selection: Option<&Path>,
    dry_run: bool,
) -> Result<SnapshotSummary> {
    let repository = validate_repository(repository)?;
    let (parent, destination) = validate_destination(destination)?;
    if destination.starts_with(&repository) {
        return Err(SanctuaryError::Overlap);
    }
    let mut manifest = read_manifest(&repository, snapshot_id)?;
    if let Some(selected) = selection {
        let path = selected
            .components()
            .map(|c| match c {
                std::path::Component::Normal(name) => Ok(hex::encode(os_bytes(name))),
                _ => Err(SanctuaryError::InvalidSelection),
            })
            .collect::<Result<Vec<_>>>()?;
        if !manifest.entries.iter().any(|e| e.path == path) {
            return Err(SanctuaryError::InvalidSelection);
        }
        manifest
            .entries
            .retain(|e| e.path.starts_with(&path) || path.starts_with(&e.path));
    }
    let summary = verify_manifest(&repository, &manifest)?;
    if dry_run {
        return Ok(summary);
    }

    let temp_dir = tempfile::Builder::new()
        .prefix(".sanctuary-restore-")
        .tempdir_in(&parent)
        .map_err(|error| SanctuaryError::io("creating restore staging directory", error))?;
    let root = temp_dir.path();
    set_mode(root, 0o700)?;

    for entry in manifest
        .entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Directory)
    {
        let path = append_encoded_path(root, &entry.path)?;
        fs::create_dir_all(path)
            .map_err(|error| SanctuaryError::io("creating restore directory", error))?;
    }
    for entry in manifest
        .entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::File)
    {
        let output = append_encoded_path(root, &entry.path)?;
        let parent = output.parent().ok_or(SanctuaryError::InvalidManifest)?;
        fs::create_dir_all(parent)
            .map_err(|error| SanctuaryError::io("creating restore parent", error))?;
        let hash = entry
            .sha256
            .as_ref()
            .ok_or(SanctuaryError::InvalidManifest)?;
        let input = repository.join("objects").join(hash);
        copy_verified_object(&input, &output, hash, entry.size)?;
        set_mode(&output, entry.mode)?;
    }
    let mut directories = manifest
        .entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Directory)
        .collect::<Vec<_>>();
    directories.sort_by_key(|entry| std::cmp::Reverse(entry.path.len()));
    for entry in &directories {
        sync_directory(&append_encoded_path(root, &entry.path)?)?;
    }
    sync_directory(root)?;
    for entry in directories {
        let path = append_encoded_path(root, &entry.path)?;
        set_mode(&path, entry.mode)?;
    }

    let staged = temp_dir.keep();
    if let Err(error) = rename_noreplace(&staged, &destination) {
        let _ = fs::remove_dir_all(&staged);
        if error.kind() == io::ErrorKind::AlreadyExists {
            return Err(SanctuaryError::DestinationExists);
        }
        return Err(SanctuaryError::io("publishing restored files", error));
    }
    sync_directory(&parent)?;
    Ok(summary)
}

fn resolve_repository_path(path: &Path) -> Result<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| SanctuaryError::io("resolving working directory", error))?
            .join(path)
    };
    let mut existing = absolute.as_path();
    let mut suffix = Vec::new();
    while !existing.exists() {
        let name = existing
            .file_name()
            .ok_or(SanctuaryError::InvalidDestination)?;
        suffix.push(name.to_os_string());
        existing = existing
            .parent()
            .ok_or(SanctuaryError::InvalidDestination)?;
    }
    let mut resolved = fs::canonicalize(existing)
        .map_err(|error| SanctuaryError::io("resolving repository parent", error))?;
    for component in suffix.iter().rev() {
        resolved.push(component);
    }
    if !resolved.to_str().is_some() {
        return Err(SanctuaryError::InvalidDestination);
    }
    Ok(resolved)
}

fn scan_directory(
    directory: &File,
    parent_path: &[String],
    entries: &mut Vec<PlannedEntry>,
    depth: usize,
) -> Result<()> {
    if depth > MAX_PATH_DEPTH {
        return Err(SanctuaryError::InvalidManifest);
    }
    let path = directory_handle_path(directory);
    let mut children = fs::read_dir(&path)
        .map_err(|error| SanctuaryError::io("reading source directory", error))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|error| SanctuaryError::io("reading source entry", error))?;
    children.sort_by_key(|entry| os_bytes(&entry.file_name()));
    for child in children {
        let name = child.file_name();
        let child_path = path.join(&name);
        let entry_metadata = fs::symlink_metadata(&child_path)
            .map_err(|error| SanctuaryError::io("reading source metadata", error))?;
        if entry_metadata.file_type().is_symlink() {
            return Err(SanctuaryError::UnsupportedEntry);
        }
        let mut encoded = parent_path.to_vec();
        encoded.push(hex::encode(os_bytes(&name)));
        if entry_metadata.is_dir() {
            let child_directory = open_directory(&child_path)?;
            let metadata = child_directory
                .metadata()
                .map_err(|error| SanctuaryError::io("checking source directory", error))?;
            if metadata_device(&metadata) != metadata_device(&entry_metadata)
                || metadata_inode(&metadata) != metadata_inode(&entry_metadata)
            {
                return Err(SanctuaryError::SourceChanged);
            }
            push_planned_entry(
                entries,
                PlannedEntry {
                    path: encoded.clone(),
                    kind: EntryKind::Directory,
                    size: 0,
                    mode: metadata_mode(&metadata),
                    device: metadata_device(&metadata),
                    inode: metadata_inode(&metadata),
                    modified_nanos: modified_nanos(&metadata),
                },
            )?;
            scan_directory(&child_directory, &encoded, entries, depth + 1)?;
        } else {
            if !entry_metadata.is_file() {
                return Err(SanctuaryError::UnsupportedEntry);
            }
            let file = open_readonly_nofollow(&child_path, "opening source file")?;
            let metadata = file
                .metadata()
                .map_err(|error| SanctuaryError::io("checking source file", error))?;
            if metadata_device(&metadata) != metadata_device(&entry_metadata)
                || metadata_inode(&metadata) != metadata_inode(&entry_metadata)
            {
                return Err(SanctuaryError::SourceChanged);
            }
            push_planned_entry(
                entries,
                PlannedEntry {
                    path: encoded,
                    kind: EntryKind::File,
                    size: metadata.len(),
                    mode: metadata_mode(&metadata),
                    device: metadata_device(&metadata),
                    inode: metadata_inode(&metadata),
                    modified_nanos: modified_nanos(&metadata),
                },
            )?;
        }
    }
    Ok(())
}

fn push_planned_entry(entries: &mut Vec<PlannedEntry>, entry: PlannedEntry) -> Result<()> {
    if entries.len() >= MAX_ENTRIES {
        return Err(SanctuaryError::InvalidManifest);
    }
    entries.push(entry);
    Ok(())
}

fn append_encoded_path(root: &Path, encoded: &[String]) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    if encoded.is_empty() {
        return Err(SanctuaryError::InvalidManifest);
    }
    for component in encoded {
        path.push(decode_component(component)?);
    }
    Ok(path)
}

fn decode_component(component: &str) -> Result<OsString> {
    let bytes = hex::decode(component).map_err(|_| SanctuaryError::InvalidManifest)?;
    if bytes.is_empty() || bytes.contains(&0) || bytes == b"." || bytes == b".." {
        return Err(SanctuaryError::InvalidManifest);
    }
    #[cfg(unix)]
    let component = {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(bytes)
    };
    #[cfg(not(unix))]
    let component =
        OsString::from(String::from_utf8(bytes).map_err(|_| SanctuaryError::InvalidManifest)?);
    if component
        .to_string_lossy()
        .contains(std::path::MAIN_SEPARATOR)
    {
        return Err(SanctuaryError::InvalidManifest);
    }
    Ok(component)
}

fn store_object(root: &File, expected: &PlannedEntry, objects: &Path) -> Result<String> {
    let mut input = open_source_file(root, &expected.path)?;
    let before = input
        .metadata()
        .map_err(|error| SanctuaryError::io("checking source file", error))?;
    if !before.is_file()
        || before.len() != expected.size
        || metadata_mode(&before) != expected.mode
        || metadata_device(&before) != expected.device
        || metadata_inode(&before) != expected.inode
        || modified_nanos(&before) != expected.modified_nanos
    {
        return Err(SanctuaryError::SourceChanged);
    }

    let temporary = objects.join(format!(".staging-{}", Uuid::new_v4()));
    let mut output = create_private_file(&temporary)
        .map_err(|error| SanctuaryError::io("creating backup object", error))?;
    let mut temporary_file = TemporaryFile {
        path: temporary.clone(),
        published: false,
    };
    let mut hasher = Sha256::new();
    let mut copied = 0_u64;
    let mut buffer = [0_u8; COPY_BUFFER_SIZE];
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|error| SanctuaryError::io("reading source file", error))?;
        if count == 0 {
            break;
        }
        let next_size = copied
            .checked_add(count as u64)
            .ok_or(SanctuaryError::SourceChanged)?;
        if next_size > expected.size {
            return Err(SanctuaryError::SourceChanged);
        }
        output
            .write_all(&buffer[..count])
            .map_err(|error| SanctuaryError::io("writing backup object", error))?;
        hasher.update(&buffer[..count]);
        copied = next_size;
    }
    output
        .sync_all()
        .map_err(|error| SanctuaryError::io("syncing backup object", error))?;
    drop(output);

    let after = input
        .metadata()
        .map_err(|error| SanctuaryError::io("rechecking source file", error))?;
    if copied != expected.size
        || after.len() != expected.size
        || metadata_mode(&after) != expected.mode
        || metadata_device(&after) != expected.device
        || metadata_inode(&after) != expected.inode
        || modified_nanos(&after) != expected.modified_nanos
    {
        return Err(SanctuaryError::SourceChanged);
    }

    let hash = hex::encode(hasher.finalize());
    let target = objects.join(&hash);
    match fs::symlink_metadata(&target) {
        Ok(metadata) => {
            if !metadata.file_type().is_file() {
                return Err(SanctuaryError::IntegrityFailure);
            }
            let (existing_hash, existing_size) =
                hash_file(&target, "checking existing backup object")?;
            if existing_hash != hash || existing_size != copied {
                return Err(SanctuaryError::IntegrityFailure);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match rename_noreplace(&temporary, &target) {
                Ok(()) => temporary_file.published = true,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let (existing_hash, existing_size) =
                        hash_file(&target, "checking existing backup object")?;
                    if existing_hash != hash || existing_size != copied {
                        return Err(SanctuaryError::IntegrityFailure);
                    }
                }
                Err(error) => {
                    return Err(SanctuaryError::io("publishing backup object", error));
                }
            }
        }
        Err(error) => {
            return Err(SanctuaryError::io("checking existing backup object", error));
        }
    }
    Ok(hash)
}

fn read_manifest(repository: &Path, snapshot_id: Uuid) -> Result<SnapshotManifest> {
    let snapshot_directory = repository.join("snapshots").join(snapshot_id.to_string());
    let directory_metadata = fs::symlink_metadata(&snapshot_directory)
        .map_err(|error| SanctuaryError::io("checking snapshot directory", error))?;
    if !directory_metadata.file_type().is_dir() {
        return Err(SanctuaryError::InvalidManifest);
    }
    let path = snapshot_directory.join("manifest.json");
    let file = open_readonly_nofollow(&path, "reading snapshot manifest")?;
    let metadata = file
        .metadata()
        .map_err(|error| SanctuaryError::io("reading snapshot manifest", error))?;
    if !metadata.is_file() || metadata.len() > MAX_MANIFEST_BYTES {
        return Err(SanctuaryError::InvalidManifest);
    }
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| SanctuaryError::io("reading snapshot manifest", error))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(SanctuaryError::InvalidManifest);
    }
    // Schema 1 archives from the original CLI predate the optional sidecar.
    let checksum = snapshot_directory.join("manifest.sha256");
    match fs::symlink_metadata(&checksum) {
        Ok(meta) if meta.is_file() && meta.len() == 64 => {
            let mut stored = [0; 64];
            open_readonly_nofollow(&checksum, "reading manifest checksum")?
                .read_exact(&mut stored)
                .map_err(|_| SanctuaryError::InvalidManifest)?;
            if stored != hex::encode(Sha256::digest(&bytes)).as_bytes() {
                return Err(SanctuaryError::InvalidManifest);
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        _ => return Err(SanctuaryError::InvalidManifest),
    }
    let manifest: SnapshotManifest =
        serde_json::from_slice(&bytes).map_err(|_| SanctuaryError::InvalidManifest)?;
    validate_manifest(&manifest)?;
    if manifest.snapshot_id != snapshot_id {
        return Err(SanctuaryError::InvalidManifest);
    }
    Ok(manifest)
}

fn validate_manifest(manifest: &SnapshotManifest) -> Result<()> {
    if manifest.schema_version != SCHEMA_VERSION || manifest.entries.len() > MAX_ENTRIES {
        return Err(SanctuaryError::InvalidManifest);
    }
    let mut directories = std::collections::HashSet::new();
    let mut total = 0_u64;
    let mut previous: Option<&[String]> = None;
    for entry in &manifest.entries {
        total = total
            .checked_add(entry.size)
            .ok_or(SanctuaryError::InvalidManifest)?;
        if entry.mode & !0o777 != 0 || entry.path.len() > MAX_PATH_DEPTH {
            return Err(SanctuaryError::InvalidManifest);
        }
        append_encoded_path(Path::new("/"), &entry.path)?;
        if previous.is_some_and(|path| path >= entry.path.as_slice()) {
            return Err(SanctuaryError::InvalidManifest);
        }
        if entry
            .path
            .iter()
            .any(|c| c.len() > 510 || c.bytes().any(|b| b.is_ascii_uppercase()))
            || (entry.path.len() > 1 && !directories.contains(&entry.path[..entry.path.len() - 1]))
        {
            return Err(SanctuaryError::InvalidManifest);
        }
        if entry.kind == EntryKind::Directory {
            directories.insert(entry.path.as_slice());
        }
        previous = Some(&entry.path);
        match entry.kind {
            EntryKind::Directory if entry.size == 0 && entry.sha256.is_none() => {}
            EntryKind::File => {
                let hash = entry
                    .sha256
                    .as_deref()
                    .ok_or(SanctuaryError::InvalidManifest)?;
                if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err(SanctuaryError::InvalidManifest);
                }
            }
            _ => return Err(SanctuaryError::InvalidManifest),
        }
    }
    Ok(())
}

fn hash_file(path: &Path, operation: &'static str) -> Result<(String, u64)> {
    let file = open_readonly_nofollow(path, operation)?;
    let metadata = file
        .metadata()
        .map_err(|error| SanctuaryError::io(operation, error))?;
    if !metadata.is_file() {
        return Err(SanctuaryError::IntegrityFailure);
    }
    let mut file = file;
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; COPY_BUFFER_SIZE];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| SanctuaryError::io(operation, error))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        total = total
            .checked_add(count as u64)
            .ok_or(SanctuaryError::IntegrityFailure)?;
    }
    Ok((hex::encode(hasher.finalize()), total))
}

fn copy_verified_object(source: &Path, destination: &Path, hash: &str, size: u64) -> Result<()> {
    let input = open_readonly_nofollow(source, "opening backup object for restore")?;
    let meta = input
        .metadata()
        .map_err(|e| SanctuaryError::io("checking object", e))?;
    if !meta.is_file() || meta.len() != size {
        return Err(SanctuaryError::IntegrityFailure);
    }
    let mut input = input.take(size.saturating_add(1));
    let mut output = create_private_file(destination)
        .map_err(|error| SanctuaryError::io("creating restored file", error))?;
    let mut hasher = Sha256::new();
    let mut copied = 0_u64;
    let mut buffer = [0_u8; COPY_BUFFER_SIZE];
    loop {
        let count = input
            .read(&mut buffer)
            .map_err(|error| SanctuaryError::io("reading backup object for restore", error))?;
        if count == 0 {
            break;
        }
        output
            .write_all(&buffer[..count])
            .map_err(|error| SanctuaryError::io("writing restored file", error))?;
        hasher.update(&buffer[..count]);
        copied = copied
            .checked_add(count as u64)
            .ok_or(SanctuaryError::IntegrityFailure)?;
    }
    output
        .sync_all()
        .map_err(|error| SanctuaryError::io("syncing restored file", error))?;
    let actual_hash = hex::encode(hasher.finalize());
    if copied != size || actual_hash != hash {
        return Err(SanctuaryError::IntegrityFailure);
    }
    Ok(())
}

fn validate_destination(destination: &Path) -> Result<(PathBuf, PathBuf)> {
    let absolute = if destination.is_absolute() {
        destination.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| SanctuaryError::io("resolving working directory", error))?
            .join(destination)
    };
    if fs::symlink_metadata(&absolute).is_ok() {
        return Err(SanctuaryError::DestinationExists);
    }
    let file_name = absolute
        .file_name()
        .filter(|name| *name != OsStr::new(".") && *name != OsStr::new(".."))
        .ok_or(SanctuaryError::InvalidDestination)?;
    let parent = absolute
        .parent()
        .ok_or(SanctuaryError::InvalidDestination)?;
    let parent = fs::canonicalize(parent).map_err(|_| SanctuaryError::InvalidDestination)?;
    if !parent.is_dir() {
        return Err(SanctuaryError::InvalidDestination);
    }
    Ok((parent.clone(), parent.join(file_name)))
}

fn create_private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_CLOEXEC);
    }
    options.open(path)
}

fn open_readonly_nofollow(path: &Path, operation: &'static str) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    options
        .open(path)
        .map_err(|error| SanctuaryError::io(operation, error))
}

fn open_directory(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(
            libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
        );
    }
    let directory = options
        .open(path)
        .map_err(|error| SanctuaryError::io("opening source directory", error))?;
    if !directory
        .metadata()
        .map_err(|error| SanctuaryError::io("checking source directory", error))?
        .is_dir()
    {
        return Err(SanctuaryError::UnsupportedEntry);
    }
    Ok(directory)
}

fn open_source_file(root: &File, encoded_path: &[String]) -> Result<File> {
    let (last, parents) = encoded_path
        .split_last()
        .ok_or(SanctuaryError::InvalidManifest)?;
    let mut directory = root
        .try_clone()
        .map_err(|error| SanctuaryError::io("opening source root", error))?;
    for component in parents {
        let path = directory_handle_path(&directory).join(decode_component(component)?);
        directory = open_directory(&path)?;
    }
    let path = directory_handle_path(&directory).join(decode_component(last)?);
    open_readonly_nofollow(&path, "opening source file")
}

fn directory_handle_path(directory: &File) -> PathBuf {
    use std::os::fd::AsRawFd;
    PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()))
}

fn modified_nanos(metadata: &fs::Metadata) -> Option<u128> {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
}

#[cfg(unix)]
fn metadata_device(metadata: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.dev()
}

#[cfg(not(unix))]
fn metadata_device(_metadata: &fs::Metadata) -> u64 {
    0
}

#[cfg(unix)]
fn metadata_inode(metadata: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.ino()
}

#[cfg(not(unix))]
fn metadata_inode(_metadata: &fs::Metadata) -> u64 {
    0
}

fn create_directory(path: &Path, operation: &'static str) -> Result<()> {
    fs::create_dir_all(path).map_err(|error| SanctuaryError::io(operation, error))?;
    let metadata =
        fs::symlink_metadata(path).map_err(|error| SanctuaryError::io(operation, error))?;
    if !metadata.file_type().is_dir() {
        return Err(SanctuaryError::InvalidDestination);
    }
    Ok(())
}

fn initialize_repository(repository: &Path) -> Result<()> {
    let marker_path = repository.join("repository.json");
    match fs::symlink_metadata(&marker_path) {
        Ok(_) => {
            read_repository_marker(repository)?;
            return Ok(());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(SanctuaryError::io("checking repository format", error));
        }
    }

    let entries = fs::read_dir(repository)
        .map_err(|error| SanctuaryError::io("checking repository contents", error))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| SanctuaryError::io("checking repository contents", error))?;
        if entry.file_name() != OsStr::new(".sanctuary.lock") {
            return Err(SanctuaryError::InvalidRepository);
        }
    }

    let marker = RepositoryMarker {
        schema_version: SCHEMA_VERSION,
        repository_id: Uuid::new_v4(),
    };
    let bytes = serde_json::to_vec_pretty(&marker).map_err(|_| SanctuaryError::Serialization)?;
    let temporary = repository.join(format!(".repository-staging-{}", Uuid::new_v4()));
    let mut file = create_private_file(&temporary)
        .map_err(|error| SanctuaryError::io("creating repository marker", error))?;
    let mut temporary_file = TemporaryFile {
        path: temporary.clone(),
        published: false,
    };
    file.write_all(&bytes)
        .map_err(|error| SanctuaryError::io("writing repository marker", error))?;
    file.sync_all()
        .map_err(|error| SanctuaryError::io("syncing repository marker", error))?;
    drop(file);
    match rename_noreplace(&temporary, &marker_path) {
        Ok(()) => temporary_file.published = true,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            read_repository_marker(repository)?;
        }
        Err(error) => {
            return Err(SanctuaryError::io("publishing repository marker", error));
        }
    }
    sync_directory(repository)?;
    Ok(())
}

fn validate_repository(repository: &Path) -> Result<PathBuf> {
    let repository = fs::canonicalize(repository)
        .map_err(|error| SanctuaryError::io("opening repository", error))?;
    read_repository_marker(&repository)?;
    for name in ["objects", "snapshots"] {
        let directory = repository.join(name);
        let metadata =
            fs::symlink_metadata(&directory).map_err(|_| SanctuaryError::InvalidRepository)?;
        if !metadata.file_type().is_dir() {
            return Err(SanctuaryError::InvalidRepository);
        }
    }
    Ok(repository)
}

fn read_repository_marker(repository: &Path) -> Result<RepositoryMarker> {
    let path = repository.join("repository.json");
    let file = open_readonly_nofollow(&path, "reading repository marker")?;
    let metadata = file
        .metadata()
        .map_err(|error| SanctuaryError::io("reading repository marker", error))?;
    if !metadata.is_file() || metadata.len() > MAX_MANIFEST_BYTES {
        return Err(SanctuaryError::InvalidRepository);
    }
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| SanctuaryError::io("reading repository marker", error))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(SanctuaryError::InvalidRepository);
    }
    let marker: RepositoryMarker =
        serde_json::from_slice(&bytes).map_err(|_| SanctuaryError::InvalidRepository)?;
    if marker.schema_version != SCHEMA_VERSION {
        return Err(SanctuaryError::InvalidRepository);
    }
    Ok(marker)
}

#[cfg(target_os = "linux")]
fn rename_noreplace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let source = CString::new(source.as_os_str().as_bytes()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "source path contains a null byte",
        )
    })?;
    let destination = CString::new(destination.as_os_str().as_bytes()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "destination path contains a null byte",
        )
    })?;
    // Both C strings remain alive for the syscall; the paths are passed only for this call.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            destination.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(target_os = "linux"))]
fn rename_noreplace(source: &Path, destination: &Path) -> io::Result<()> {
    if fs::symlink_metadata(destination).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(source, destination)
}

fn write_new_file(path: &Path, bytes: &[u8], operation: &'static str) -> Result<()> {
    let mut file =
        create_private_file(path).map_err(|error| SanctuaryError::io(operation, error))?;
    file.write_all(bytes)
        .map_err(|error| SanctuaryError::io(operation, error))?;
    file.sync_all()
        .map_err(|error| SanctuaryError::io(operation, error))?;
    Ok(())
}

fn sync_directory(path: &Path) -> Result<()> {
    File::open(path)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| SanctuaryError::io("syncing directory", error))
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file =
            File::open(path).map_err(|error| SanctuaryError::io("opening restored path", error))?;
        fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o777))
            .map_err(|error| SanctuaryError::io("setting restored permissions", error))?;
        file.sync_all()
            .map_err(|error| SanctuaryError::io("syncing restored permissions", error))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

#[cfg(unix)]
fn metadata_mode(metadata: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o777
}

#[cfg(not(unix))]
fn metadata_mode(_metadata: &fs::Metadata) -> u32 {
    0o644
}

#[cfg(unix)]
fn os_bytes(value: &OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    value.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn os_bytes(value: &OsStr) -> Vec<u8> {
    value.to_string_lossy().as_bytes().to_vec()
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0_u8, |difference, (left, right)| {
            difference | (left ^ right)
        })
        == 0
}

/// Format Unix time in UTC, including on rescue systems without timezone data.
pub fn timestamp(seconds: u64) -> String {
    let Ok(t) = libc::time_t::try_from(seconds) else {
        return seconds.to_string();
    };
    let mut out = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: gmtime_r writes a complete tm on success, and neither pointer escapes.
    let tm = unsafe {
        if libc::gmtime_r(&t, out.as_mut_ptr()).is_null() {
            return seconds.to_string();
        }
        out.assume_init()
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02} UTC",
        i64::from(tm.tm_year) + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    #[test]
    fn backup_verify_and_restore_round_trip() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        let repository = temporary.path().join("repository");
        let nested = source.join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("data.txt"), b"sanctuary").unwrap();
        fs::write(source.join("empty"), b"").unwrap();

        let plan = create_plan(&source, &repository).unwrap();
        let snapshot = create_backup(&source, &repository, &plan.plan_hash).unwrap();
        let summary = verify_snapshot(&repository, snapshot).unwrap();
        assert_eq!(summary.total_bytes, 9);
        assert_eq!(summary.entries, 3);

        let destination = temporary.path().join("restored");
        restore_snapshot(&repository, snapshot, &destination, false).unwrap();
        assert_eq!(
            fs::read(destination.join("nested/data.txt")).unwrap(),
            b"sanctuary"
        );
        assert_eq!(fs::read(destination.join("empty")).unwrap(), b"");
    }

    #[test]
    fn backup_requires_the_current_confirmation_hash() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file"), b"data").unwrap();
        let repository = temporary.path().join("repository");
        let plan = create_plan(&source, &repository).unwrap();

        assert!(matches!(
            create_backup(&source, &repository, "wrong"),
            Err(SanctuaryError::PlanMismatch)
        ));
        fs::write(source.join("file"), b"changed").unwrap();
        assert!(matches!(
            create_backup(&source, &repository, &plan.plan_hash),
            Err(SanctuaryError::PlanMismatch)
        ));
        assert!(!repository.exists());
    }

    #[test]
    fn backup_rejects_repositories_nested_in_the_source() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        fs::create_dir(&source).unwrap();
        assert!(matches!(
            create_plan(&source, &source.join("backup")),
            Err(SanctuaryError::RepositoryInsideSource)
        ));
    }

    #[test]
    fn backup_rejects_symbolic_links_without_following_them() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        fs::create_dir(&source).unwrap();
        let outside = temporary.path().join("outside");
        fs::write(&outside, b"secret").unwrap();
        symlink(&outside, source.join("link")).unwrap();

        assert!(matches!(
            create_plan(&source, &temporary.path().join("repository")),
            Err(SanctuaryError::UnsupportedEntry)
        ));
    }

    #[test]
    fn backup_and_restore_support_non_utf8_file_names() {
        use std::os::unix::ffi::OsStringExt;

        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        let repository = temporary.path().join("repository");
        fs::create_dir(&source).unwrap();
        let name = OsString::from_vec(vec![0xff, b'x']);
        fs::write(source.join(&name), b"binary name").unwrap();

        let plan = create_plan(&source, &repository).unwrap();
        let snapshot = create_backup(&source, &repository, &plan.plan_hash).unwrap();
        let destination = temporary.path().join("restored");
        restore_snapshot(&repository, snapshot, &destination, false).unwrap();
        assert_eq!(fs::read(destination.join(name)).unwrap(), b"binary name");
    }

    #[test]
    fn backup_refuses_to_initialize_a_nonempty_unmarked_repository() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        let repository = temporary.path().join("repository");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file"), b"data").unwrap();
        fs::create_dir(&repository).unwrap();
        fs::write(repository.join("keep.txt"), b"keep").unwrap();
        let plan = create_plan(&source, &repository).unwrap();

        assert!(matches!(
            create_backup(&source, &repository, &plan.plan_hash),
            Err(SanctuaryError::InvalidRepository)
        ));
        assert_eq!(fs::read(repository.join("keep.txt")).unwrap(), b"keep");
        assert!(!repository.join("repository.json").exists());
    }

    #[test]
    fn restore_rejects_traversal_in_a_tampered_manifest() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        let repository = temporary.path().join("repository");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file"), b"data").unwrap();
        let plan = create_plan(&source, &repository).unwrap();
        let snapshot = create_backup(&source, &repository, &plan.plan_hash).unwrap();
        let manifest_path = repository
            .join("snapshots")
            .join(snapshot.to_string())
            .join("manifest.json");
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        manifest["entries"][0]["path"] = serde_json::json!(["2e2e", "6576696c"]);
        fs::write(&manifest_path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        let destination = temporary.path().join("restored");

        assert!(matches!(
            restore_snapshot(&repository, snapshot, &destination, false),
            Err(SanctuaryError::InvalidManifest)
        ));
        assert!(!destination.exists());
        assert!(!temporary.path().join("evil").exists());
    }

    #[test]
    fn restore_never_overwrites_an_existing_destination() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        let repository = temporary.path().join("repository");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file"), b"original").unwrap();
        let plan = create_plan(&source, &repository).unwrap();
        let snapshot = create_backup(&source, &repository, &plan.plan_hash).unwrap();
        let destination = temporary.path().join("existing");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("keep"), b"keep").unwrap();

        assert!(matches!(
            restore_snapshot(&repository, snapshot, &destination, false),
            Err(SanctuaryError::DestinationExists)
        ));
        assert_eq!(fs::read(destination.join("keep")).unwrap(), b"keep");
    }

    #[test]
    fn verify_detects_modified_objects() {
        let temporary = tempdir().unwrap();
        let source = temporary.path().join("source");
        let repository = temporary.path().join("repository");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file"), b"original").unwrap();
        let plan = create_plan(&source, &repository).unwrap();
        let snapshot = create_backup(&source, &repository, &plan.plan_hash).unwrap();
        let manifest = read_manifest(&repository, snapshot).unwrap();
        let object = repository
            .join("objects")
            .join(manifest.entries[0].sha256.as_ref().unwrap());
        fs::write(object, b"tampered").unwrap();

        assert!(matches!(
            verify_snapshot(&repository, snapshot),
            Err(SanctuaryError::IntegrityFailure)
        ));
    }
}
