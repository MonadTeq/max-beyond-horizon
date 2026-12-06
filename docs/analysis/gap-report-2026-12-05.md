# Consolidated gap report: open bugs and unimplemented vs the original

Snapshot date: 2026-12-05. Author: Analyst (DeepSeek v4 Pro). Purpose: a single
summary of what remains on the problems and what is not implemented compared to
the original, with sources. Statuses: **open** / **queued** / **needs repro** /
**owner decision**.

Sources: [qa-backlog](../../qa/plans/qa-backlog.md),
[golden-triage](../../qa/plans/golden-triage.md),
[test-optimization](../../qa/plans/test-optimization.md),
[ai-port-status](ai-port-status.md),
[ai-plugin-design](../architecture/ai-plugin-design.md),
[PLAN](../PLAN.md),
[hd-art-production](../development/hd-art-production.md),
[remaster-hd](../development/remaster-hd.md),
[distro-installers](../development/distro-installers.md),
[release-checklist](../development/release-checklist.md),
[Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls), the developer pages
[Dev-AI](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-AI),
[Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster),
[Dev-Release](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Release),
[Dev-QA-and-CI](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-QA-and-CI) and the fresh analyses:
[mechanics-coast-shot-splash](mechanics-coast-shot-splash.md),
[turn24-attack-hang](turn24-attack-hang.md),
[tape-factory-anims](tape-factory-anims.md),
[glow-clan-landing](glow-clan-landing.md),
[bloom-design](../development/bloom-design.md) §7.

---

## 1. Open bugs

### 1.1 Backlog (qa-backlog.md)

| # | Defect | Priority | Status |
|---|---|---|---|
| 1 | Disabled factories still consume RAW | IMPORTANT | **open** |
| 2 | A unit does not move along its route at the end of the turn | IMPORTANT | **needs repro**: the end-of-turn drain is implemented and tested ([ai-port-status](ai-port-status.md) "2026-12-01"), but the owner (2026-12-02) still sees the symptom; the unit type, the click target, the End Turn moment and whether Shift was held are needed |
| 3 | Shift+click (plotting a route without movement) does not work | IMPORTANT | **needs repro**: the 2026-12-01 implementation exists (`hud::build_route_plot_order`, tests), the owner records "not fixed"; the symptom is not clarified (the route is not drawn / the unit walks / the cursor does not change) |
| 4 | QA-SOAK-CLOSE-HANG: the built-in AI's turn does not close in the soak scene | BLOCKER | **open**: the tests are `#[ignore]`, the soak is quarantined; the turn stalls at 12,000 ticks, `end_turn_retry_counter` grows ~8/1000 ticks. The probable root is [turn24-attack-hang](turn24-attack-hang.md) (candidates #8/#9: a frozen foreign missile + the drain clauses); the owner fork — in §3.3 there |
| 5 | No survey-scout circles on the cells | IMPORTANT | **open** |

### 1.2 Fresh owner observations

| Symptom | Status | Where recorded |
|---|---|---|
| Coast: "tanks drive on the coast" | **needs repro**: the code, data and tests match the oracle (only the types with the `COAST` bit enter); the symptom contradicts the code; the map/type/cell are needed | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §1.5–1.6; [ai-port-status](ai-port-status.md) "2026-12-04 (evening, 3)" |
| Splash: "MissileCrawler damages several units" | **needs repro**: radius 2 exists only on `ROCKTLCH`, `MISSLLCH` is single-target; the data/tests are green; the scenario is needed | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §3.3–3.4 |
| `combat-tb.qa`: `assert screen=GameOver` | **open** (pre-existing): the AI army (owner decision 2026-12-03) destroys the scenario's three units; FAIL on HEAD too | [golden-triage](../../qa/plans/golden-triage.md) "2026-12-05" |
| `victory.qa`: `assert victory` | **open** (pre-existing): defeat by worth (AI 263 vs RED 83) | [golden-triage](../../qa/plans/golden-triage.md) "2026-12-05" |
| `production.qa`: `hint` on turn 11 ("Begin turn 11." instead of "A new Training Hall…") | **open** (pre-existing) | [golden-triage](../../qa/plans/golden-triage.md) "2026-12-05" |
| soak: the AI turn does not close | see QA-SOAK-CLOSE-HANG (§1.1) | [qa-backlog](../../qa/plans/qa-backlog.md) §5 |
| A unit with a route does not move at the end of the turn | see §1.1 item 2 | [qa-backlog](../../qa/plans/qa-backlog.md) |
| The Shift route does not work | see §1.1 item 3 | [qa-backlog](../../qa/plans/qa-backlog.md) |
| "On turn 24 the turns stopped being handed over" and "ATTACKING without a shot" | **open**: the analysis is ready, the probable common root (a frozen foreign reaction missile + the "will fire on the next pass" clause without a particle gate); the fix is not recorded; the owner fork | [turn24-attack-hang](turn24-attack-hang.md) §3.1–3.3 |
| The site stays when the builder dies; "blue smoke"; a factory without raw looks working | "blue smoke" **closed** (`f03059bc`, reference in [glow-clan-landing](glow-clan-landing.md)); the other two — **open**, the fixes described | [tape-factory-anims](tape-factory-anims.md) §0 |

