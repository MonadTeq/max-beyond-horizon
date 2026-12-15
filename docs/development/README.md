# Development

Plans, build, tools, release checklist.

> **The unified project plan — [`../PLAN.md`](../PLAN.md)** (goals, status,
> open work by agents). The plans below are detail/history; new tasks are
> recorded only in the master plan.

| Document | Contents |
|---|---|
| [../PLAN.md](../PLAN.md) | **The unified master plan** (goals, status, backlog by agent) |
| [build.md](build.md) | Build, run, required tools and libraries |
| [PLAN-host-mode.md](PLAN-host-mode.md) | Host network mode (P2P) — goal 2 (current detailed plan) |
| [agent-programmer.md](agent-programmer.md) | Programmer agent guide (rules and workflow) |
| [rust-programming-rules.md](rust-programming-rules.md) | Canonical Rust programming rules |
| [analyst-rules.md](analyst-rules.md) | Analyst rules |
| [architect-rules.md](architect-rules.md) | Architect rules |
| [release-checklist.md](release-checklist.md) | Release checklist with evidence |
| [wiki-design.md](wiki-design.md) | Wiki design: principles, structure, templates, process, owner decisions D1–D9 |
| [wiki-design-migration.md](wiki-design-migration.md) | Wiki migration: page catalogue, phases M0–M7, weekly and release gates |
| [profiling.md](profiling.md) | Profiling: Tracy (zones, frame graph) and RenderDoc (GPU path), "profiling does not change behavior" gates |

## Quick start

```sh
# All tests + QA + build (Docker):
bash cicd/ci.sh

# Build the Windows game binary (host: MSVC + vcpkg SDL3):
pwsh -NoProfile -File cicd/scripts/build-windows-ui.ps1

# Build the Linux binary:
bash release.sh
```

Details are in [build.md](build.md).
