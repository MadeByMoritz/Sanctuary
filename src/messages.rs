// SPDX-License-Identifier: LicenseRef-MOL-1.0
// Localize only known backend messages. Paths and system diagnostics are data.
pub fn detail(s: &str, de: bool) -> &str {
    if !de {
        return s;
    }
    match s {
        "Read-only disk" => "Schreibgeschütztes Laufwerk",
        "Disk changed" | "Drive changed. Refresh list." => {
            "Laufwerk geändert. Liste aktualisieren."
        }
        "Recovery medium protected" => "Das Rettungsmedium ist geschützt.",
        "Expected a regular file" => "Eine normale Datei auswählen.",
        "Destination already exists" => "Das Ziel existiert bereits.",
        "Save under /backup" => "Unter /backup speichern.",
        "Invalid Sanctuary image"
        | "Invalid header"
        | "Invalid image geometry or length"
        | "Damaged disk image"
        | "Invalid image size" => "Abbild ungültig oder beschädigt.",
        "Source changed during write. Target incomplete!" => {
            "Quelle beim Schreiben verändert. Ziel unvollständig!"
        }
        "Read-back failed. Target incomplete!" => {
            "Rückleseprüfung fehlgeschlagen. Ziel unvollständig!"
        }
        "Expected Sanctuary recovery ISO" => "Ein Sanctuary-Rettungs-ISO auswählen.",
        "Unknown or ineligible device" => "Unbekanntes oder ungeeignetes Laufwerk.",
        "Interactive terminal required" => "Interaktives Terminal erforderlich.",
        "Cancelled" => "Abgebrochen.",
        "Target size and logical sector size must match exactly" => {
            "Laufwerksgröße und logische Sektorgröße müssen genau übereinstimmen."
        }
        "Expected USB disk with 512-byte sectors and sufficient space" => {
            "USB-Laufwerk mit 512-Byte-Sektoren und ausreichend Platz erforderlich."
        }
        "Absolute path required" => "Vollständigen Pfad eingeben.",
        "Confirmation mismatch" => "Bestätigung stimmt nicht überein.",
        "Expected .san" => "Dateiname muss auf .san enden.",
        "Not enough space (3 GiB reserve)" => {
            "Zu wenig freier Speicher. 3 GiB bleiben als Reserve frei."
        }
        "Kernel, account or mount configuration differs" => {
            "Kernel, Benutzerkonten oder Einhängepunkte haben sich geändert."
        }
        "Restore scheduled" | "Pending restore" => "Wiederherstellung bereits vorgemerkt.",
        "Missing initramfs hook" => "Wiederherstellungsmodul im Startabbild fehlt.",
        "Administrator required" => "Administratorrechte erforderlich.",
        "Damaged restore point" | "Incomplete restore point" => {
            "Wiederherstellungspunkt beschädigt oder unvollständig."
        }
        "Unknown restore point" | "Point required" => {
            "Einen vorhandenen Wiederherstellungspunkt auswählen."
        }
        "System changed during backup" | "System changed during restore" => {
            "Das System hat sich während des Vorgangs geändert."
        }
        "Cannot cancel" => "Die Vormerkung lässt sich nicht mehr aufheben.",
        "Duplicate point" => "Dieser Wiederherstellungspunkt existiert bereits.",
        "Unsafe storage" => "Unsichere Zugriffsrechte im Sicherungsverzeichnis.",
        "Restore points require a shared root filesystem" => {
            "Die gesicherten Ordner müssen auf dem Root-Dateisystem liegen."
        }
        "Missing kernel, modules or GRUB platform files" => {
            "Kernel, Module oder GRUB-Dateien fehlen."
        }
        "Choose a new .iso file and a valid kernel version" => {
            "Neuen ISO-Dateinamen und gültige Kernelversion wählen."
        }
        _ if s.starts_with("Nested mount: ")
            || s.starts_with("Separate or linked system directory: ") =>
        {
            "Separat eingehängtes oder verknüpftes Systemverzeichnis erkannt."
        }
        _ => s,
    }
}