The speed per shot from the same block — **implemented** 2026-12-04 (port of
`unitinfo.cpp:4195-4211`, re-pin of `combat-tb`/`missile-line`):
[ai-port-status](ai-port-status.md) "2026-12-04 (evening, 3)".

---

## 2. Not implemented vs the original (engine/AI)

### 2.1 Keyboard and control (the [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) catalog)

| Item | Status |
|---|---|
| `F1` — center/select the spotted enemy (there is no "tagged" unit in the port, F-keys are not part of `Key`) | **queued**: the F1 focus — owner decision 2026-12-05 |
| `F5`–`F8` — jump to a saved screen position; `Alt+F5`–`Alt+F8` — save | **open** |
| Arrows `←→↑↓` — stepwise map scroll (only edge auto-scroll exists) | **open** |
| `Shift+Done` — resume delayed attacks | **open** |
| Demo/debug keys (`Space` in demo, `Alt+Z/F3/T/D/F2`, `Ctrl+F2/F3/1..7`, QuickBuild, `Alt+C` PCX screenshot) — absent together with the debug mode | **open** |
| Minimap: a click centers the camera — **done** ([visual-1to1-status](visual-1to1-status.md) §49.3); pan by held LMB — **open** (the symptom to be clarified) | **needs repro** |

### 2.2 The AI port (deliberate deviations, [ai-port-status](ai-port-status.md), [Dev-AI](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-AI) §2)

| Item | Status |
|---|---|
| `TransporterMap` (march/transport): the transport's stop point is the nearest passable cell, not the `TransporterMap` cell | **open** (a deliberate deviation, closed when needed) |
| Full `AiAttack_EvaluateAssault`, attack merging (`CopyTargets`); `TaskSupportAttack` is not created with >5 secondary targets; `attack_zone_reached` = the leader within range | **open** (a deliberate deviation) |
| P7 site marking: `FindSiteForRadar`/`FindDefenseSite`/connectors are not ported; sites are found by `find_build_site` (AccessMap P5/P7) | **open** (a deliberate deviation, A.3) |
| The C++ spiral cursors `TaskSearchDestination` are replaced by a Chebyshev ring walk | **open** (a deliberate deviation, A.6; the candidate set and the radius order are the same) |
| `AIRTRANS` is not used by the ferry flow (in C++ it is preferred if built) | **open** |
| When the disembark cell is occupied — the neighboring free one (in C++ `AiPlayer::ClearZone`) | **open** |
| The drivers' pre-deploy hook: `DriverPhase::Deploy` is declared, but the host does not deliver it; `ChooseInitialUpgrades`/purchases for external drivers — a separate task (so far all computer slots purchase per the oracle until the first driver call) | **open**: [ai-plugin-design](../architecture/ai-plugin-design.md) §4.1; [ai-port-status](ai-port-status.md) "2026-12-03" |
| The soak defect of the builtin end-turn (the turn does not close) | **open** — see §1.1 QA-SOAK-CLOSE-HANG |
| The C++ clamp of the AI-turn window `max(endturn, 45)` is not ported: the port takes `settings["endturn"]` as is (`0` = no window), the AI turn in TB stalls at the `LOCAL_AI_TICK_LIMIT` of 12,000 ticks | **owner decision**: [ai-port-status](ai-port-status.md) "2026-12-03", the observation "the AI turn length grew" |

### 2.3 Functional gaps (not ported)

