// SPDX-License-Identifier: LicenseRef-MOL-1.0
use super::*;
use std::process::Command;

/// The name suggested for a recovery medium built here: major and minor
/// version, as the media of earlier versions were called.
pub(crate) const ISO_NAME: &str = concat!(
    "Sanctuary-",
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR"),
    ".iso"
);

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Page {
    #[default]
    Points,
    Backup,
    Restore,
    Usb,
}
#[derive(Clone, Default)]
pub(super) struct Panel {
    pub(super) page: Page,
    pub(super) selected: usize,
    pub(super) entries: Vec<(String, String)>,
    status: String,
    auto: Option<bool>,
    scheduled: bool,
}
fn execute(program: &str, args: &[&str], admin: bool) -> std::result::Result<String, String> {
    let mut command = if admin {
        let mut c = Command::new("/usr/bin/pkexec");
        c.args(["--disable-internal-agent", program]);
        c
    } else {
        Command::new(program)
    };
    let out = command.args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        if String::from_utf8_lossy(&out.stderr).contains("os error 16") {
            return Err(tr("Das Laufwerk ist in Benutzung. Hänge alle Partitionen aus oder starte vom Rettungsmedium.").into());
        }
        Err(format!(
            "{} · {}",
            tr("Vorgang fehlgeschlagen"),
            sanctuary::messages::detail(
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .last()
                    .unwrap_or(tr("Freigabe abgebrochen")),
                orbit_i18n::language() == Language::German
            )
        ))
    }
}
impl Panel {
    fn chosen(&self) -> Option<&(String, String)> {
        self.selected
            .checked_sub(1)
            .and_then(|i| self.entries.get(i))
    }
    fn load(&mut self, data: &str) {
        self.selected = 0;
        self.entries.clear();
        if self.page == Page::Points {
            let mut lines = data.lines();
            let mut state = lines.next().unwrap_or_default().split_whitespace();
            self.auto = match state.next() {
                Some("1") => Some(true),
                Some("0") => Some(false),
                _ => None,
            };
            let pending = state.next().unwrap_or("-");
            let last = state.next().unwrap_or("-");
            self.scheduled = pending != "-";
            self.status = if self.scheduled {
                format!("{} · {pending}", tr("Für den nächsten Start vorgemerkt"))
            } else if last != "-" {
                format!("{} · {last}", tr("Zuletzt zurückgesetzt"))
            } else {
                String::new()
            };
            for line in lines {
                if let Some((id, size)) = line.split_once(' ') {
                    let Ok(bytes) = size.parse::<u64>() else {
                        continue;
                    };
                    let Some(date) = id.get(..15).filter(|s| s.is_ascii()) else {
                        continue;
                    };
                    let kind = if id.ends_with("-apt") {
                        "APT"
                    } else if id.ends_with("-daily") {
                        tr("Täglich")
                    } else {
                        tr("Manuell")
                    };
                    self.entries.push((
                        id.into(),
                        format!(
                            "{}.{}.{}  {}:{}:{}   ·   {}   ·   {} MiB",
                            &date[6..8],
                            &date[4..6],
                            &date[..4],
                            &date[9..11],
                            &date[11..13],
                            &date[13..15],
                            kind,
                            bytes >> 20
                        ),
                    ));
                }
            }
        } else {
            for line in data.lines() {
                let parts: Vec<_> = line.splitn(4, '\t').collect();
                if let [key, dev, usb, info] = parts.as_slice() {
                    if self.page == Page::Usb && *usb != "true" {
                        continue;
                    }
                    self.entries
                        .push((key.to_string(), format!("{dev} · {info}")));
                }
            }
        }
    }
}
impl Form {
    fn request(&self) -> std::result::Result<(&str, String, String), String> {
        let (key, label) = self
            .panel
            .chosen()
            .ok_or_else(|| tr("Bitte zuerst auswählen.").to_owned())?;
        let (op, file) = match self.panel.page {
            Page::Points => ("restore", String::new()),
            Page::Usb => ("usb", self.fields[6].clone()),
            Page::Backup => ("backup", self.fields[5].clone()),
            Page::Restore => ("restore", self.fields[5].clone()),
        };
        if self.panel.page != Page::Points && !std::path::Path::new(&file).is_absolute() {
            return Err(tr("Vollständigen Dateipfad angeben.").into());
        }
        Ok((
            op,
            format!("{op}\n{key}\n{file}"),
            format!("{label}\n{file}"),
        ))
    }
    pub(super) fn task(&self, task: &str, token: &str) -> Work {
        let mut panel = self.panel.clone();
        let selected = panel.chosen().cloned().unwrap_or_default();
        let result = if task == "preview" {
            return match self.request() {
                Ok((_, id, text)) => Work::Preview(text, id),
                Err(e) => Work::Info(e),
            };
        } else if task == "apply" && !matches!(self.request(),Ok((_,ref id,_)) if id==token) {
            return Work::Info(tr("Bitte zuerst auswählen.").into());
        } else if panel.page == Page::Points {
            let args = if task == "apply" {
                vec!["restore", selected.0.as_str()]
            } else {
                vec![task]
            };
            execute("/usr/lib/sanctuary/points", &args, true)
        } else if task == "list" {
            execute("/usr/bin/sanctuary", &["drive", "list"], false)
        } else if task == "verify" {
            execute(
                "/usr/bin/sanctuary",
                &["drive", "verify", "none", &self.fields[5]],
                true,
            )
        } else if task == "apply" {
            let Ok((op, _, _)) = self.request() else {
                return Work::Info(tr("Bitte zuerst auswählen.").into());
            };
            let drive = selected.1.split_whitespace().next().unwrap_or("");
            let file = &self.fields[if op == "usb" { 6 } else { 5 }];
            let confirm = format!("{} {drive}", if op == "backup" { "SAVE" } else { "ERASE" });
            execute(
                "/usr/bin/sanctuary",
                &["drive", op, &selected.0, file, &confirm],
                true,
            )
        } else {
            return Work::Info(tr("Vorgang fehlgeschlagen").into());
        };
        match result {
            Err(e) => Work::Info(e),
            Ok(data) if panel.page == Page::Points || task == "list" => {
                panel.load(&data);
                let msg = if task != "list" {
                    tr("Änderung übernommen.")
                } else if panel.entries.is_empty() {
                    tr("Keine passenden Einträge gefunden.")
                } else {
                    ""
                };
                Work::Updated(panel, msg.into())
            }
            Ok(data) => Work::Info(format!("{} {data}", tr("Abgeschlossen und geprüft."))),
        }
    }
}
impl Ui {
    pub(super) fn system_view(&mut self, app: &mut App, body: WidgetId) {
        let page = self.form.panel.page;
        if self.token.is_some() {
            let warning = match page {
                Page::Points => tr(
                    "Beim nächsten Start werden Programme, Systemkonfiguration und Paketstand zurückgesetzt. Persönliche Dateien bleiben erhalten. Bitte vorher alle Arbeiten speichern.",
                ),
                Page::Backup => {
                    tr("Das gesamte Laufwerk wird unverschlüsselt in eine neue Datei kopiert.")
                }
                _ => tr(
                    "Achtung! Alle Partitionen und Daten auf dem gewählten Ziellaufwerk werden überschrieben. Prüfe Modell, Größe und Pfad. Den Vorgang nicht unterbrechen.",
                ),
            };
            app.add_child(
                body,
                Label::new(tr("Auswahl bestätigen")).style(LabelStyle::Heading),
            );
            app.add_child(body, Label::paragraph(warning));
            return;
        }
        let row = app.add_child(body, Flex::row().spacing(6.));
        for (p, name) in [
            (Page::Points, tr("Wiederherstellungspunkte")),
            (Page::Backup, tr("Abbild sichern")),
            (Page::Restore, tr("Zurückspielen")),
            (Page::Usb, tr("Recovery-USB")),
        ] {
            self.button(app, row, name, Cmd::Page(p));
        }
        app.add_child(body, Separator::horizontal());
        if page == Page::Points {
            app.add_child(body,Label::paragraph(tr("Lokale Punkte sichern Programme, /etc und den Debian-Paketstand. Deine persönlichen Dateien bleiben beim Zurücksetzen erhalten.")));
            app.add_child(body,Label::paragraph(tr("Automatisch einmal täglich und vor der ersten APT-Änderung des Tages. Die vier neuesten Punkte bleiben erhalten.")));
            let row = app.add_child(body, Flex::row().spacing(8.));
            self.button(app, row, tr("Punkte laden"), Cmd::Task("list"));
            if let Some(on) = self.form.panel.auto {
                if on {
                    self.button(app, row, tr("Automatik ausschalten"), Cmd::Task("disable"))
                } else if !self.form.panel.scheduled {
                    self.button(app, row, tr("Automatik einschalten"), Cmd::Task("enable"))
                }
            }
            if !self.form.panel.scheduled {
                self.button(app, row, tr("Jetzt erstellen"), Cmd::Task("manual"));
            }
            let state = match self.form.panel.auto {
                None => tr("Lade die Punkte mit Adminfreigabe, um die Automatik einzustellen."),
                Some(true) => tr("Automatik aktiv"),
                Some(false) => tr("Automatik aus"),
            };
            app.add_child(body, Label::new(state).style(LabelStyle::Dim));
            if !self.form.panel.status.is_empty() {
                app.add_child(body, Label::paragraph(&self.form.panel.status));
            }
            if self.form.panel.scheduled {
                self.button(app, body, tr("Vormerkung aufheben"), Cmd::Task("cancel"));
                return;
            }
        } else {
            match page {
                Page::Usb => {
                    self.field(app, body, 4, tr("Ordner für die ISO"), "/home/…");
                    self.button(app, body, tr("ISO erstellen"), Cmd::Build);
                    self.field(app, body, 6, tr("Startfähige Sanctuary-ISO"), ISO_NAME);
                    app.add_child(body,Label::paragraph(tr("BIOS und UEFI ohne Secure Boot. Alle Daten auf dem USB-Ziel gehen verloren.")));
                }
                Page::Backup => {
                    self.field(
                        app,
                        body,
                        5,
                        tr("Neue Abbilddatei auf einem anderen Laufwerk"),
                        "/media/…/System.san",
                    );
                    app.add_child(body,Label::paragraph(tr("Die Sicherung benötigt die gesamte Laufwerksgröße. Auch freier Speicher wird unverschlüsselt kopiert.")));
                }
                _ => {
                    self.field(app, body, 5, tr("Systemabbild"), "/media/…/System.san");
                    self.button(app, body, tr("Abbild prüfen"), Cmd::Task("verify"));
                    app.add_child(body,Label::paragraph(tr("Größe und Sektorgröße müssen exakt passen. Das Ziel wird vollständig überschrieben.")));
                }
            }
            app.add_child(body,Label::paragraph(tr("Nur ausgehängte Laufwerke. Für das laufende System zuerst vom Rettungsmedium starten.")));
            self.button(app, body, tr("Laufwerke laden"), Cmd::Task("list"));
        }
        if !self.form.panel.entries.is_empty() {
            let mut labels = vec![
                match page {
                    Page::Points => tr("Punkt auswählen"),
                    Page::Backup => tr("Quelle auswählen"),
                    _ => tr("Ziel auswählen"),
                }
                .to_string(),
            ];
            labels.extend(
                self.form
                    .panel
                    .entries
                    .iter()
                    .map(|(_, label)| label.clone()),
            );
            let id = app.add_child(
                body,
                ComboBox::new(&labels).selected(self.form.panel.selected),
            );
            self.ids.push((id, Cmd::Device));
        }
    }
    pub(super) fn system_footer(&mut self, app: &mut App, foot: WidgetId) {
        if self.token.is_some() {
            self.button(app, foot, tr("Abbrechen"), Cmd::Cancel);
            space(app, foot);
            let label = match self.form.panel.page {
                Page::Points => tr("Zurücksetzen vormerken"),
                Page::Backup => tr("Jetzt sichern"),
                Page::Usb => tr("USB-Stick überschreiben"),
                Page::Restore => tr("Laufwerk überschreiben"),
            };
            self.button(app, foot, label, Cmd::Task("apply"));
        } else if self.form.panel.chosen().is_some() {
            space(app, foot);
            self.button(app, foot, tr("Auswahl prüfen"), Cmd::Task("preview"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usb_requires_explicit_selection_and_invalidates_changed_input() {
        let mut f = Form::default();
        f.panel.page = Page::Usb;
        f.panel
            .load("a\t/dev/vda\tfalse\tother\nb\t/dev/sdb\ttrue\ttest");
        assert_eq!(f.panel.entries.len(), 1);
        assert!(f.request().is_err());
        f.panel.selected = 1;
        assert!(f.request().is_err());
        f.fields[6] = "/tmp/a.iso".into();
        let (_, id, label) = f.request().unwrap();
        assert!(label.contains("/dev/sdb"));
        f.fields[6] = "/tmp/b.iso".into();
        assert_ne!(id, f.request().unwrap().1);
        f.panel.load("");
        assert!(f.request().is_err());
    }
    #[test]
    fn point_list_and_pending_state() {
        let mut panel = Panel::default();
        panel.load("1 - -\n20261220-100000-manual 4194304");
        assert_eq!(panel.entries.len(), 1);
        assert_eq!(panel.auto, Some(true));
        assert!(!panel.scheduled);
        panel.load("0 20261220-100000-manual -");
        assert!(panel.scheduled);
        assert_eq!(panel.auto, Some(false));
    }
}
