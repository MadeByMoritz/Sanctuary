# Sanctuary · Dateirettung ohne Desktop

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
