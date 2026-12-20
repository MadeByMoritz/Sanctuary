# Sanctuary 1.2.1 · Stand der Prüfung

Für 1.2.1 wurden die Rust-Tests beider Projekte und die vier Python-Tests der Wiederherstellungspunkte ausgeführt. Die aktualisierte ISO startete unter QEMU mit BIOS und UEFI jeweils bis zur seriellen Recovery-Konsole. Die ausführlichen Laufwerks- und Wiederherstellungstests unten beschreiben den bisherigen Stand von 1.2.0.

## Sanctuary 1.2.0

Grundlage ist [Copilots PR 2](https://github.com/MadeByMoritz/Sanctuary/pull/2). Die Version erweitert das Snapshot-Format 1 um eine zusätzliche Datei `manifest.sha256`. Ältere Sicherungen ohne diese Datei bleiben lesbar. Fehlende Prüfsummen sind deshalb kein Beweis für einen unversehrten Snapshot. Nur vertrauenswürdige Sicherungsordner öffnen.

## Lokale Tests

- Mit `python3 -B points/test_points.py` werden Archivierung, Wiederherstellung in einen Zwischenordner, Aufbewahrung, Schutz vor Kontenänderungen und beschädigte Archive geprüft. Ein zusätzlicher Test simuliert die Unterbrechung beim Verzeichnistausch.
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
