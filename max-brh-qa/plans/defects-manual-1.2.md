# The 1.2 manual-run defect log (SP against the AI)

Date: 2026-11-24. Mode: single-player against the AI.

| # | Defect | Symptom (HOW IT SHOULD BE → what it is now) | Area |
|---|---|---|---|
| 1 | Planes "crawl" | ✅ fixed `a5979ab` | — |
| 2 | The surveyor auto-recon | ✅ fixed `a5979ab` | — |
| 3 | Planes do not spend speed | ✅ fixed `a5979ab` | — |
| 4 | The complex resource accounting | **the connected mines' capacity MUST count** toward the total raw storage → it currently does not | complex/cargo |
| 5 | The complex resource distribution | **the allocation MUST run across the whole complex** → it currently does not | alloc |
| 6 | The end-of-turn auto-allocation | on a power shortage with unpowered sources present — an attempt to redistribute fuel by cutting the raw/gold mining | power/cargo |
| 7 | The grid (GRID) | **the border cells are covered by the game UI** → a unit can drive off the map; the grid must cover the whole playable area | render/map |

Status: #1–3 fixed; #4–7 handed to the Developer.
