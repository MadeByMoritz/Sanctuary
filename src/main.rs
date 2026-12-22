// SPDX-License-Identifier: LicenseRef-MOL-1.0
mod console;
mod exchange;
mod locale;
mod points;
mod system;
use clap::{Parser, Subcommand};
use sanctuary::{create_backup, create_plan, list_snapshots, restore_selection, verify_snapshot};
use std::{path::PathBuf, process::ExitCode};
use uuid::Uuid;

fn localized(de: &'static str, en: &'static str) -> &'static str {
    if locale::german() { de } else { en }
}

#[derive(Debug, Parser)]
#[command(
    name = "sanctuary",
    version,
    about = localized("Lokale Dateisicherung und Wiederherstellung","Local-first file backup and recovery"),
    long_about = localized("Lokale Sicherungen erstellen, einsehen, prüfen und wiederherstellen. Ohne Argumente startet der Offline-Assistent. Sicherungsdaten sind unverschlüsselt.","Create, inspect, verify, and restore local file snapshots. Run without arguments for the offline assistant. Backup data is not encrypted.")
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
    #[command(about = localized("Laufwerke offline sichern, prüfen und wiederherstellen oder einen Rettungsstick erstellen.","Offline whole-disk backup, verification, restore and recovery USB."))]
    System {
        #[arg(long,value_parser=["de","en"])]
        lang: Option<String>,
    },
    #[command(about = localized("Interaktive Wiederherstellung ohne Desktop oder Netzwerk.","Interactive recovery with no desktop or network required."))]
    Recovery {
        #[arg(long,value_parser=["de","en"])]
        lang: Option<String>,
    },
    #[command(about = localized("Dateien und Ordner einer Sicherung auflisten.","List file and directory names in a snapshot."))]
    Contents {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        snapshot: Uuid,
    },
    #[command(about = localized("Sicherung planen und Bestätigungshash anzeigen.","Preview a backup and print its confirmation hash."))]
    Plan {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(about = localized("Sicherung nach Bestätigung des Plan-Hashs erstellen.","Create a snapshot after confirming the current plan hash."))]
    Backup {
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        confirm: String,
    },
    #[command(about = localized("Sicherungen im Sicherungsordner auflisten.","List snapshots in a repository."))]
    Snapshots {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(about = localized("Alle Objekte einer Sicherung prüfen.","Verify every object referenced by a snapshot."))]
    Verify {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        snapshot: Uuid,
        #[arg(long)]
        json: bool,
    },
    #[command(about = localized("Geprüfte Sicherung in einen neuen Ordner wiederherstellen.","Restore a verified snapshot to a new directory."))]
    Restore {
        #[arg(long)]
        repository: PathBuf,
        #[arg(long)]
        snapshot: Uuid,
        #[arg(long)]
        destination: PathBuf,
        #[arg(help = localized("Nur diesen relativen Pfad samt übergeordneten Ordnern wiederherstellen.","Only recover this relative file or folder (including parent directories)."))]
        #[arg(long)]
        path: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

// Translate only clap-generated help, never arguments or filenames.
fn german_help(help: &str) -> String {
    let mut result = help.to_owned();
    for (en, de) in [
        ("Usage:", "Aufruf:"),
        ("Commands:", "Befehle:"),
        ("Options:", "Optionen:"),
        ("Arguments:", "Argumente:"),
        ("[COMMAND]", "[BEFEHL]"),
        ("[OPTIONS]", "[OPTIONEN]"),
        (
            "Print this message or the help of the given subcommand(s)",
            "Diese Hilfe oder die Hilfe zu einem Befehl anzeigen",
        ),
        (
            "Print help (see a summary with '-h')",
            "Hilfe anzeigen (Kurzfassung mit '-h')",
        ),
        (
            "Print help (see more with '--help')",
            "Hilfe anzeigen (Details mit '--help')",
        ),
        ("Print help", "Hilfe anzeigen"),
        ("Print version", "Version anzeigen"),
        ("possible values:", "mögliche Werte:"),
        ("default:", "Standard:"),
        ("<SOURCE>", "<QUELLE>"),
        ("<REPOSITORY>", "<SICHERUNGSORDNER>"),
        ("<DESTINATION>", "<ZIEL>"),
        ("<PATH>", "<PFAD>"),
        ("<CONFIRM>", "<BESTÄTIGUNG>"),
        ("<SNAPSHOT>", "<SICHERUNG>"),
        ("<LANG>", "<SPRACHE>"),
    ] {
        result = result.replace(en, de);
    }
    result
}

/// Installed a second time as `/usr/lib/sanctuary/points`: the APT hook, the
/// timer and the desktop frontend manage the restore points under that name.
fn points_call() -> Option<Vec<String>> {
    let mut args = std::env::args_os();
    let program = PathBuf::from(args.next()?);
    (program.file_name()? == "points")
        .then(|| args.map(|a| a.to_string_lossy().into_owned()).collect())
}

fn main() -> ExitCode {
    if let Some(args) = points_call() {
        return match points::main(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if locale::german() && e.kind() == clap::error::ErrorKind::DisplayHelp => {
            print!("{}", german_help(&e.to_string()));
            return ExitCode::SUCCESS;
        }
        Err(e) => e.exit(),
    };
    let cmd = cli.command.unwrap_or(Command::Recovery { lang: None });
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
        let de = lang.as_deref().map_or_else(locale::german, |v| v == "de");
        return match system::menu(de) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!(
                    "Sanctuary: {}",
                    sanctuary::messages::detail(&e.to_string(), de)
                );
                ExitCode::FAILURE
            }
        };
    }
    if let Command::Recovery { lang } = cmd {
        let de = lang.as_deref().map_or_else(locale::german, |v| v == "de");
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
            eprintln!(
                "Sanctuary: {}",
                if locale::german() {
                    console::explain(&error)
                } else {
                    error.to_string()
                }
            );
            ExitCode::FAILURE
        }
    }
}

macro_rules! line {
 ($de:literal,$en:literal $(,$arg:expr)* $(,)?)=>{
 if locale::german(){println!($de $(,$arg)*)}else{println!($en $(,$arg)*)}
 };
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
                line!("Plan-Prüfsumme: {}", "Plan hash: {}", plan.plan_hash);
                line!("Einträge: {}", "Entries: {}", plan.plan.entries.len());
                println!("Bytes: {}", plan.plan.total_bytes);
                line!("Quelle: {}", "Source: {}", plan.plan.source);
                line!(
                    "Sicherungsordner: {}",
                    "Repository: {}",
                    plan.plan.repository
                );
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
                line!("Keine Sicherungen.", "No snapshots.");
            } else {
                for snapshot in snapshots {
                    line!(
                        "{}  {} Einträge  {} Bytes",
                        "{}  {} entries  {} bytes",
                        snapshot.snapshot_id,
                        snapshot.entries,
                        snapshot.total_bytes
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
                line!(
                    "Geprüft {}: {} Einträge, {} Bytes",
                    "Verified {}: {} entries, {} bytes",
                    summary.snapshot_id,
                    summary.entries,
                    summary.total_bytes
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
                line!(
                    "Wiederherstellung geprüft für {} ({} Einträge, {} Bytes).",
                    "Restore preflight passed for {} ({} entries, {} bytes).",
                    summary.snapshot_id,
                    summary.entries,
                    summary.total_bytes
                );
            } else {
                line!(
                    "{} in {} wiederhergestellt.",
                    "Restored {} to {}.",
                    summary.snapshot_id,
                    destination.display()
                );
            }
        }
    }
    Ok(())
}
