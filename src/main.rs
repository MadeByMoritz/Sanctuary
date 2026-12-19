use clap::{Parser, Subcommand};
use sanctuary::{create_backup, create_plan, list_snapshots, restore_snapshot, verify_snapshot};
use std::{path::PathBuf, process::ExitCode};
use uuid::Uuid;

#[derive(Debug, Parser)]
#[command(
    name = "sanctuary",
    version,
    about = "Local-first file backup and recovery",
    long_about = "Create, inspect, verify, and restore local file snapshots. This initial release does not encrypt backup data."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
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
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sanctuary: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> sanctuary::Result<()> {
    match cli.command {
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
            dry_run,
            json,
        } => {
            let summary = restore_snapshot(&repository, snapshot, &destination, dry_run)?;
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
