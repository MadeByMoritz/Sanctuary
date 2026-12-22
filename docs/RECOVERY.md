# Sanctuary · Recovery ohne Desktop

## Wiederherstellungspunkte

Wähle **Recovery → System und USB → Wiederherstellungspunkte**. Mit **Jetzt erstellen** speicherst du einen manuellen Punkt. Über **Punkte laden** kannst du nach grafischer Adminfreigabe die Automatik ein- oder ausschalten. Beim Einschalten entsteht zuerst ein Punkt. Danach erstellt Sanctuary täglich und vor der ersten Paketänderung über APT pro Tag je einen Punkt. Fehler beim automatischen Sichern brechen APT nicht ab. Die letzten vier Punkte bleiben erhalten, einschließlich manueller Punkte.

Wähle einen Punkt, prüfe Datum und Uhrzeit und klicke auf **Zurücksetzen vormerken**. Nach der Prüfung und Vorbereitung kannst du die Vormerkung noch aufheben. Speichere deine Arbeit und starte den Rechner neu. Bis dahin pausieren APT-Änderungen. Falls die Vormerkung nach dem Neustart bestehen bleibt, prüfe die Boot-Konfiguration oder hebe sie auf.

Die lokalen Archive unter `/var/lib/sanctuary-points` enthalten `/usr`, `/etc` und `/var/lib/dpkg`, einschließlich vertraulicher Systemdaten. Nur root erhält Zugriff. Sie sind unverschlüsselt. Programme und Systemkonfiguration werden auf den gewählten Stand zurückgesetzt, auch Sicherheitsupdates. Prüfe danach verfügbare Updates. Benutzerverzeichnisse, Datenbanken, zusätzliche Anwendungsdaten unter `/var`, `/opt`, EFI und Kernel unter `/boot` werden nicht zurückgesetzt. Änderungen an Konten, Kerneldateien oder der Mount-Konfiguration können die Rückkehr zum Punkt verhindern. Sichere wichtige Daten zusätzlich extern.

Die Vorbereitung benötigt freien Platz für die entpackten Verzeichnisse und eine Reserve von 3 GiB. Das alte Verzeichnis bleibt nach dem Wechsel unter `previous` bis zur nächsten Vorbereitung erhalten. Das Verfahren setzt ein gemeinsames Linux-Root-Dateisystem ohne separate Mounts in den gesicherten Bäumen, Debian initramfs-tools und einen unterstützten Verzeichnistausch voraus. Getestet mit ext4. Die Sicherung ist eine laufende Dateikopie, kein atomarer Snapshot aller Dienste.

## Systemabbild und Rettungsstick

1. Verwende ein eigenes Sanctuary-1.4-ISO oder erstelle es in **Recovery → System und USB** oder mit `sanctuary-media "$HOME/Sanctuary-1.4.iso"`. Auf Debian amd64 braucht der Bau einen lesbaren Kernel mit passenden Modulen, GRUB für PC und EFI, BusyBox, kmod, binutils, cpio, gzip, xz-utils, mtools, xorriso und ggf. zstd. Das fertige ISO braucht diese Werkzeuge nicht.
2. Hänge alle Partitionen eines entbehrlichen USB-Sticks aus. Wähle in **Recovery → System und USB → Recovery-USB** die ISO und **Laufwerke laden**. Wähle das Ziel, prüfe Modell und Größe und bestätige mit **USB-Stick überschreiben**. Die grafische Adminfreigabe erfordert einen Polkit-Agenten. Verwende nur ein vertrauenswürdiges ISO. Das Schreiben löscht die vorhandene Partitionierung. Ein USB-Laufwerk mit 512 Byte logischer Sektorgröße ist erforderlich. Dies ist keine sichere Datenlöschung.
3. Fahre den Rechner vollständig herunter. Starte den Stick über das Bootmenü (x86-64, BIOS oder UEFI ohne Secure Boot, US-Tastenbelegung). Der Stick läuft lokal mit Root-Rechten. Halte ihn unter Verschluss.
4. Wähle im Vollbildassistenten mit Pfeiltasten und Enter zwischen Sichern, Wiederherstellen und Prüfen. Q geht zurück. Nutze eine separate ext4-Partition als Sicherungsmedium. Das Systemlaufwerk selbst muss ausgehängt bleiben. Die Dateien werden automatisch im Stammverzeichnis der Sicherungspartition benannt. Für andere Pfade gibt es **Weitere Werkzeuge**.
5. Ein Abbild benötigt die gesamte Laufwerksgröße plus 56 Byte und Platz für das Dateisystem. Auch freier Speicher, gelöschte Daten und Schlüssel können enthalten sein. Sanctuary fügt keine Verschlüsselung hinzu.
6. **Zurückspielen überschreibt das gesamte Ziel.** Größe und logische Sektorgröße müssen exakt passen. Stromversorgung sichern, nicht unterbrechen und auf die Rückleseprüfung warten. Danach ausschalten und den Stick entfernen.

