// SPDX-License-Identifier: LicenseRef-MOL-1.0
mod system;
use orbit_i18n::{Language, tr};
use orbit_kit::{
    ActionKind, App, WidgetId,
    geom::{Insets, Size},
    layout::{CrossAlign, Flex, Spacer, Surface},
    wayland::{self, WindowDesc},
    widgets::{Button, ButtonKind, ComboBox, Label, LabelStyle, ScrollArea, Separator, TextField},
};
use sanctuary::{
    Result, SanctuaryError, SnapshotSummary, Uuid, catalog, contents, create_backup, create_plan,
    restore_selection, timestamp, verify_snapshot,
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};
use system::{Page, Panel};
#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    System,
    Build,
    Page(Page),
    Device,
    Task(&'static str),
    Mode(bool),
    Field(usize),
    Pick(usize),
    Load,
    Select,
    Verify,
    Browse,
    Preview,
    Confirm,
    Cancel,
}
#[derive(Default, Clone)]
struct Form {
    backup: bool,
    system: bool,
    fields: [String; 7],
    panel: Panel,
    id: Option<Uuid>,
}
enum Work {
    UpdatedIso(String, String),
    Updated(Panel, String),
    List(Vec<SnapshotSummary>, usize),
    Info(String),
    Preview(String, String),
    Saved(Uuid),
    Picked(usize, String),
}
fn count(n: usize) -> &'static str {
    if n == 1 {
        tr("Eintrag")
    } else {
        tr("Einträge")
    }
}
fn summary(s: &SnapshotSummary) -> String {
    format!(
        "{} {} · {} Bytes",
        s.entries,
        count(s.entries),
        s.total_bytes
    )
}
impl Form {
    fn run(&self, cmd: Cmd, token: &str) -> Result<Work> {
        if let Cmd::Pick(i) = cmd {
            let title = if i == 2 {
                tr("Übergeordneten Zielordner wählen")
            } else {
                tr("Ordner wählen")
            };
            let picker = match i {
                6 => orbit_picker::file(tr("Startfähige Sanctuary-ISO"), "ISO", &["*.iso"]),
                5 if self.panel.page == Page::Restore => {
                    orbit_picker::file(tr("Systemabbild"), "Sanctuary", &["*.san"])
                }
                _ => orbit_picker::folder(title),
            };
            return match picker {
                Ok(Some(dir)) => {
                    let path = if i == 5 && self.panel.page == Page::Backup {
                        dir.join("System.san")
                    } else if i == 2 {
                        dir.join("Sanctuary-Restore")
                    } else {
                        dir
                    };
                    match path.into_os_string().into_string() {
                        Ok(text) => Ok(Work::Picked(i, text)),
                        Err(_) => Ok(Work::Info(
                            tr("Pfad kann nicht als Text angezeigt werden.").into(),
                        )),
                    }
                }
                Ok(None) => Ok(Work::Info(String::new())),
                Err(_) => Ok(Work::Info(
                    tr("Ordnerdialog nicht verfügbar. Pfad direkt eingeben.").into(),
                )),
            };
        }
        if cmd == Cmd::Build {
            let dir = PathBuf::from(&self.fields[4]);
            if !dir.is_absolute() || !dir.is_dir() {
                return Ok(Work::Info(tr("Ordner wählen").into()));
            }
            let out = std::process::Command::new("/usr/bin/sanctuary-media")
                .arg(dir.join(system::ISO_NAME))
                .output();
            return Ok(Work::Info(match out {
                Ok(o) if o.status.success() => {
                    return Ok(Work::UpdatedIso(
                        dir.join(system::ISO_NAME).display().to_string(),
                        format!(
                            "{} {}",
                            tr("ISO erstellt"),
                            String::from_utf8_lossy(&o.stdout)
                        ),
                    ));
                }
                Ok(o) => format!(
                    "{} {}",
                    tr("Vorgang fehlgeschlagen"),
                    sanctuary::messages::detail(
                        String::from_utf8_lossy(&o.stderr).trim(),
                        orbit_i18n::language() == Language::German
                    )
                ),
                Err(e) => e.to_string(),
            }));
        }
        if let Cmd::Task(task) = cmd {
            return Ok(self.task(task, token));
        }
        let [repo, src, dest, part, ..] = self.fields.each_ref().map(PathBuf::from);
        if repo.as_os_str().is_empty() {
            return Err(SanctuaryError::InvalidRepository);
        }
        if cmd == Cmd::Load {
            let (list, bad) = catalog(&repo)?;
            return Ok(Work::List(list, bad));
        }
        if self.backup {
            if cmd == Cmd::Confirm {
                return Ok(Work::Saved(create_backup(&src, &repo, token)?));
            }
            let p = create_plan(&src, &repo)?;
            return Ok(Work::Preview(
                format!(
                    "{} {} · {} Bytes\n{} → {}",
                    p.plan.entries.len(),
                    count(p.plan.entries.len()),
                    p.plan.total_bytes,
                    p.plan.source,
                    p.plan.repository
                ),
                p.plan_hash,
            ));
        }
        let id = self.id.ok_or(SanctuaryError::InvalidSnapshotId)?;
        if cmd == Cmd::Verify {
            return Ok(Work::Info(format!(
                "{} · {}",
                tr("Prüfung bestanden"),
                summary(&verify_snapshot(&repo, id)?)
            )));
        }
        if cmd == Cmd::Browse {
            let paths = contents(&repo, id)?;
            let mut lines = paths
                .iter()
                .filter(|p| p.to_string_lossy().contains(&self.fields[3]));
            let mut text = String::new();
            for p in lines.by_ref().take(100) {
                text.push_str(&format!("{p:?}\n"));
            }
            if lines.next().is_some() {
                text.push_str(tr(
                    "Weitere Treffer vorhanden. Mit einem Teil des Pfads eingrenzen.",
                ));
            }
            if text.is_empty() {
                text = tr("Keine Treffer").into()
            }
            return Ok(Work::Info(text));
        }
        let selected = (!part.as_os_str().is_empty()).then_some(part.as_path());
        let preview = cmd == Cmd::Preview;
        let s = restore_selection(&repo, id, &dest, selected, preview)?;
        if preview {
            Ok(Work::Preview(
                format!(
                    "{} · {}\n{} → {}",
                    tr("Geprüft"),
                    summary(&s),
                    id,
                    dest.display()
                ),
                String::new(),
            ))
        } else {
            Ok(Work::Info(format!(
                "{} · {}",
                tr("Wiederhergestellt"),
                dest.display()
            )))
        }
    }
}
fn error(e: SanctuaryError) -> String {
    use SanctuaryError::*;
    match e {
        InvalidSource => tr("Einen vorhandenen Quellordner auswählen."),
        InvalidRepository => tr("Sicherungsordner fehlt oder ist ungültig."),
        InvalidDestination | DestinationExists => {
            tr("Neuen Zielordner in einem vorhandenen Verzeichnis angeben.")
        }
        InvalidSelection => tr("Den genauen relativen Pfad aus dem Inhalt eingeben."),
        InvalidSnapshotId => tr("Zuerst Sicherungen laden und eine auswählen."),
        UnsupportedEntry => tr(
            "Die Quelle enthält Verknüpfungen oder Spezialdateien. Einen anderen Ordner auswählen.",
        ),
        IntegrityFailure | InvalidManifest => {
            tr("Die Datenprüfung ist fehlgeschlagen. Andere Sicherung wählen.")
        }
        PlanMismatch | SourceChanged | ConfirmationRequired => {
            tr("Die Quelle hat sich geändert. Vorschau erneut erstellen.")
        }
        RepositoryInsideSource | Overlap => tr("Quelle, Sicherung und Ziel müssen getrennt sein."),
        RepositoryLocked => tr("Sicherungsordner gesperrt. Laufende Sicherungen prüfen."),
        _ => return format!("{} · {e}", tr("Vorgang fehlgeschlagen")),
    }
    .into()
}
#[derive(Default)]
struct Ui {
    form: Form,
    snapshots: Vec<SnapshotSummary>,
    ids: Vec<(WidgetId, Cmd)>,
    message: String,
    token: Option<String>,
    busy: bool,

