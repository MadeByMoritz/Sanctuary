mod console;
mod exchange;
mod system;
use clap::{Parser, Subcommand};
use sanctuary::{create_backup, create_plan, list_snapshots, restore_selection, verify_snapshot};
use std::{path::PathBuf, process::ExitCode};
use uuid::Uuid;

#[derive(Debug, Parser)]
#[command(
    name = "sanctuary",
    version,
    about = "Local-first file backup and recovery",
    long_about = "Create, inspect, verify, and restore local file snapshots. Run without arguments for the offline assistant. Backup data is not encrypted."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(hide = true)]
    ApplyPending,
    #[command(hide = true)]
    Drive {
        operation: String,
        #[arg(default_value = "")]
        identity: String,
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(default_value = "")]
        confirmation: String,
    },
    /// Offline whole-disk backup, verification, restore and recovery USB.
    System {
        #[arg(long,value_parser=["de","en"])]
        lang: Option<String>,
    },
    /// Interactive recovery with no desktop or network required.
    Recovery {
        #[arg(long,value_parser=["de","en"])]
        lang: Option<String>,
    },
    /// List file and directory names in a snapshot.
    Contents {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        snapshot: Uuid,
    },
    /// Preview a backup and print its confirmation hash.
    Plan {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Create a snapshot after confirming the current plan hash.
    Backup {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        confirm: String,
    },
    /// List snapshots in a repository.
    Snapshots {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Verify every object referenced by a snapshot.
    Verify {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        snapshot: Uuid,
        #[arg(long)]
        json: bool,
    },
    /// Restore a verified snapshot to a new directory.
    Restore {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        snapshot: Uuid,
        #[arg(long)]
        destination: PathBuf,
        /// Only recover this relative file or folder (including parent directories).
        #[arg(long)]
        path: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cmd = Cli::parse()
        .command
        .unwrap_or(Command::Recovery { lang: None });
    if let Command::ApplyPending = cmd {
        return match exchange::boot() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Command::Drive {
        operation,
        identity,
        path,
        confirmation,
    } = cmd
    {
        return match system::drive(&operation, &identity, &path, &confirmation) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Command::System { lang } = cmd {
        let de = lang
            .unwrap_or_else(|| std::env::var("LANG").unwrap_or_default())
            .starts_with("de");
        return match system::menu(de) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Sanctuary: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if let Command::Recovery { lang } = cmd {
        let de = lang
            .or_else(|| {
                ["LC_ALL", "LC_MESSAGES", "LANG"]
                    .into_iter()
                    .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            })
            .is_some_and(|s| s.starts_with("de"));
        return match console::wizard(de) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!(
                    "Sanctuary: {}",
                    if de {
                        console::explain(e.as_ref())
                    } else {
                        e.to_string()
                    }
                );
                ExitCode::FAILURE
            }
        };
    }
    match run(cmd) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sanctuary: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> sanctuary::Result<()> {
    match command {
        Command::ApplyPending
        | Command::Drive { .. }
        | Command::System { .. }
        | Command::Recovery { .. } => unreachable!(),
        Command::Contents {
            repository,
            snapshot,
        } => {
            for path in sanctuary::contents(&repository, snapshot)? {
                println!("{path:?}");
            }
        }
        Command::Plan {
            source,
            repository,
            json,
        } => {
            let plan = create_plan(&source, &repository)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&plan)
                        .map_err(|_| sanctuary::SanctuaryError::Serialization)?
                );
            } else {
                println!("Plan hash: {}", plan.plan_hash);
                println!("Entries: {}", plan.plan.entries.len());
                println!("Bytes: {}", plan.plan.total_bytes);
                println!("Source: {}", plan.plan.source);
                println!("Repository: {}", plan.plan.repository);
            }
        }
        Command::Backup {
            source,
            repository,
            confirm,
        } => {
            let snapshot = create_backup(&source, &repository, &confirm)?;
            println!("{snapshot}");
        }
        Command::Snapshots { repository, json } => {
            let snapshots = list_snapshots(&repository)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&snapshots)
                        .map_err(|_| sanctuary::SanctuaryError::Serialization)?
                );
            } else if snapshots.is_empty() {
                println!("No snapshots.");
            } else {
                for snapshot in snapshots {
                    println!(
                        "{}  {} entries  {} bytes",
                        snapshot.snapshot_id, snapshot.entries, snapshot.total_bytes
                    );
                }
            }
        }
        Command::Verify {
            repository,
            snapshot,
            json,
        } => {
            let summary = verify_snapshot(&repository, snapshot)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary)
                        .map_err(|_| sanctuary::SanctuaryError::Serialization)?
                );
            } else {
                println!(
                    "Verified {}: {} entries, {} bytes",
                    summary.snapshot_id, summary.entries, summary.total_bytes
                );
            }
        }
        Command::Restore {
            repository,
            snapshot,
            destination,
            path,
            dry_run,
            json,
        } => {
            let summary = restore_selection(
                &repository,
                snapshot,
                &destination,
                path.as_deref(),
                dry_run,
            )?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary)
                        .map_err(|_| sanctuary::SanctuaryError::Serialization)?
                );
            } else if dry_run {
                println!(
                    "Restore preflight passed for {} ({} entries, {} bytes).",
                    summary.snapshot_id, summary.entries, summary.total_bytes
                );
            } else {
                println!(
                    "Restored {} to {}.",
                    summary.snapshot_id,
                    destination.display()
                );
            }
        }
    }
    Ok(())
}