Für ausgehängte Zusatzlaufwerke gibt es **Abbild sichern** und **Zurückspielen** direkt in der Desktop-Oberfläche. Das laufende Systemlaufwerk erfordert den USB-Start oder den Eintrag im Startmenü.

## Sanctuary Recovery im Startmenü

Ab 1.3 steht im GRUB-Startmenü der Eintrag **Sanctuary Recovery**. Er startet denselben Assistenten wie der Stick, direkt von der Platte: Kernel und Recovery-Umgebung liegen in `/boot/sanctuary` und werden komplett in den Arbeitsspeicher geladen. Das Systemlaufwerk bleibt dabei ausgehängt. Du kannst es also ohne Stick sichern oder ein Abbild zurückspielen. Für das Abbild brauchst du trotzdem ein zweites Laufwerk.

- Das Paket legt den Eintrag bei der Installation an und hält ihn bei jedem Kernel-Update auf dem neuesten Kernel (`/etc/kernel/postinst.d/sanctuary`). Fehlt BusyBox oder ist `/boot` voll, fehlt nur der Eintrag. Die Kernel-Installation läuft trotzdem durch.
- Der Eintrag startet mit der Systemsprache: Deutsch auf deutschen Systemen, sonst Englisch.
- Von Hand bauen: `sudo sanctuary-media --boot` und danach `sudo update-grub`.
- Abschalten: `GRUB_DISABLE_SANCTUARY=true` in `/etc/default/grub`, dann `sudo update-grub`. Beim nächsten Kernel-Update verschwindet auch `/boot/sanctuary`. Sofort geht es mit `sudo sanctuary-media --remove-boot`.
- Platzbedarf in `/boot`: etwa die Größe eines Kernels plus 10 bis 20 MiB.
- Zurückgespielt wird über den Startmenü-Eintrag das gesamte Laufwerk, auch `/boot`. Ein Abbild bringt also seinen eigenen Stand von Sanctuary Recovery mit.
- Kann das System nicht mehr starten, weil GRUB oder `/boot` beschädigt sind, hilft nur der Stick. Erstelle ihn deshalb trotzdem.

Den Eintrag zeigt der PinkStarOS-Bootmanager [Sputnik](https://github.com/MadeByMoritz/Sputnik-Bootmanager) mit einem Rettungsring als Icon (GRUB-Klassen `sanctuary` und `recovery`).

Pro Abbild wird ein ganzes Laufwerk einschließlich Partitionstabelle und EFI-Partition kopiert. Firmware, UEFI-NVRAM, TPM und weitere Laufwerke sind separat zu behandeln. Es gibt keine automatische Bootreparatur. Die lokalen Punkte sind vom Abbild unabhängig. Die Dateirettung verwendet eigene Snapshots. Die Prüfsumme schützt vor unbemerkter Beschädigung, liefert aber keinen Herkunftsnachweis.

## Offline recovery

Open **System and USB → Restore points → Load points** to enable daily and pre-APT snapshots. Restore points cover /usr, /etc and /var/lib/dpkg. A scheduled restore runs on reboot. Secure personal data separately. Use **Recovery USB** to write a trusted ISO to an unmounted USB stick. Boot it with BIOS or unsigned x86-64 UEFI. Follow the arrow-key wizard and use a separate ext4 backup partition. Images include unused space and are unencrypted. Restoring overwrites the entire matching disk. Never interrupt a restore.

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
