# Sanctuary 1.0.0 · Stand der Prüfung

Grundlage ist [Copilots PR 2](https://github.com/MadeByMoritz/Sanctuary/pull/2). Die Version erweitert das Snapshot-Format 1 um eine zusätzliche Datei `manifest.sha256`. Ältere Sicherungen ohne diese Datei bleiben lesbar. Fehlende Prüfsummen sind deshalb kein Beweis für einen unversehrten Snapshot. Nur vertrauenswürdige Sicherungsordner öffnen.

## Lokale Tests

- 13 Tests für Bibliothek und Konsole. Sie prüfen unter anderem Planänderungen, Symlinks, Pfade außerhalb des Ziels, bestehende Ziele, nicht als UTF-8 darstellbare Dateinamen, beschädigte Objekte, Teilauswahl, beschädigte Manifeste, Abbruch und einen Durchlauf ohne Desktop-Umgebungsvariablen.
- Ein Test prüft die englischen Übersetzungen der Orbit-Oberfläche. Rustfmt und Clippy mit Warnungen als Fehler liefen für beide Projekte.
- Im isolierten Orbit-Compositor wurde eine Beispieldatei in der deutschen Oberfläche gesichert und in der englischen Oberfläche wiederhergestellt. Der Bytevergleich war erfolgreich.
- Mit leerer Prozessumgebung wurde die Beispieldatei über die statische Ausgabe aus dem grafisch erstellten Snapshot gerettet, erneut gesichert und mit dem aus dem Debian-Paket entpackten Konsolenprogramm wiederhergestellt. Der Bytevergleich war erfolgreich.
- APT-Simulation für Debian 13 amd64 mit dem Konsolenpaket allein sowie mit beiden Paketen. Das Konsolenpaket benötigt keine Orbit-Pakete.

## Grenzen

Die Tests verwenden temporäre Ordner. Ein Start von einem echten Live-USB-Stick, physische Laufwerksfehler und plötzlicher Stromverlust wurden nicht getestet. Der Portal-Dialog hängt von der jeweiligen Sitzung ab. Die Prüfung der Oberfläche nutzte vorgegebene Ordnerpfade. Für sehr große Sicherungen gelten Grenzen von 64 MiB pro Manifest, einer Million Einträgen und 256 Pfadkomponenten. Die grafische Inhaltsansicht zeigt bis zu 100 Treffer pro Filter an.

Version 1.0.0 ist für manuelle lokale Dateisicherung und Dateirettung ausgelegt. Automatische Zeitpläne, Bereinigung alter Snapshots, integrierte Verschlüsselung, Systemabbilder, Partitions- und Bootreparatur gehören nicht zum Funktionsumfang. Siehe auch [Wiederherstellung](RECOVERY.md).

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
