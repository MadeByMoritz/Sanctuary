# Sanctuary repository instructions

## Scope and status

- `PLAN.md` is a proposal. No recovery, backup, restore or GUI feature is
  implemented in this repository.
- Preserve existing user changes. Do not add product code, a backup backend or
  a license as part of documentation preparation.

## Safety and privacy

- Read-only diagnostics are the default. Do not run repair, mount, format,
  bootloader or restore operations against real devices without explicit
  authorization; use disposable images.
- Never delete user data automatically. Require a clear, target-specific
  preview and confirmation for writes. Re-check device and mount state just
  before execution.
- Do not log passwords, LUKS keys, tokens, private file contents or unredacted
  diagnostics. No silent uploads or rollback claims.
- A missing tool, network or graphical session must be reported explicitly;
  do not turn failure into apparent success.

## Integration and documentation

- Debian 13/amd64 and Debian tools are the target context; APT/dpkg remain
  intact. Restic, Borg, Snapper, Rust and Orbit Kit are unapproved candidates.
- [Orbit](https://github.com/MadeByMoritz/orbit),
  [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit)
  and [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all)
  are read-only references. Orbit Kit needs API/license review; the styleguide
  is private and must never receive a push, edit or PR without explicit prior
  consent.
- Keep DE/EN and text-only recovery first-class; future GUI must be
  keyboard/screen-reader accessible.
- Verify docs, links, Markdown and `git diff --check`; introduce no license or
  external dependency without review.
