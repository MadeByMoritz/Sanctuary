# Sanctuary project plan

## Status and vision

**Planning only. Implemented product features: none.** No CLI, recovery image,
backup integration or GUI exists in this repository. No product license has
been selected.

Sanctuary is PinkStarOS's recoverability layer. P0 is a usable diagnostic and
recovery path from TTY or recovery media when Orbit, network or graphics are
unavailable. P1 may add a graphical front end. It must protect personal data,
report partial changes honestly and use established Debian utilities rather
than inventing a filesystem or backup format.

## Feature status

**Planned P0**

- Provide a GRUB recovery/older-kernel route, TTY and safe graphics fallback;
  document an installer or separate recovery medium path.
- Diagnose boot/kernel, failed systemd units, journal, storage/SMART, free
  space, mounts, graphics and network. Clearly distinguish facts from
  suggestions.
- Identify root, boot, data and encrypted devices; request a user's LUKS
  password only when needed and never log it.
- Export only selected logs; redact tokens, passwords, private data and
  device identifiers unless the user deliberately includes them.
- Show package-manager state. Offer `dpkg --configure -a` or APT repair only
  after explaining the diagnosis and obtaining explicit confirmation.
- Restore Eclipse keyring/source configuration only from verified trusted
  sources; never inject an unsigned repository.
- Back up Orbit/greeter configuration before selective reset. Do not erase
  personal data when repairing a session.
- Offer bootloader repair only after validating the exact disk, EFI System
  Partition and UEFI/BIOS mode.

**Planned P1 / optional**

- Full graphical recovery and backup interface, after CLI and text fallback.
- User/system data selection, removable or local targets, optional NAS,
  encryption, schedule and rotation after a privacy and threat review.
- Btrfs/Snapper snapshots only as an optional convenience. State explicitly
  which of `/`, `/home`, `/boot` and ESP are covered; a snapshot is not a
  complete backup or an atomic APT rollback.
- Established backup tools such as restic or Borg are candidates only; no
  backend is selected.

**Already implemented**

- No Sanctuary product functionality is implemented. Debian rescue tools,
  GRUB and backup projects are references, not Sanctuary dependencies.

## Architecture and interfaces

| Component | Responsibility | Boundary |
|---|---|---|
| CLI/recovery UI | Read-only diagnostics, plan display and user confirmation | Works without Orbit and without network |
| Privileged operation adapter | Execute a small set of explicit repairs | Least privilege; no arbitrary root shell |
| Device/file-system inspector | Report devices, mounts, encryption and health data | Read-only until a separately confirmed action |
| Repair adapters | APT/dpkg, bootloader, filesystem and session repair | Validate target/state before action; preserve user data |
| Backup/restore adapter (optional) | Use selected established backend | User-selected source/destination, preview and restore verification |
| Log exporter | Bundle selected diagnostics | Redaction preview, no automatic upload |

Kosmos may provide recovery media; PinkPkg may report package state; Eclipse
may provide a verified public keyring; Sputnik and Zenit may provide boot or
hardware context. Those links need versioned, absent-safe contracts. No
specific IPC, GUI toolkit, backup tool or privilege mechanism is chosen.

## Prerequisites

- PinkStarOS Debian 13 rootfs, TTY and recovery boot path.
- Trusted Debian/Eclipse package source and keyring recovery procedure before
  offering repository repair.
- Tested device identity and mount-state detection before any filesystem or
  boot repair.
- Dedicated disposable VM/test media; do not test destructive actions on a
  development host.
- Rust CLI and Orbit Kit are candidates, not current dependencies.
- Review licenses of any backup or diagnostic tool before redistributing it;
  no project license is set here.

## Security and privacy boundaries

- Read-only diagnosis is the default. No automatic write, deletion, format,
  mount modification, bootloader install or package repair.
- Every destructive or privileged step shows exact device/path, expected
  changes, prerequisites and recovery limits, then requires explicit
  confirmation.
- Never log passwords, encryption keys, tokens or private file contents.
  Diagnostic exports are local and user-controlled, not silently uploaded.
- Revalidate device and mount state before action; reject ambiguous target,
  mounted-filesystem repair and stale plan.
- Never promise rollback. State precisely which operations completed if a
  process fails.
- No network service, remote access or telemetry by default.

## Failure cases

Handle missing tools, offline state, damaged filesystem, mounted target, bad
LUKS password, wrong disk, duplicate labels, insufficient space, failed SMART
read, unsupported filesystem, missing keyring, invalid/expired repository,
APT lock, interrupted package repair, failed bootloader write, absent EFI
partition, full backup target, unavailable encryption key, partial restore,
conflicts, permissions, abrupt power loss and failed recovery boot. Stop
unsafe actions; state partial effects and next safe steps.

## Accessibility

P0 CLI must be readable in text mode, keyboard operable, work without color,
support DE/EN, avoid truncated error details and remain usable at low
resolution. P1 UI must provide keyboard-only flow, screen-reader names,
high contrast, scalable text, small-window layout, explicit action previews
and visible cancel/return paths. Recovery cannot require a working screen
reader or network to boot.

## Inspiration and references

- [Debian 13 installation guide](https://www.debian.org/releases/trixie/amd64/index.en.html) — installer and system recovery context.
- [restic](https://restic.net/) and [BorgBackup](https://www.borgbackup.org/) — candidate backup concepts, not selected dependencies.
- [Snapper project](https://github.com/openSUSE/snapper) — optional snapshot concepts; snapshots are not full backups.
- [Orbit](https://github.com/MadeByMoritz/orbit) / [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only optional UI reference.
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only and private.

## Delivery phases

1. **Recovery design:** threat model, recovery modes, device-state model,
   diagnostic redaction and operation authorization.
2. **Read-only P0:** TTY diagnostics and export preview using VM fixtures.
3. **Confirmed repair P0:** isolated package/session/boot repairs and recovery
   route, only after safe target validation.
4. **Backup/restore P1:** selected backend and full restore validation on
   separate test media.
5. **Optional GUI/release:** accessibility, offline behavior, package and
   integration acceptance, license/security review.

No phase beyond documentation has started.

## Open decisions

- Recovery media versus installed-system-only P0 scope.
- CLI implementation/toolchain and optional GUI toolkit.
- Exact repair operations and privilege broker.
- Which logs/identifiers are redacted by default and export format.
- Backup engine, encryption/key custody, destinations, retention and schedule.
- Btrfs/Snapper support and snapshot boundaries.
- Relationship to installer recovery and older-kernel boot.

## Acceptance criteria

- [ ] TTY diagnostics work without graphics, Orbit, network or optional services.
- [ ] Incorrect device, mounted filesystem, stale device identity and denied permissions prevent all writes.
- [ ] Tests cover broken greeter, interrupted upgrade, full disk, invalid source/keyring, offline state, bad bootloader, LUKS failure and missing tools.
- [ ] Every repair displays exact target/action and obtains confirmation; logs record actual outcomes without secrets.
- [ ] A disposable VM can recover package state and bootloader using documented steps; no user data is lost.
- [ ] Backup and restore are not accepted until a complete restore to separate test media has been verified.
- [ ] Exported diagnostics pass redaction tests and are never uploaded automatically.
- [ ] DE/EN, keyboard-only, no-color terminal, text fallback and (for P1 GUI) screen-reader, contrast and scaling checks pass.
- [ ] Package install/upgrade/remove/purge and license obligations are reviewed before stable release.