| Gap | Status |
|---|---|
| Campaign + single missions (scenarios) | **open**: the plan [campaign-missions](../development/campaign-missions.md) (4 stages); [qa-backlog](../../qa/plans/qa-backlog.md) §4 |
| Load/save (UI): the V70 backend exists, the in-match UI and writing a full V70 save are not ported | **open**: [qa-backlog](../../qa/plans/qa-backlog.md) §4 |
| P2P/host UI (Host/Join Network Game) | **open**: postponed "to the very last moment"; [PLAN](../PLAN.md) §8 |
| The original's host mode (P2P) (migration by `sequence number`, quorum, split-brain) | **open**: a separate task; [PLAN](../PLAN.md) §2 |
| Spectator (needs the server-side `TEAM_TYPE_SPECTATOR` support) | **open**: [release-checklist](../development/release-checklist.md) §1.1.0 "Residual limitations" |

---

## 3. Graphics / remaster

| Item | Status | Where |
|---|---|---|
| Phase 3 "chrome + backgrounds: AI + acceptance" (the full AI chrome) | **open**: the chrome bank is identity/xBRZ; AI accepted only for 81 large menu pictures (hybrid, decision 2026-12-01) | [hd-art-production](../development/hd-art-production.md) §Phases 3–5; [Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster) §3 |
| Phase 4 "UI/icons by hand" (40–70 h of manual work) | **open**: the 455 small pictures — xBRZ; no manual work was performed | [hd-art-production](../development/hd-art-production.md) §Order |
| Phase 5 "fonts" | the identity atlas is **ready** (R6); optional 8–16 h polish — **not performed** | [hd-art-production](../development/hd-art-production.md) §Order |
| Portraits: the catalog is exported (70 `P_*` + 70 FLC / 1085 frames), the client substitution is **not connected**; the owner's remaster by `unit_portrait_*` tags | **queued** (owner) | [hd-art-production](../development/hd-art-production.md) §Phase 4; [Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster) §3 |
| The in-match chrome is not substituted: the match UI is exact nearest `×S`; the hybrid bank applies only to menus/dialogs (owner review 2026-12-01) | a deliberate decision, **queued** for a future review | [Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster) §3 |
| Bloom (soft glow of the factory lights) | the design is ready, the implementation is **not started**; the §7 forks were decided by the owner 2026-12-05 → **queued** (see §5) | [bloom-design](../development/bloom-design.md) §7 |
| AI experiments: sprites — **xBRZ 1.8** (decision after the sweep), the portrait AI experiment **rejected**, the UI hybrid — large AI + small xBRZ | accepted/rejected, recorded | [hd-art-production](../development/hd-art-production.md) §Phase 4; [ai-experiment-upscayl](../development/ai-experiment-upscayl.md) |
| Tiles: `xbrz-locked` in the bank accepted; the AI map experiment (sheets → Real-ESRGAN anime) — an open decision | **owner decision** | [hd-art-production](../development/hd-art-production.md) §Phase 2 |
| GPU recolor (`IndexPaletteLut` is on CPU now) and the raw GPU backend (wgpu/glow) | **open**: separate phases after R7 | [Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster) §2 |
| Live checks of 150 % DPI and 4K | **open** ("not verified, risk") | [PLAN](../PLAN.md) §1.4.2 |
| Sound panning (`GetPanning`) is not modeled | **open** (minor) | [visual-1to1-status](visual-1to1-status.md) §"Differences and limitations", [CHANGELOG](../../CHANGELOG.md) [Unreleased] |

---

## 4. Release / distribution

**Done (stages 4–5):** the NSIS Windows installer (`build-installer.ps1`, gate G3);
Linux tar.xz + AppImage (`build-distro.sh`, `gate-g4.sh`); the pipeline
`.github/workflows/release.yml` (`inventory → windows/linux → publish`, gates
G1/G3/G4/G5.1/G5.2). Sources: [distro-installers](../development/distro-installers.md)
§F, [release-checklist](../development/release-checklist.md) §0.1.28a,
[Dev-Release](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Release).

**Remaining before the 0.1.28a release** (checklist [release-checklist](../development/release-checklist.md) §0.1.28a):

- the versions are synchronized and `CHANGELOG [0.1.28a]` is ready — the rest is
  per the procedure: a green regression (`ci.yml` + `ci.sh` stages 1–4) on the tag
  commit, the oracles untouched, a clean tree (G5.2), the annotated tag `v0.1.28a`,
  all jobs green, the release published (`prerelease`) with the G1/G3/G4/G5.1
  evidence;
- **the signature is not included** — a TODO stub (owner decision D4); until then
  the release is published unsigned, integrity is `SHA256SUMS`;
- known manual actions at a future bump: the duplicate version constants
  (`stage.ps1`, `test-g3.ps1`, the image tag in `build-linux-distro.ps1`).

