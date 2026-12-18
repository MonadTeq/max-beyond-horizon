# AI-vs-AI GUI visual inspection — 2026-12-18

- **Role:** User (DeepSeek v4 Flash; visual inspection only, no code changes).
- **Artifacts:** [frames](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/) (43 PNG, 640×480) and [bases](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/) (86 PNG crops).
- **Coverage:** all 43 GUI frames — 22 state frames (`t001`, `t005`, …, `t100`, `t101-end`) and 21 key-event frames — plus 32 base crops sampled across early, middle and late turns for RED and GREEN.
- **Reference:** the all-AI setup in [docs/qa/ai-vs-ai-gui-2026-12-18.md](ai-vs-ai-gui-2026-12-18.md); The Cooler, no fog, turn 1 → 101.

## Verdict

The map render is stable across the run. I did not find missing terrain tiles, transparent holes, torn sprite edges, palette corruption, fog-of-war remnants or misplaced team colors. The visible problems are concentrated in the HUD (empty content, one hint-label layout collision) and in the way the base crops were framed.

## 1. GUI / HUD findings

### F-01 — Left HUD portrait and statistics panels are empty black for the whole run

- **Frames:** all 43; representative: [t001](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t001.png), [t020](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t020.png), [t050](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t050.png), [t100](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t100.png), [t101-end](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t101-end.png).
- **What I see:** the large portrait rectangle under `FILES`/`PREFERENCES` (about 128×128) is solid black, and the statistics panel immediately below it (about 153×48) is an empty dark box. No unit portrait, unit name, hits, ammo, speed, order or cargo text appears in any frame. The lower toggle group (`SURVEY`, `HITS`, `SCAN`, `STATUS`, `AMMO`, `GRID`, `COLORS`, `RANGE`, `NAMES`) stays in its dim/off look, and the bottom unit-name strip is empty.
- **Notes:** the frames show no selected-unit state, so this may be the intended empty HUD of an all-AI match. It is still a conspicuous visual state: the rest of the HUD acts like a live human HUD (`End Turn` is red/active, the turn banner speaks to a player), while the two left panels stay black for all 101 turns.
- **Status:** visual defect pending owner confirmation of the intended no-selection state.

### F-02 — 1×1 construction-hint text overflows its highlighted tile

- **Frames:** [t017-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t017-event.png), [t030-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t030-event.png).
- **What I see:** the green `New Artillery available.` label is drawn on a 1×1 hazard-striped site tile. The word `Artillery` is wider than the tile, so it runs across the right yellow/black frame and slightly beyond the tile. In `t030-event`, `New Missile Launcher available.` is also wider than its 1×1 tile: `Launcher` and `available` sit on top of the left and right border stripes, and the text touches the neighbouring grey structure at the right. The labels remain readable, but the tile frame and the preview structure underneath are visually broken by the text overflow. The hint colour is pure bright green, the same hue as the GREEN team's marker and accents, even on RED construction sites; in this RED/GREEN match that colour choice is easy to misread as a GREEN object.
- **Status:** clear visual defect (minor; HUD layout).

### F-03 — Turn banner is translucent over structures and terrain

- **Frames:** [t085](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t085.png), [t095](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t095.png), [t101-end](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t101-end.png); also [t009-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t009-event.png), [t061-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t061-event.png).
- **What I see:** the dark `Begin turn N.` strip at the top-left of the map window is semi-transparent. When a base is under it, the snow texture and the roof/radiator/beige walls of the building remain visible through the strip. In `t095` and `t101-end` the text is drawn directly over a dark plant roof; in `t009-event` it is drawn over a black crater/debris patch. The lettering stays legible, but the background behind it changes from pixel to pixel, so the banner loses clean separation from the sprites.
- **Status:** likely intentional HUD transparency; noted as a minor legibility issue.

### F-04 — Timer reads `00:45` on every frame

- **Frames:** all state and event frames, from [t001](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t001.png) through [t101-end](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t101-end.png).
- **What I see:** the top-right clock never changes. The turn counter advances from `1` to `101`, but the timer is `00:45` in every frame. No countdown is visible at any snapshot.
- **Status:** expected if the value is the fixed turn-time setting for an all-AI turn-based match; no visible defect confirmed.

### F-05 — The HUD is RED-oriented in an all-AI match

- **Frames:** RED `A new … available` messages appear in [t008-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t008-event.png), [t015-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t015-event.png), [t017-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t017-event.png), [t019-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t019-event.png), [t030-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t030-event.png), [t042-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t042-event.png), [t066-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t066-event.png), [t080-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t080-event.png), [t091-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t091-event.png). The equivalent GREEN-build event frames — [t012-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t012-event.png), [t013-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t013-event.png), [t016-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t016-event.png), [t021-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t021-event.png), [t039-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t039-event.png), [t061-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t061-event.png) — show only the turn line.
- **What I see:** all build announcements speak for RED; GREEN’s construction events produce no “available” message. The HUD still shows the `End Turn` button and the `Begin turn N.` message for the local/reference team even though both slots are AI.
- **Status:** expected local-match HUD; noted because it makes the all-AI observation one-sided, not a rendering failure.

