// SPDX-License-Identifier: LicenseRef-MOL-1.0
use sanctuary::{
    catalog, contents, create_backup, create_plan, restore_selection, verify_snapshot,
};
use std::io::{self, Write};
use std::path::PathBuf;

pub(crate) fn ask(text: &str) -> io::Result<String> {
    print!("{text} > ");
    io::stdout().flush()?;
    let mut s = String::new();
    if io::stdin().read_line(&mut s)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(s.trim_end_matches(['\n', '\r']).to_string())
}

pub fn wizard(de: bool) -> Result<(), Box<dyn std::error::Error>> {
    let l = |g, e| if de { g } else { e };
    println!(
        concat!("Sanctuary ", env!("CARGO_PKG_VERSION"), " · {}"),
        l(
            "Dateisicherung und Wiederherstellung",
            "File backup and recovery"
        )
    );
    println!(
        "{}",
        l(
            "Sicherungen sind unverschlüsselt. Verwende ein vertrauenswürdiges Laufwerk.",
            "Backups are unencrypted. Use a trusted drive."
        )
    );
    let action = ask(l(
        "1 Sichern   2 Wiederherstellen   3 Prüfen   4 Inhalt anzeigen
5 Systemabbild und Recovery-USB   0 Ende",
        "1 Back up   2 Restore   3 Verify   4 Browse
5 Disk image and recovery USB   0 Quit",
    ))?;
    if action == "5" {
        return Ok(crate::system::menu(de)?);
    }
    if !matches!(action.as_str(), "1" | "2" | "3" | "4") {
        return Ok(());
    }
    let repo = PathBuf::from(ask(l("Sicherungsordner", "Backup repository"))?);
    if repo.as_os_str().is_empty() {
        return Ok(());
    }
    if action == "1" {
        let src = PathBuf::from(ask(l("Quellordner", "Source directory"))?);
        let p = create_plan(&src, &repo)?;
        println!(
            "{:?} → {:?}\n{} {} · {} Bytes",
            p.plan.source,
            p.plan.repository,
            p.plan.entries.len(),
            if p.plan.entries.len() == 1 {
                l("Eintrag", "entry")
            } else {
                l("Einträge", "entries")
            },
            p.plan.total_bytes
        );
        if ask(l("Zum Sichern JA eingeben", "Type YES to back up"))? == l("JA", "YES") {
            let id = create_backup(&src, &repo, &p.plan_hash)?;
            println!("{} {id}", l("Gesichert", "Saved"));
        }
        return Ok(());
    }
    let (list, bad) = catalog(&repo)?;
    if bad > 0 {
        eprintln!(
            "{} {bad}",
            l(
                "Nicht lesbare Sicherungen übersprungen",
                "Unreadable snapshots skipped"
            )
        );
    }
    for (i, s) in list.iter().rev().enumerate() {
        println!(
            "{}  {}  {}  {} Bytes",
            i + 1,
            sanctuary::timestamp(s.created_unix_seconds),
            s.snapshot_id,
            s.total_bytes
        );
    }
    if list.is_empty() {
        println!(
            "{}",
            l("Keine Sicherungen gefunden.", "No snapshots found.")
        );
        return Ok(());
    }
    let i = ask(l("Nummer der Sicherung", "Snapshot number"))?.parse::<usize>()?;
    let s = list
        .iter()
        .rev()
        .nth(
            i.checked_sub(1)
                .ok_or(sanctuary::SanctuaryError::InvalidSnapshotId)?,
        )
        .ok_or(sanctuary::SanctuaryError::InvalidSnapshotId)?;
    let id = s.snapshot_id;
    match action.as_str() {
        "3" => {
            verify_snapshot(&repo, id)?;
            println!("{}", l("Prüfung bestanden.", "Verification passed."));
        }
        "4" => {
            for p in contents(&repo, id)? {
                println!("{p:?}")
            }
        }
        _ => {
            let item = ask(l(
                "Relativer Pfad oder Enter für alles",
                "Relative path or Enter for all",
            ))?;
            let selection = (!item.is_empty()).then(|| std::path::Path::new(&item));
            let dest = PathBuf::from(ask(l("Neuer Zielordner", "New destination directory"))?);
            let summary = restore_selection(&repo, id, &dest, selection, true)?;
            println!(
                "{} → {:?}\n{} {} · {} Bytes",
                id,
                dest,
                summary.entries,
                if summary.entries == 1 {
                    l("Eintrag", "entry")
                } else {
                    l("Einträge", "entries")
                },
                summary.total_bytes
            );
            if ask(l("Zum Wiederherstellen JA eingeben", "Type YES to restore"))? == l("JA", "YES")
            {
                restore_selection(&repo, id, &dest, selection, false)?;
                println!(
                    "{}",
                    l("Wiederherstellung abgeschlossen.", "Restore complete.")
                );
            }
        }
    }
    Ok(())
}

pub fn explain(e: &(dyn std::error::Error + 'static)) -> String {
    use sanctuary::SanctuaryError::*;
    if let Some(reason) = e.downcast_ref::<sanctuary::SanctuaryError>() {
        return match reason {
            InvalidSource => "Der Quellordner fehlt oder ist ungültig.",
            InvalidRepository => "Sicherungsordner fehlt oder hat ein unbekanntes Format.",
            RepositoryLocked => "Sicherung gesperrt. Laufende Schreibvorgänge prüfen.",
            InvalidSelection => "Einen vorhandenen relativen Pfad aus der Sicherung eingeben.",
            InvalidSnapshotId => "Ungültige Nummer der Sicherung.",
            InvalidManifest | IntegrityFailure => {
                "Die Sicherung ist beschädigt oder unvollständig."
            }
            InvalidDestination | DestinationExists => {
                "Neuen Zielordner in einem vorhandenen Verzeichnis angeben."
            }
            Overlap | RepositoryInsideSource => "Quelle, Sicherung und Ziel müssen getrennt sein.",
            UnsupportedEntry => "Quelle enthält Verknüpfungen oder Spezialdateien.",
            PlanMismatch | SourceChanged | ConfirmationRequired => {
                "Quelle oder Plan geändert. Sicherung erneut planen."
            }
            Io { kind, .. } => return format!("Dateizugriff fehlgeschlagen ({kind})."),
            Serialization => "Datenformat konnte nicht verarbeitet werden.",
        }
        .into();
    }
    if e.is::<std::num::ParseIntError>() {
        return "Bitte eine gültige Nummer eingeben.".into();
    }
    format!("Vorgang abgebrochen ({e}).")
}