**Blockers before the release:** the QA-SOAK-CLOSE-HANG defect (owner decision:
the release is blocked by the **defect**, not by a long test — [test-optimization](../../qa/plans/test-optimization.md)
§6.4) and the run-close criterion: no open BLOCKERs, IMPORTANTs fixed or accepted
into the backlog ([qa-backlog](../../qa/plans/qa-backlog.md) §"Run-close criterion").

---

## 5. Pending owner decisions (summary)

### 5.1 Decided 2026-12-05 → "queued"

- bloom **on by default**; the emissive set **fire + turquoise**;
  **explosions/shots** join bloom; **fuel glow** — [bloom-design](../development/bloom-design.md) §7;
- **F1 focus** (center/select the enemy) and **selection focus at the end of the
  turn** — owner decision 2026-12-05 (catalog [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5).

### 5.2 Awaiting the owner's decision

| Question | Where |
|---|---|
| The fork on candidate #8 (the turn-close hang): (1) do not freeze foreign particles — the Analyst's recommendation; (2) mirror the particle gate in the predicate (a deviation from the "salvo in one turn"); (3) restrict reactions to the own team | [turn24-attack-hang](turn24-attack-hang.md) §3.3 |
| Whether to apply the C++ AI-turn window clamp `max(endturn, 45)` (now `endturn=0` = no window, the AI turn up to 12,000 ticks) | [ai-port-status](ai-port-status.md) "2026-12-03" |
| Migrating the built-in `AiPlayer` to the command channel (the recommendation "(a) + the light part of (c)" is done; the full migration — only by triggers) | [ai-plugin-design](../architecture/ai-plugin-design.md) §9.0 item 5, §9.5 |
| The UI path for driver selection in the menu: the `builtin ⇄ scripted ⇄ bt-tree` cycle, `llm.*` registration (badge/provider/model) | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.2–7.3 |
| Nightly-runner (self-hosted 8+ cores with data vs `ubuntu-latest`); the CI threshold "≤8 min/2 vCPU vs ≤10 min/4 vCPU"; the M1–M5 thresholds for bt-grids; the fate of `baseline_vs_builtin`/`strategy_matrix` | [test-optimization](../../qa/plans/test-optimization.md) §8 |
| Release signature (D4): a TODO stub for now, the release is published unsigned | [distro-installers](../development/distro-installers.md) §E/F |
| The AI tile experiment (sheets → Real-ESRGAN anime → acceptance → freeze) | [hd-art-production](../development/hd-art-production.md) §Phase 2 |
| A manual "human ↔ LLM to victory/defeat" run on a real provider (an endpoint/key is needed; the gates run on mock) | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.3 |
| Bit-for-bit AI determinism: per [PLAN](../PLAN.md) §1.2.1 "the same strategy, a different seed path" is recorded; in [ai-port-status](ai-port-status.md) "Open questions" it is marked open — to be consolidated in one place | [PLAN](../PLAN.md), [ai-port-status](ai-port-status.md) |
| The coast/splash repro from the owner (planet, unit type, cell/target) | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §1.6/§3.4 |

---

## 6. Summary table

| Problem | Status | Where recorded |
|---|---|---|
| Disabled factories consume RAW | open | [qa-backlog](../../qa/plans/qa-backlog.md) §1 |
| A unit does not walk its route at the end of the turn | needs repro | [qa-backlog](../../qa/plans/qa-backlog.md) §2 |
| Shift+click does not plot the route | needs repro | [qa-backlog](../../qa/plans/qa-backlog.md) §2 |
| QA-SOAK-CLOSE-HANG (builtin end-turn) | open (blocker) | [qa-backlog](../../qa/plans/qa-backlog.md) §2/§5, [turn24-attack-hang](turn24-attack-hang.md) §3.3 |
| Survey-scout circles | open | [qa-backlog](../../qa/plans/qa-backlog.md) §3 |
| Coast: tanks on the coast | needs repro | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §1.5 |
| Splash: MissileCrawler area damage | needs repro | [mechanics-coast-shot-splash](mechanics-coast-shot-splash.md) §3.3 |
| `combat-tb.qa` GameOver | open (pre-existing) | [golden-triage](../../qa/plans/golden-triage.md) "2026-12-05" |
| `victory.qa` (defeat by worth) | open (pre-existing) | [golden-triage](../../qa/plans/golden-triage.md) "2026-12-05" |
| `production.qa` hint (turn 11) | open (pre-existing) | [golden-triage](../../qa/plans/golden-triage.md) "2026-12-05" |
| Turn 24: turns are not handed over / ATTACKING without a shot | open, owner decision on the fork | [turn24-attack-hang](turn24-attack-hang.md) §3 |
| The site stays when the builder dies; the factory frame without raw | open (the fixes described) | [tape-factory-anims](tape-factory-anims.md) §0 |
| F1 — focus on the spotted enemy | queued (decided 2026-12-05) | [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5 |
| F5–F8 / Alt+F5–F8 — screen positions | open | [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5 |
| Arrows — map scroll | open | [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5 |
| Shift+Done — resuming delayed attacks | open | [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5 |
| Demo/debug keys and the debug mode | open | [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5 |
| Minimap: pan by held LMB | needs repro | [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5 (click-centering done: [visual-1to1-status](visual-1to1-status.md) §49.3) |
| `TransporterMap` in the ferry | open (deliberate) | [ai-port-status](ai-port-status.md) A.6 |
| Full `EvaluateAssault`, `CopyTargets`, `TaskSupportAttack` | open (deliberate) | [ai-port-status](ai-port-status.md) A.4 |
| P7 site marking (`FindSiteForRadar`/`FindDefenseSite`/connectors) | open (deliberate) | [ai-port-status](ai-port-status.md) A.3 |
| C++ spiral search vs Chebyshev rings | open (deliberate) | [ai-port-status](ai-port-status.md) A.6 |
| The drivers' pre-deploy hook / `ChooseInitialUpgrades` for external drivers | open (a separate task) | [ai-plugin-design](../architecture/ai-plugin-design.md) §4.1, [ai-port-status](ai-port-status.md) "2026-12-03" |
| The C++ AI-turn window clamp `max(endturn,45)` | owner decision | [ai-port-status](ai-port-status.md) "2026-12-03" |
| Campaign/missions, save/load UI, P2P/host UI, spectator | open | [qa-backlog](../../qa/plans/qa-backlog.md) §4, [PLAN](../PLAN.md) §8 |
| Phase 3: the full AI chrome | open | [hd-art-production](../development/hd-art-production.md) |
| Phase 4: icons by hand | open | [hd-art-production](../development/hd-art-production.md) |
| Phase 5: font polish | open (identity ready) | [hd-art-production](../development/hd-art-production.md) |
| Portraits: the client substitution, the owner's remaster by tags | queued (owner) | [Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster) §3 |
| The in-match chrome is not substituted (hybrid — menus only) | queued (deliberate) | [Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster) §3 |
| Bloom: implementation (default on, fire+turquoise, explosions/shots, fuel) | queued (decided 2026-12-05) | [bloom-design](../development/bloom-design.md) §7 |
| Selection focus at the end of the turn | queued (decided 2026-12-05) | owner decision 2026-12-05 |
| AI experiments: xBRZ sprites, portraits rejected, UI hybrid | decided (recorded) | [hd-art-production](../development/hd-art-production.md), [ai-experiment-upscayl](../development/ai-experiment-upscayl.md) |
| The AI tile experiment (Real-ESRGAN anime) | owner decision | [hd-art-production](../development/hd-art-production.md) §Phase 2 |
| GPU recolor / GPU backend (after R7) | open (plan) | [Dev-Remaster](https://github.com/MonadTeq/max-beyond-horizon/wiki/Dev-Remaster) §2 |
| 150 % DPI / 4K — live checks | open (risk) | [PLAN](../PLAN.md) §1.4.2 |
| Sound panning (`GetPanning`) | open (minor) | [visual-1to1-status](visual-1to1-status.md), [CHANGELOG](../../CHANGELOG.md) [Unreleased] |
| Release 0.1.28a: tag/run/publish | open (the procedure is ready) | [release-checklist](../development/release-checklist.md) §0.1.28a |
| Release signature (D4) | owner decision | [distro-installers](../development/distro-installers.md) §E |
| The UI path for BT/LLM driver selection | owner decision | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.2–7.3 |
| Nightly-runner / CI threshold / M1–M5 / historical grids | owner decision | [test-optimization](../../qa/plans/test-optimization.md) §8 |
| Migrating `AiPlayer` to the command channel | owner decision (postponed by triggers) | [ai-plugin-design](../architecture/ai-plugin-design.md) §9.5 |
| A manual human↔LLM run on a real provider | open (needs an endpoint/key) | [ai-plugin-design](../architecture/ai-plugin-design.md) §7.3 |