## 2. Sprites / render findings

### F-06 — Large brown, noisy terrain patches near the GREEN base

- **Frame:** [t061-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t061-event.png) (strongest); smaller brown smears are visible in [t015-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t015-event.png), [t016-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t016-event.png) and [t039-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t039-event.png).
- **What I see:** in `t061-event`, large clusters of dark brown/black curving strokes cover the snow on the left half of the map window, around and above the newly built dome structure. The clusters span several cells, have jagged, broken edges, and do not follow tile boundaries. They look markedly noisier than the surrounding snow and than the small black wreck/crater sprites in `t004-event`–`t009-event`. I cannot tell from the images whether this is intended terrain/resource/track art or a corrupted overlay.
- **Status:** uncertain; needs confirmation against the map’s intended resource/terrain decals.

### F-07 — Vehicle sprites drawn over each other in a diagonal column

- **Frames:** [t013-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t013-event.png) (top centre), [t016-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t016-event.png) (top centre), [t039-event](../../qa/out/ai-vs-ai-gui-2026-12-18/frames/t039-event.png) (left edge).
- **What I see:** two brown vehicle sprites are drawn one behind the other so their hulls and shadows merge into one elongated shape; the lower vehicle’s body covers part of the upper vehicle. In `t039-event` two green vehicles at the left edge overlap in the same way. The individual units are not cleanly separable at 1:1, though their team-colour marks are visible.
- **Status:** uncertain — this may be normal sprite overlap when units occupy adjacent cells. No missing sprite or transparent hole was found.

### Not visual defects

- Dark wreck/crater sprites in `t004-event`, `t005-event`, `t006-event`, `t008-event`, `t009-event` look noisy by design; they are localised 1-cell aftermath art, not terrain corruption.
- Buildings and units cut off at the 448×448 map-window edges (`t013-event` top, `t039-event`/`t045` bottom, `t075`/`t085`/`t095`/`t101-end` top-left) are normal viewport clipping.
- The minimap is drawn correctly: RED/GREEN team dots and the red camera frame move with the camera; no fog darkening appears under `nofow`.
- No missing map tiles, black map squares, sprite transparency holes, or broken team-colour tinting were seen.

## 3. Bases findings

### F-08 — Base crops are clipped, mostly empty and contain HUD fragments

- **Examples:** [t020-red](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t020-red.png), [t025-red](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t025-red.png), [t045-red](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t045-red.png), [t070-green](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t070-green.png), [t090-green](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t090-green.png), [t101-end-red](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t101-end-red.png), [t101-end-green](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t101-end-green.png).
- **What I see:** many “base” crops show mostly empty snow or water. The main base complex is represented only by fragments at the top, left, right or bottom edges:
  - `t020-red` has the base reduced to a small piece at the top edge under the message banner; most of the 448×448 crop is empty.
  - `t025-red` shows one highlighted isolated structure near the centre and a base fragment at the top; the rest is empty terrain.
  - `t045-red` shows the yellow-hand refinery clipped by the top edge, one plant in the centre, and large empty coast.
  - `t070-green` and `t090-green` show building fragments at the left and bottom-right edges with a large empty snow field between them.
  - `t101-end-red`/`t101-end-green` likewise show only partial complexes. The crop sizes vary (384×256, 384×320, 448×320, 448×448), so the crops are not comparable one-to-one.
- **HUD intrusions:** the crops include screen-space HUD pieces: the `Begin turn N.` banner (`t020-red`, `t025-red`, `t060-green`), bottom edges of the top turn/timer button row (`t030-green`, `t060-green`, `t101-end-green`), and the coordinate strip at the bottom. They cut into the base view and are not part of the base.
- **Clipped hint labels:** [t066-event-red](../../qa/out/ai-vs-ai-gui-2026-12-18/bases/t066-event-red.png) cuts the green `New Air Units Plant available` label at the right crop edge, leaving only `New Air Units avail…` visible.
- **Status:** clear artifact-level defect (base-crop framing), not an in-game render bug. The framing was already disclosed in the QA report; the visual effect is that these crops do not work as base portraits.

## 4. Total

- **Visual findings listed: 8** (F-01–F-08).
- **Clear visual defects: 3** — F-01 empty black HUD panels, F-02 construction-hint text overflow, F-08 base-crop framing/clipping.
- **Likely intentional or expected: 3** — F-03 translucent turn banner, F-04 fixed `00:45` timer, F-05 RED-oriented HUD messages.
- **Uncertain, needs confirmation: 2** — F-06 large brown terrain patches, F-07 overlapping vehicle sprites.

No severe in-game render failure (missing tiles, broken sprites, fog leaks, palette corruption, HUD/sprite z-order breaks) was seen in the 43 GUI frames.
