# Sanctuary · Recovery ohne Desktop

## Systemabbild und Rettungsstick

1. Verwende ein eigenes Sanctuary-1.1-ISO oder erstelle es in **Recovery → System und USB** oder mit `sanctuary-media "$HOME/Sanctuary-1.1.iso"`. Auf Debian amd64 braucht der Bau einen lesbaren Kernel mit passenden Modulen, GRUB für PC und EFI, BusyBox, kmod, binutils, cpio, gzip, xz-utils, mtools, xorriso und ggf. zstd. Das fertige ISO braucht diese Werkzeuge nicht.
2. Hänge alle Partitionen eines entbehrlichen USB-Sticks aus. Starte `sudo sanctuary system --lang de` oder öffne das Systemmenü in Komet mit dem Root-Passwort. Wähle **4**, gib den ISO-Pfad an und prüfe Größe und Modell. Verwende nur ein vertrauenswürdiges ISO. Das Schreiben löscht die vorhandene Partitionierung. Ein USB-Laufwerk mit 512 Byte logischer Sektorgröße ist erforderlich. Dies ist keine sichere Datenlöschung.
3. Fahre den Rechner vollständig herunter. Starte den Stick über das Bootmenü (x86-64, BIOS oder UEFI ohne Secure Boot, US-Tastenbelegung). Der Stick läuft lokal mit Root-Rechten. Halte ihn unter Verschluss.
4. Wähle **2** und binde eine Partition auf einem separaten Sicherungslaufwerk ein. Empfohlen wird ext4. Zum Erstellen **2** für Schreibzugriff wählen, zum Zurückspielen **1** für Lesezugriff. Das Systemlaufwerk selbst muss ausgehängt bleiben.
5. Wähle **4 → 1**, das ganze Quelllaufwerk und einen neuen Dateinamen wie `laptop.san`. Eine Sicherung benötigt die gesamte Laufwerksgröße plus 56 Byte und Platz für das Dateisystem. Auch freier Speicher, gelöschte Daten und Schlüssel können enthalten sein. Sanctuary fügt keine Verschlüsselung hinzu. Verifiziere die Sicherung über **4 → 3**.
6. Im Notfall **4 → 2** wählen. Nur ein gleich großes Laufwerk mit identischer logischer Sektorgröße ist zulässig. **Die Bestätigung mit ERASE und dem Gerätenamen überschreibt alle Partitionen und alle neueren Dateien auf dem Ziel.** Stromversorgung sichern, nicht unterbrechen und auf die Rückleseprüfung warten. Mit **9** ausschalten und den Stick entfernen.

Pro Abbild wird ein ganzes Laufwerk einschließlich Partitionstabelle und EFI-Partition kopiert. Firmware, UEFI-NVRAM, TPM und weitere Laufwerke sind separat zu behandeln. Es gibt keine automatische Bootreparatur oder Windows-artige Systemwiederherstellungspunkte. Die Dateirettung verwendet eigene Snapshots. Die Prüfsumme schützt vor unbemerkter Beschädigung, liefert aber keinen Herkunftsnachweis.

## Offline recovery

Use a trusted Sanctuary ISO and option 4 of `sudo sanctuary system --lang en` to overwrite an unmounted USB stick. Boot it with BIOS or unsigned x86-64 UEFI. Mount a separate ext4 backup partition with 2. Use 4 then 1 to save a raw, unencrypted disk including unused space. Use 4 then 3 to verify or 4 then 2 to overwrite an entire matching disk. Never interrupt a restore. Shut down with 9.

## Vor dem Notfall

