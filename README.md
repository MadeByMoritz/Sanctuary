# Sanctuary

Sanctuary is the planned recovery, diagnosis, repair and backup project for
PinkStarOS. The first recovery path must work without Orbit, graphics or
network access.

**Status: planning only.** This repository contains documentation preparation;
no recovery command, backup engine or repair UI is implemented. No product
license has been selected.

- [Recovery plan, safety model and acceptance criteria](PLAN.md)
- [Repository-specific working instructions](AGENTS.md)
- [Orbit desktop](https://github.com/MadeByMoritz/orbit) — read-only optional UI reference
- [Orbit Kit source](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only; optional integration is undecided
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only; currently private

Repairs and restores must identify their target and expected changes before
execution. No user data is deleted automatically.
