# Sanctuary 1.4.3 · Stand der Prüfung

1.4.3 baut die Oberfläche mit den Bausteinen von Orbit 1.3.0: Text in Schriften, die die Moritz Fonts nicht abdecken, kommt aus Moritz Groove. Das Kommandozeilenprogramm ist das von 1.4.2.

1.4.2 behebt zwei Fehler der Wiederherstellungspunkte: Ein Punkt, dessen Archiv fehlt, legte Liste und Anlegen aller Punkte lahm; er wird jetzt mit Größe 0 geführt und als beschädigt abgelehnt. Ein abgebrochener Lauf (Stromausfall, `kill`) ließ sein unfertiges Archiv für immer im Speicher liegen; das nächste Anlegen räumt es weg. Beides ist mit neuen Tests belegt (`cargo test`, 24 Tests). Die übrigen Prüfungen unten liefen mit 1.4.0; das ISO 1.4.3 wurde neu gebaut und unter QEMU mit BIOS gestartet.

Neu seit 1.4.0: Die Wiederherstellungspunkte sind Teil des Rust-Programms (vorher ein Python-Skript), das Paket braucht kein `python3` mehr.

- `cargo test` prüft in `src/points.rs` dieselben Fälle wie zuvor die Python-Tests: Archivierung, Wiederherstellung in einen Zwischenordner, Aufbewahrung, Schutz vor Kontenänderungen, beschädigte Archive, verschachtelte Einhängepunkte und die Form der Punktnamen. Dazu Rustfmt, Clippy und `sh tests/grub_entry.sh`.
- In einem echten Debian 13 (offizielles Cloud-Image, Kernel 6.12) unter QEMU wurde `sanctuary_1.4.0_amd64.deb` installiert und der ganze Weg durchlaufen: Einschalten mit erstem Punkt, Punkt durch den APT-Hook (einer pro Tag), täglicher Punkt über `sanctuary-points.service`, Ablehnen falscher Punktnamen, Vormerken einer Wiederherstellung, Sperre für APT bei vorgemerkter Wiederherstellung, Abbrechen und erneutes Vormerken. Nach dem Neustart waren die danach angelegten Dateien in `/etc` und `/usr` und die danach installierten Pakete verschwunden, das System meldete `running`, `points list` nannte den wiederhergestellten Punkt.
- Das ISO 1.4.0 wurde in einem frischen Debian 13 mit `sanctuary-media` gebaut. Unter QEMU zeigte es mit BIOS und mit UEFI das Startmenü; über den deutschen Standardeintrag (BIOS) startete es bis zum Assistenten, der jetzt die tatsächliche Version in der Kopfzeile nennt.
- lintian meldet für beide Pakete keine Fehler.

Nicht getestet in 1.4.0: echte Hardware, Secure Boot, ein Punkt aus 1.3 auf 1.4 zurückgespielt (das Format ist unverändert), Sichern und Zurückspielen ganzer Laufwerke (unverändert gegenüber 1.3).

## Sanctuary 1.3.0

Neu in 1.3.0 ist der Eintrag **Sanctuary Recovery** im GRUB-Startmenü.