1. Sichere einen Ordner mit regulären Dateien auf einem **anderen, vertrauenswürdigen Laufwerk**. Wähle einen neuen oder leeren Sicherungsordner. Die Daten liegen dort im Klartext. Bei vertraulichen Daten ein bereits verschlüsseltes und entsperrtes Laufwerk verwenden.
2. Prüfe den Snapshot. Stelle probeweise eine Datei in einen neuen Ordner wieder her und vergleiche den Inhalt mit dem Original. Bewahre eine weitere unabhängige Kopie auf.
3. Lege das entpackte Rettungspaket auf einem separaten Medium ab. Es enthält diese Anleitung und die statisch gelinkte Datei `sanctuary` für Linux x86-64. Das Archiv ist kein bootfähiges ISO.

## Orbit startet nicht

Wenn Linux bis zur Textkonsole startet, wechsle beispielsweise mit Strg+Alt+F3 auf eine freie Konsole, melde dich an und starte den Assistenten.

```sh
sanctuary recovery --lang de
```

Falls auch das installierte Linux ausfällt, starte ein unabhängiges Linux-Livesystem auf x86-64. Binde den Datenträger mit der Sicherung möglichst schreibgeschützt ein. Für das Ziel brauchst du einen beschreibbaren, bereits eingehängten Datenträger mit ausreichend freiem Platz. Prüfe die Einhängepunkte etwa mit `lsblk -f`. Das Programm partitioniert, formatiert, entsperrt und mountet keine Laufwerke.

Ohne installiertes Paket im entpackten Verzeichnis starten. Auf einem Medium mit Ausführungssperre die geprüfte Programmdatei zuerst in ein eigenes ausführbares Verzeichnis kopieren.

```sh
./sanctuary recovery --lang de
```

1. Wähle **4** für den Inhalt. Gib den Ordner mit `repository.json`, `snapshots` und `objects` an. Die neuesten Sicherungen stehen oben. Notiere ID, Zeitpunkt und relativen Pfad.
2. Starte den Assistenten erneut. **3** prüft die gesamte Sicherung. Bei einem beschädigten Objekt kannst du andere intakte Dateien einzeln retten.
3. **2** stellt wieder her. Gib den relativen Pfad ohne Anführungszeichen ein oder drücke für alles Enter. Wähle einen neuen Zielordner außerhalb des Sicherungsordners. Das übergeordnete Verzeichnis muss existieren.
4. Kontrolliere ID, Ziel und Größe vor der Bestätigung mit **JA**. Die Ordnerstruktur der Auswahl bleibt erhalten. Prüfe das Ergebnis, bevor du es weiterverwendest.

## Wenn etwas schiefgeht

- Bei Platzmangel einen anderen Zielordner wählen. Ein fehlgeschlagener Schreibvorgang kann nach einem Stromausfall temporäre Daten hinterlassen. Die vollständige Kopie wird erst am Ende unter dem Zielnamen veröffentlicht.
- Bei einer Sperre vor einem weiteren Backup sicherstellen, dass kein Schreibvorgang mehr läuft. Niemals eine aktive Sperre entfernen. Das Lesen vorhandener Snapshots benötigt keine Schreibsperre.
- Die Integritätsprüfung erkennt beschädigte Daten, belegt aber nicht die Herkunft. Nur eigene vertrauenswürdige Sicherungen verwenden. Dateien aus der Wiederherstellung vor dem Ausführen prüfen.
- Erfasst werden reguläre Dateien, Verzeichnisse und einfache Unix-Rechte. Links und Spezialdateien stoppen den Sicherungslauf. Eigentümer, Zeitstempel, ACLs, erweiterte Attribute und Hardlink-Beziehungen werden nicht rekonstruiert. Anwendungen vor dem Sichern schließen. Für laufende Datenbanken zuerst einen konsistenten Export erstellen.

## English quick start

On a Linux x86-64 console, use `sanctuary recovery --lang en` or run `./sanctuary recovery --lang en` from the extracted portable kit. The kit needs a running Linux system. It does not boot a computer. Mount a trusted backup drive and a writable destination first. Choose **4** to browse, **3** to verify or **2** to restore. Leave the relative path blank to restore everything. Use a new directory and confirm with **YES**. Backups are unencrypted. Keep a second copy and test recovery before relying on it.
