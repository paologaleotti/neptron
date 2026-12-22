# NEPTRON documents

The map of the documents. The code is the truth. When a page and the code differ, the page is wrong: correct it in the same commit. One exception: when `docs/safety.md` and the code differ, stop and report, because the fault can be in the code.

## Read first

| Document | What it answers |
| --- | --- |
| [product.md](product.md) | What is NEPTRON, what is built, what is planned with no task |
| [architecture.md](architecture.md) | Which crates exist, what may depend on what, where the contracts are |
| [safety.md](safety.md) | How a monitor stays safe |
| [testing.md](testing.md) | Which test proves what, and what only hardware shows |
| [../CLAUDE.md](../CLAUDE.md) | The rules of the work and the code standards |

## The rest

| Place | Contents |
| --- | --- |
| [flows/](flows/README.md) | What the code does, step by step, from power on to a game on the screen |
| `spec/` | The rules of one feature. A spec names its task and its ADRs |
| [adr/](adr/README.md) | Decisions that changed the design. History: a later change adds a line to the Status |
| [open-points.md](open-points.md) | Questions with a default that are still open. Search by id (`OP-NNN`) in `docs/`, because a settled one is in the archive |
| [archive/](archive/open-points.md) | The settled open points and the research of the RGB boards. History: not a source for the code of today |
| [taskboard.toml](taskboard.toml) | The tasks by release. Search it by id |
| [hardware-checklist.md](hardware-checklist.md) | The checks that need real hardware, and their results |
| [ci.md](ci.md) | The continuous integration and the release |
| [orchestrator.md](orchestrator.md) | How the orchestrator runs a task |
| `release-notes/` | The text of each release |

Each crate and app has a `README.md` with its purpose, its interface and what it must not depend on. `os/README.md` and `os/REFERENCE.md` cover the images, and `xtask/README.md` covers every command.

## The first definition and plan

Until 2026-12-22 `docs/` held a definition (16 files), a build plan (11 files) and the notes of their review. The product passed them. They are in the git history: commit `31cee675` has them all. Commit texts, ADRs and older specs name them.

| Old file | Where its content is now |
| --- | --- |
| `definition/01`, `02`, `13`, `14`, `15` | `product.md`, `open-points.md`, `archive/open-points.md` |
| `definition/03`, `04`, `11`, `12` | `architecture.md`, flows 04 and 05, `spec/video-policy-cases.md` |
| `definition/05` | `safety.md`, `spec/display-guard.md`, `spec/tube-choice.md` |
| `definition/06` | `spec/tate.md`, `spec/internal-resolution.md`, flow 05; shaders in `product.md` |
| `definition/07` | `data/hardware/README.md` |
| `definition/08` | `architecture.md`, `spec/ui-layout.md`, `spec/ui-navigation.md`, flow 07 |
| `definition/09` | `spec/input-players.md`, `spec/controls.md`; guns and wheels in `product.md` |
| `definition/10` | `os/README.md`, `os/REFERENCE.md`, flows 01 and 08; updates and Wi-Fi in `product.md` |
| `plan/01`, `02`, `04`, `05` | `testing.md` |
| `plan/03` | `crates/neptron-ipc/README.md`, flow 09, `xtask/README.md` |
| `plan/06` | `spec/libretro-host.md` |
| `plan/07`, `08` | The rules in `CLAUDE.md`, the contracts in the code (ADR 0001), the tasks on the board |
| `plan/09` | `ci.md`, `CLAUDE.md`, `orchestrator.md` |
| `plan/10` | `CLAUDE.md`, "Code standards" |