- `sh tests/grub_entry.sh` prüft den Menüeintrag mit nachgebildeten GRUB-Hilfsfunktionen: kein Eintrag ohne `/boot/sanctuary`, GRUB-Klassen `sanctuary` und `recovery`, deutsche und englische Variante, Abschalten über `GRUB_DISABLE_SANCTUARY` (auch aus `/etc/default/grub`, die letzte Angabe gilt), Klammern und Anführungszeichen.
- In einem echten Debian 13 (offizielles Cloud-Image, Kernel 6.12, UEFI) unter QEMU wurde das Paket installiert. Danach lagen Kernel und Recovery-Umgebung in `/boot/sanctuary`, und `update-grub` erzeugte den Eintrag. Mit `grub-reboot sanctuary-recovery` startete der Rechner in den Sanctuary-Assistenten. Der Test ist `tests/vm_test.py` im [Sputnik-Bootmanager](https://github.com/MadeByMoritz/Sputnik-Bootmanager), dort zeigt GRUB den Eintrag mit eigenem Icon.
- Die Recovery-Umgebung lädt jetzt auch den Grafiktreiber `bochs` (QEMU, VirtualBox). Ohne ihn blieb in diesen VMs das letzte GRUB-Bild stehen: GRUBs eigener Bochs-Treiber zeigt zuletzt die zweite Bildseite an, die Konsole des Kernels schreibt aber in die erste. Auf echter Hardware nutzt GRUB die Firmware-Grafik, dort tritt das nicht auf.
- Das ISO 1.3.0 wurde im selben Debian 13 gebaut (`sanctuary-media`). Unter QEMU startete es mit BIOS und mit UEFI über den Eintrag „Serial“ bis zur Recovery-Konsole, mit UEFI über den deutschen Standardeintrag bis zum Assistenten am Bildschirm.
- Rust-Tests, Clippy, Rustfmt und die Python-Tests der Wiederherstellungspunkte liefen wie in 1.2.1.

Nicht getestet: Secure Boot mit dem Eintrag im Startmenü, echte Hardware, ein Zurückspielen des Systemlaufwerks über den Startmenü-Eintrag.

## Sanctuary 1.2.1

Für 1.2.1 wurden die Rust-Tests beider Projekte und die vier Python-Tests der Wiederherstellungspunkte ausgeführt. Die aktualisierte ISO startete unter QEMU mit BIOS und UEFI jeweils bis zur seriellen Recovery-Konsole. Die ausführlichen Laufwerks- und Wiederherstellungstests unten beschreiben den bisherigen Stand von 1.2.0.

## Sanctuary 1.2.0

Grundlage ist [Copilots PR 2](https://github.com/MadeByMoritz/Sanctuary/pull/2). Die Version erweitert das Snapshot-Format 1 um eine zusätzliche Datei `manifest.sha256`. Ältere Sicherungen ohne diese Datei bleiben lesbar. Fehlende Prüfsummen sind deshalb kein Beweis für einen unversehrten Snapshot. Nur vertrauenswürdige Sicherungsordner öffnen.

## Lokale Tests

- Die Tests in `src/points.rs` (`cargo test`) prüfen Archivierung, Wiederherstellung in einen Zwischenordner, Aufbewahrung, Schutz vor Kontenänderungen und beschädigte Archive. Ein zusätzlicher Test simuliert die Unterbrechung beim Verzeichnistausch.
- In einer isolierten QEMU-Umgebung mit synthetischem ext4-Dateisystem wurden der Austausch der drei Verzeichnisse, die Sperre eines eingebundenen Laufwerks und die vom Desktop aufgerufenen Laufwerksbefehle geprüft. Die Live-ISO startete über UEFI und BIOS. Der Assistent erstellte ein Systemabbild auf einem virtuellen Datenträger. Ein kompletter Rollback einer produktiven Debian-Installation und der grafische Polkit-Dialog auf echter Hardware wurden nicht getestet.

- QEMU mit SeaBIOS und OVMF, jeweils vom emulierten USB-Laufwerk über die serielle Konsole gestartet. Eine ext4-Partition wurde eingebunden und ein 8-MiB-Laufwerk gesichert, geprüft und auf ein zweites Laufwerk zurückgespielt. Beide Vergleiche mit cmp waren identisch. Im UEFI-Lauf wurde das ISO auf ein zweites virtuelles USB-Laufwerk geschrieben und byteweise verglichen. Im BIOS-Lauf blockierte der Schreibschutz das eigene Startmedium.

- 16 Tests für Bibliothek und Konsole. Sie prüfen unter anderem Planänderungen, Symlinks, Pfade außerhalb des Ziels, bestehende Ziele, nicht als UTF-8 darstellbare Dateinamen, beschädigte Objekte, Teilauswahl, beschädigte Manifeste, Abbruch und einen Durchlauf ohne Desktop-Umgebungsvariablen.
- Drei Tests prüfen Laufwerksauswahl, Punktestatus und englische Übersetzungen der Orbit-Oberfläche. Rustfmt und Clippy mit Warnungen als Fehler liefen für beide Projekte.
- Im isolierten Orbit-Compositor wurde eine Beispieldatei in der deutschen Oberfläche gesichert und in der englischen Oberfläche wiederhergestellt. Der Bytevergleich war erfolgreich.

## Grenzen

Die Tests verwenden temporäre Ordner. Ein Start von einem echten Live-USB-Stick, physische Laufwerksfehler und plötzlicher Stromverlust wurden nicht getestet. Der Portal-Dialog hängt von der jeweiligen Sitzung ab. Die Prüfung der Oberfläche nutzte vorgegebene Ordnerpfade. Für sehr große Sicherungen gelten Grenzen von 64 MiB pro Manifest, einer Million Einträgen und 256 Pfadkomponenten. Die grafische Inhaltsansicht zeigt bis zu 100 Treffer pro Filter an.

Systemabbilder sind manuell und laufwerksbezogen. Automatische Vollabbilder, integrierte Verschlüsselung, automatische Bootreparatur und Secure Boot fehlen.

## Reproduzieren

Linux amd64, Rust gemäß rust-toolchain.toml, Git, build-essential, binutils und dpkg-dev verwenden. Für die Oberfläche zusätzlich pkg-config und libxkbcommon-dev installieren. Für einen reinen Konsolen-Build reicht die erste Gruppe.

```sh
cargo fetch --locked
cargo fmt --check
cargo test --release --locked --offline
cargo clippy --release --locked --offline --all-targets -- -D warnings
./packaging/build.sh core
```

Für die grafische Anwendung und das Rettungspaket zusätzlich ausführen.

```sh
cargo fetch --manifest-path orbit/Cargo.toml --locked
cargo fmt --manifest-path orbit/Cargo.toml --check
cargo test --manifest-path orbit/Cargo.toml --release --locked --offline
cargo clippy --manifest-path orbit/Cargo.toml --release --locked --offline --all-targets -- -D warnings
./packaging/build.sh
(cd dist && sha256sum -c SHA256SUMS)
```

Die statische Ausgabe erfordert die statischen glibc-Bibliotheken der Zielarchitektur. Der Build verwirft eine Ausgabe mit dynamischen Bibliotheksabhängigkeiten. Die GitHub-Prüfung lässt sich bei Bedarf manuell auslösen.
