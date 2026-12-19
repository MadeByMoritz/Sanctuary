<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/dunkel.png">
    <img src="assets/hell.png" width="420" alt="PinkStar Operating System">
  </picture>
</p>

# Sanctuary

Sanctuary sichert lokale Dateien und stellt sie in einem neuen Ordner wieder her. In [PinkStarOS](https://github.com/MadeByMoritz/PinkStarOS) bedienst du Sanctuary über Orbit Kit. Wenn der Desktop ausfällt, kannst du dieselben Sicherungen direkt an der Linux-Konsole durchsuchen, prüfen und wiederherstellen.

[Sanctuary 1.0.0 herunterladen](https://github.com/MadeByMoritz/Sanctuary/releases/tag/v1.0.0) · [Anleitung für den Notfall](docs/RECOVERY.md) · [Tests und Grenzen](docs/VALIDATION.md)

## Wenn der Desktop nicht startet

Wechsle mit **Strg+Alt+F3** auf eine verfügbare Textkonsole und melde dich an. Mit installiertem Konsolenpaket genügt folgender Aufruf.

```sh
sanctuary recovery --lang de
```

Wähle **2** für die Wiederherstellung. Gib den Sicherungsordner an, wähle den Snapshot und bestimme ein neues Ziel. Ein leerer relativer Pfad rettet den gesamten Snapshot. Für eine einzelne Datei genügt zum Beispiel `Briefe/Vertrag.pdf`. Sanctuary prüft die ausgewählten Daten vor dem Schreiben. Erst mit **JA** bestätigst du den Vorgang.

Falls du mit einem Linux-Livesystem arbeitest, kannst du die portable Ausgabe entpacken und dort `./sanctuary recovery --lang de` starten. Du brauchst weder Orbit noch Wayland, Netzwerk oder einen Paketmanager. Das Archiv setzt ein laufendes Linux auf x86-64 und bereits eingehängte Laufwerke voraus.

## Welche Ausgabe brauche ich?

| Download | Verwendung |
| --- | --- |
| [sanctuary](https://github.com/MadeByMoritz/Sanctuary/releases/download/v1.0.0/sanctuary_1.0.0_amd64.deb) | Eigenständige Konsole für Debian 13 amd64, mit deutschem und englischem Assistenten |
| [sanctuary-orbit](https://github.com/MadeByMoritz/Sanctuary/releases/download/v1.0.0/sanctuary-orbit_1.0.0_amd64.deb) | Grafische Oberfläche für Wayland, zusammen mit dem Konsolenpaket installieren |
| [Portables Rettungspaket](https://github.com/MadeByMoritz/Sanctuary/releases/download/v1.0.0/sanctuary-recovery-1.0.0-linux-amd64.tar.gz) | Statisch gelinkte Konsole und Offline-Anleitung für ein separates Rettungsmedium |

Lade die gewünschten Dateien und [SHA256SUMS](https://github.com/MadeByMoritz/Sanctuary/releases/download/v1.0.0/SHA256SUMS) in einen eigenen Ordner. Prüfe dort die vorhandenen Dateien. Für die grafische Ausgabe installierst du beide Pakete.

```sh
sha256sum --ignore-missing -c SHA256SUMS &&
sudo apt install "$PWD/sanctuary_1.0.0_amd64.deb" "$PWD/sanctuary-orbit_1.0.0_amd64.deb"
```

Für ein reines Konsolensystem genügt das erste Paket. Starte die grafische Anwendung im Menü über **Sanctuary** oder mit `sanctuary-orbit`. Die Ordnerauswahl nutzt das Desktop-Portal. Pfade lassen sich auch direkt eintippen.

![Sanctuary unter Orbit mit geladener Beispielsicherung](assets/recovery.png)

## Was wird gesichert?

Sanctuary speichert reguläre Dateien, Verzeichnisse und einfache Unix-Rechte. Identische Inhalte werden innerhalb eines Sicherungsordners gemeinsam genutzt. SHA-256-Prüfsummen helfen, beschädigte Objekte und Änderungen am Manifest zu erkennen. Einzelne intakte Dateien lassen sich auch retten, wenn andere Objekte beschädigt sind.

**Die Sicherungen sind unverschlüsselt.** Verwende ein eigenes vertrauenswürdiges Laufwerk, bei vertraulichen Daten ein verschlüsseltes Volume. Prüfsummen belegen keine Herkunft. Behalte eine unabhängige zweite Kopie und teste die Wiederherstellung. Symbolische Links und Spezialdateien stoppen die Sicherung. Sanctuary 1.0.0 erstellt keine Systemabbilder, repariert keine Bootloader und entsperrt keine Datenträger.

## Kommandozeile

`sanctuary` startet den Assistenten. Für Skripte bietet die CLI explizite Befehle. Ersetze die Beispielpfade, den Plan-Hash und die Snapshot-ID durch die tatsächlichen Werte.

```sh
sanctuary plan --source ./Dokumente --repository /media/USB/Sicherung
sanctuary backup --source ./Dokumente --repository /media/USB/Sicherung --confirm PLAN_HASH
sanctuary snapshots --repository /media/USB/Sicherung
sanctuary contents --repository /media/USB/Sicherung --snapshot ID
sanctuary verify --repository /media/USB/Sicherung --snapshot ID
sanctuary restore --repository /media/USB/Sicherung --snapshot ID --destination ./Gerettet --path Briefe --dry-run
```

Entferne `--dry-run` nach Prüfung der Vorschau für die tatsächliche Wiederherstellung. Ohne `--path` wird die vollständige Sicherung geprüft und wiederhergestellt. Die Befehle `plan`, `snapshots`, `verify` und `restore` unterstützen `--json`.

## Entwicklung

Das Hauptprojekt baut ohne Abhängigkeit von Orbit. Das separate [Frontend](orbit/) bindet dieselbe Rust-Bibliothek und Orbit Kit ein. Beide Projekte haben eine eigene Cargo.lock. Die [ursprüngliche Spezifikation](docs/specification.md) enthält weitere geplante Funktionen. Den ausgelieferten Umfang und die lokalen Prüfungen beschreibt der [Testbericht](docs/VALIDATION.md).