    status: Option<WidgetId>,
}
fn space(app: &mut App, p: WidgetId) {
    let id = app.add_child(p, Spacer::flexible());
    app.update_props(id, |p| p.flex = 1.);
}
impl Ui {
    fn button(&mut self, app: &mut App, parent: WidgetId, label: &str, cmd: Cmd) {
        let b = Button::new(label);
        let b = match cmd {
            Cmd::Mode(on) => b.checked(!self.form.system && self.form.backup == on),
            Cmd::Page(p) if p == self.form.panel.page => b.kind(ButtonKind::Default),
            Cmd::System if self.form.system => b.kind(ButtonKind::Default),
            Cmd::Confirm | Cmd::Preview => b.kind(ButtonKind::Default),
            _ => b,
        };
        let id = app.add_child(parent, b);
        self.ids.push((id, cmd));
    }
    fn field(&mut self, app: &mut App, parent: WidgetId, i: usize, label: &str, hint: &str) {
        app.add_child(parent, Label::new(label).style(LabelStyle::Bold));
        let row = app.add_child(parent, Flex::row().spacing(8.));
        let id = app.add_child(row, TextField::new(&self.form.fields[i]).placeholder(hint));
        app.update_props(id, |p| p.flex = 1.);
        if i != 3 {
            self.button(
                app,
                row,
                if i == 2 {
                    tr("Ziel wählen…")
                } else {
                    tr("Durchsuchen…")
                },
                Cmd::Pick(i),
            );
        }
        self.ids.push((id, Cmd::Field(i)));
    }
    fn draw(&mut self, app: &mut App) {
        if let Some(old) = app.root() {
            app.remove(old)
        }
        self.ids.clear();
        let root = app.add(
            Flex::column()
                .padding(Insets::all(20.))
                .spacing(12.)
                .surface(Surface::Window),
        );
        app.set_root(root);
        let top = app.add_child(root, Flex::row().spacing(8.).cross(CrossAlign::Center));
        app.add_child(top, Label::new("Recovery").style(LabelStyle::Heading));
        space(app, top);
        self.button(app, top, tr("System und USB"), Cmd::System);
        self.button(app, top, tr("Wiederherstellen"), Cmd::Mode(false));
        self.button(app, top, tr("Sichern"), Cmd::Mode(true));
        app.add_child(root, Separator::horizontal());
        let scroll = app.add_child(root, ScrollArea::vertical());
        app.update_props(scroll, |p| p.flex = 1.);
        let body = app.add_child(scroll, Flex::column().spacing(9.).padding(Insets::all(6.)));
        if self.form.system {
            self.system_view(app, body);
        } else {
            self.field(app, body, 0, tr("Sicherungsordner"), "/media/USB/Sanctuary");
            if self.form.backup {
                self.field(app, body, 1, tr("Quellordner"), "/home/…");
                app.add_child(body,Label::paragraph(tr("Die Sicherung ist unverschlüsselt. Verwende ein vertrauenswürdiges Laufwerk. Verknüpfungen und Spezialdateien stoppen die Sicherung.")));
            } else {
                let row = app.add_child(body, Flex::row().spacing(10.));
                self.button(app, row, tr("Sicherungen laden"), Cmd::Load);
                if !self.snapshots.is_empty() {
                    let labels: Vec<_> = self
                        .snapshots
                        .iter()
                        .map(|s| {
                            format!(
                                "{} · {} · {:.8}",
                                timestamp(s.created_unix_seconds),
                                summary(s),
                                s.snapshot_id.to_string()
                            )
                        })
                        .collect();
                    let index = self
                        .snapshots
                        .iter()
                        .position(|s| Some(s.snapshot_id) == self.form.id)
                        .unwrap_or(0);
                    let select = app.add_child(row, ComboBox::new(&labels).selected(index));
                    app.update_props(select, |p| p.flex = 1.);
                    self.ids.push((select, Cmd::Select));
                }
                self.field(
                    app,
                    body,
                    3,
                    tr("Datei oder Unterordner"),
                    tr("Leer lassen für die gesamte Sicherung"),
                );
                let line = app.add_child(body, Flex::row().spacing(10.));
                self.button(app, line, tr("Inhalt anzeigen"), Cmd::Browse);
                self.button(app, line, tr("Sicherung prüfen"), Cmd::Verify);
                self.field(
                    app,
                    body,
                    2,
                    tr("Neuer Zielordner"),
                    tr("Vorhandene Ordner bleiben unverändert"),
                );
            }
        }
        app.add_child(body, Separator::horizontal());
        self.status = Some(app.add_child(body, Label::paragraph(&self.message.replace('&', "&&"))));
        let foot = app.add_child(root, Flex::row().spacing(10.).cross(CrossAlign::Center));

        if self.busy {
            app.add_child(
                foot,
                Label::new(tr("Vorgang läuft. Fenster geöffnet lassen.")),
            );
        } else if self.form.system {
            self.system_footer(app, foot);
        } else if self.token.is_some() {
            self.button(app, foot, tr("Abbrechen"), Cmd::Cancel);
            space(app, foot);
            self.button(
                app,
                foot,
                if self.form.backup {
                    tr("Jetzt sichern")
                } else {
                    tr("Jetzt wiederherstellen")
                },
                Cmd::Confirm,
            );
        } else {
            app.add_child(
                foot,
                Label::new(tr("Ohne Desktop im Terminal: sanctuary recovery"))
                    .style(LabelStyle::Dim),
            );
            space(app, foot);
            self.button(app, foot, tr("Vorschau"), Cmd::Preview);
        }
        app.update_props(root, |p| p.disabled = self.busy);
    }
    fn received(&mut self, res: Result<Work>) {
        self.busy = false;
        self.token = None;
        self.message = match res {
            Err(e) => error(e),
            Ok(Work::UpdatedIso(path, msg)) => {
                self.form.fields[6] = path;
                msg
            }
            Ok(Work::Updated(panel, msg)) => {
                self.form.panel = panel;
                msg
            }
            Ok(Work::Info(s)) => s,
            Ok(Work::Preview(s, h)) => {
                self.token = Some(h);
                s
            }
            Ok(Work::Picked(i, path)) => {
                if i == 0 {
                    self.snapshots.clear();
                    self.form.id = None;
                }
                self.form.fields[i] = path;
                String::new()
            }
            Ok(Work::Saved(id)) => {
                self.snapshots.clear();
                self.form.id = None;
                format!("{} · {id}", tr("Sicherung erstellt"))
            }
            Ok(Work::List(mut list, bad)) => {
                list.reverse();
                self.form.id = list.first().map(|s| s.snapshot_id);
                self.snapshots = list;
                if bad > 0 {
                    format!("{} {bad}", tr("Nicht lesbare Sicherungen übersprungen"))
                } else if self.snapshots.is_empty() {
                    tr("Keine Sicherungen gefunden.").into()
                } else {
                    tr("Sicherung auswählen und Ziel angeben.").into()
                }
            }
        }
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let store = orbit_settings::Store::from_env();
    orbit_i18n::add_catalog(include_str!("../i18n/en.toml"));
    orbit_settings::language::apply(&store);
    let mut ui = Ui::default();
    let follow_language = !arguments().any(|a| a == "--lang");
    let mut args = arguments().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str(){
 "--lang"=>orbit_i18n::set_language(match args.next().as_deref(){Some("de")=>Language::German,Some("en")=>Language::English,_=>return Err("--lang de|en".into())}),
 "--repository"=>ui.form.fields[0]=args.next().ok_or("--repository PATH")?,
 "--source"=>{ui.form.fields[1]=args.next().ok_or("--source PATH")?;ui.form.backup=true;},
 "--destination"=>ui.form.fields[2]=args.next().ok_or("--destination PATH")?,
 _=>return Err("sanctuary-orbit [--lang de|en] [--repository PATH] [--source PATH] [--destination PATH]".into())}
    }
    wayland::run(move |rt| {
        orbit_look::follow(rt, |t| t)?;
        let mut desc = WindowDesc::toplevel(
            "Sanctuary",
            "org.pinkstaros.Sanctuary",
            Size::new(760., 590.),
        );
        desc.min_size = Some(Size::new(540., 350.));
        let w = rt.open_window(desc, |app| ui.draw(app))?;
        let ui = Rc::new(RefCell::new(ui));
        let state = ui.clone();
        let tx = rt.channel(move |rt, result: Result<Work>| {
            let mut state = state.borrow_mut();
            state.received(result);
            if let Some(app) = rt.ui(w) {
                state.draw(app);
            }
        })?;
        if follow_language {
            let state = ui.clone();
            if let Ok(watch) = store.watch() {
                rt.add_fd(watch, move |rt, watch| {
                    if watch.dispatch().iter().any(|c| c.file == "desktop.toml")
                        && orbit_settings::language::apply(&store)
                    {
                        let mut ui = state.borrow_mut();
                        ui.message.clear();
                        ui.token = None;
                        let page = ui.form.panel.page;
                        ui.form.panel = Panel::default();
                        ui.form.panel.page = page;
                        if let Some(app) = rt.ui(w) {
                            ui.draw(app);
                        }
                    }
                })?;
            }
        }
        let close = ui.clone();
        rt.on_close(w, move |rt| {
            if !close.borrow().busy {
                rt.quit()
            }
        });
        rt.on_action(w, move |rt, a| {
            let mut ui = ui.borrow_mut();
            if ui.busy {
                return;
            }
            let Some(&(_, cmd)) = ui.ids.iter().find(|(id, _)| *id == a.source) else {
                return;
            };
            let Some(app) = rt.ui(w) else { return };
            match (cmd, a.kind) {
                (Cmd::Field(i), ActionKind::TextChanged(text)) => {
                    ui.form.fields[i] = text;
                    if i == 0 {
                        ui.snapshots.clear();
                        ui.form.id = None;
                        if let Some((id, _)) = ui.ids.iter().find(|(_, cmd)| *cmd == Cmd::Select) {
                            app.update_props(*id, |p| p.hidden = true);
                        }
                    }
                    ui.message.clear();
                    if let Some(id) = ui.status {
                        app.with_widget::<Label, _>(id, |l, cx| l.set_text(cx, ""));
                    }
                    if ui.token.take().is_some() {
                        ui.draw(app);
                        if let Some((id, _)) = ui.ids.iter().find(|(_, c)| *c == cmd) {
                            app.set_focus(Some(*id));
                        }
                    }
                    return;
                }
                (Cmd::Select, ActionKind::Selected(Some(i))) => {
                    ui.form.id = ui.snapshots.get(i).map(|s| s.snapshot_id);
                    ui.token = None;
                    ui.message.clear();
                }
                (Cmd::Mode(b), ActionKind::Clicked) => {
                    ui.form.system = false;
                    ui.form.backup = b;
                    ui.token = None;
                    ui.message.clear();
                }
                (Cmd::Page(page), ActionKind::Clicked) => {
                    ui.form.panel = Panel::default();
                    ui.form.panel.page = page;
                    ui.form.fields[5].clear();
                    ui.token = None;
                    ui.message.clear();
                }
                (Cmd::Device, ActionKind::Selected(Some(i))) => {
                    ui.form.panel.selected = i;
                    ui.token = None;
                    ui.message.clear();
                }
                (Cmd::System, ActionKind::Clicked) => {
                    ui.form.system = true;
                    ui.message.clear();
                    ui.token = None;
                }
                (Cmd::Cancel, ActionKind::Clicked) => {
                    ui.token = None;
                    ui.message.clear();
                }
                (
                    Cmd::Pick(_)
                    | Cmd::Build
                    | Cmd::Task(_)
                    | Cmd::Load
                    | Cmd::Verify
                    | Cmd::Browse
                    | Cmd::Preview
                    | Cmd::Confirm,
                    ActionKind::Clicked,
                ) => {
                    if matches!(cmd, Cmd::Confirm | Cmd::Task("apply")) && ui.token.is_none() {
                        return;
                    }
                    let token = ui.token.take().unwrap_or_default();
                    let form = ui.form.clone();
                    let result = tx.clone();
                    ui.busy = true;
                    ui.message.clear();
                    if std::thread::Builder::new()
                        .spawn(move || {
                            result.send(form.run(cmd, &token));
                        })
                        .is_err()
                    {
                        ui.busy = false;
                        ui.message = tr("Vorgang fehlgeschlagen").into();
                    }
                }
                _ => return,
            }
            ui.draw(app);
        });
        Ok(())
    })?;
    Ok(())
}
#[test]
fn translations() {
    orbit_i18n::check::assert_complete(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        include_str!("../i18n/en.toml"),
    );
}

/// The command line like `std::env::args`. That one ends the program with a
/// panic when an argument is not UTF-8; here such an argument arrives in a
/// readable form and is answered like any other unknown argument.
fn arguments() -> impl ExactSizeIterator<Item = String> {
    std::env::args_os().map(|argument| argument.to_string_lossy().into_owned())
}
