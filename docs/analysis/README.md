# Analysis

Analysis materials: reverse engineering of the original, visual and behavior
verification against the C++ port.

| Document | Contents |
|---|---|
| [visual-1to1-status.md](visual-1to1-status.md) | 1:1 visual parity status: resource formats (WRL, simple/big image, sprites, cursors), window layout, plans A–F, risks |
| [reverse-engineering.md](reverse-engineering.md) | An index of the RE artifacts in `origins/max-original-dasm/` |
| [mechanics-coast-shot-splash.md](mechanics-coast-shot-splash.md) | A spec for the Developer: coast (`SURFACE_TYPE_COAST`), speed per shot (`UpdateInfoDisplay`), splash (`ATTRIB_ATTACK_RADIUS`) — oracle rules and port status |

## Where the RE materials live

The main disassembly artifacts are in `origins/max-original-dasm/`:
- `TOOLS.md` — tools and procedures;
- `tools/dosbox/entry-strategy.md`, `runtime-placement.md` — dynamic analysis (entry 0x26C714 etc.);
- `functions-named.csv` — a catalog of functions with C++ names;
- `formats/*.md` — format specifications (RES, WRL, SPW/sprites);
- reference Python parsers in `tools/`.
