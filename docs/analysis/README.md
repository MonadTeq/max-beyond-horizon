# Analysis

Analysis materials: reverse engineering of the original, visual and behavior
verification against the C++ port.

| Document | Contents |
|---|---|
| [visual-1to1-status.md](visual-1to1-status.md) | 1:1 visual parity status: resource formats (WRL, simple/big image, sprites, cursors), window layout, plans A–F, risks |
| [reverse-engineering.md](reverse-engineering.md) | An index of the RE artifacts in `origins/max-original-dasm/` |
| [mechanics-coast-shot-splash.md](mechanics-coast-shot-splash.md) | A spec for the Developer: coast (`SURFACE_TYPE_COAST`), speed per shot (`UpdateInfoDisplay`), splash (`ATTRIB_ATTACK_RADIUS`) — oracle rules and port status |
| [backbone-crate-assessment.md](backbone-crate-assessment.md) | Architect assessment: extracting the network protocol into a separate crate — options A–D, criteria, verdict (no extraction), revisit triggers, a behavior-neutral CRC zero-diff plan |
| [owner-bugs-2026-12-06.md](owner-bugs-2026-12-06.md) | The owner's nine 2026-12-06 bug items: for each — the oracle rule with file:line (Klei C++ port), the Rust port status, and what to change; item 9 is verified correct |
| [shortage-interrupt-oracle.md](shortage-interrupt-oracle.md) | Two End Turn bugs: a shortage must interrupt the turn transfer (`RefreshOrders`/`ValidateIndustry`), and the button colour must follow the next active team (`GameManager_UpdateGui` → `ActiveTurnTeam`) |
| [mine-build-displacement-oracle.md](mine-build-displacement-oracle.md) | Mine build: the builder is displaced off the site and the placed building stays (`PrepareConstructionSite`/`StepMoveUnit`, `SpawnNewUnit`, `BuildingReady`); the port's inversion (building spawned on `target_grid` instead of the tape) and what to change |
| [build-site-placement-oracle.md](build-site-placement-oracle.md) | Construction site (`LRGTAPE`/`LRGSLAB`/`LRGCONES`) must not show on an unbuildable cell: validation before the site (`UnitsManager_IssueBuildOrder`), the ghost cursor (`MoveUnitAndParent`/`CURSOR_MAP2`), and resource shortage (no complex gate — the site is placed, work stops later); the port's ghost drawn on invalid cells and the missing 1× on-hand-raw pre-check |
| [landing-proximity-ring-animation.md](landing-proximity-ring-animation.md) | The landing-site ring animation: `GameManager_DrawProximityZones` expands the red RANGE ring 1→3 and the yellow SCAN ring 1→14 one cell per ≈ 42 ms tick; the port draws only the settled rings and needs the expansion clock (plus a correction that the rings do render, contrary to `landing.rs:32-36`) |
| [units-catalog-preview-corner-flic.md](units-catalog-preview-corner-flic.md) | The units catalog `Preview` column: the in-game top-left preview is the `WINDOW_CORNER_FLIC` 128×128 window drawing the `F_*` FLC (not the `P_*` portrait, not `A_*`), frame 0 through the window palette `FRAMEPIC`; where to generate it |
| [ai-production-threat-oracle.md](ai-production-threat-oracle.md) | Two owner defects: production by `AiStrategy` (the six channels P1–P6, oracle vs port) and the return-fire/retaliation evaluation (threat maps, `AiAttack_EvaluateAssault`, `TaskFrontalAttack::IssueOrders`, `AiPlayer_CalculateProjectedDamage`); the port gaps — a missing assault gate, a stubbed frontal-attack loop, and the `rounds × damage` projected-damage simplification |
| [economy-placement-rules.md](economy-placement-rules.md) | Five economy building placement rules (mines flush, factory clearance, advance connectors, storage load threshold, builder pool): for each — the oracle rule with `file:line`, the Rust port status, and what to change |

## Where the RE materials live

The main disassembly artifacts are in `origins/max-original-dasm/`:
- `TOOLS.md` — tools and procedures;
- `tools/dosbox/entry-strategy.md`, `runtime-placement.md` — dynamic analysis (entry 0x26C714 etc.);
- `functions-named.csv` — a catalog of functions with C++ names;
- `formats/*.md` — format specifications (RES, WRL, SPW/sprites);
- reference Python parsers in `tools/`.
