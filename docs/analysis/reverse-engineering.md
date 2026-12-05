# Analysis: reverse engineering of the original (index)

Reverse engineering of the original `MAXRUN.EXE` (DOS/4GW, Watcom) is carried
out in the `origins/max-original-dasm/` directory as a supporting line: the primary
source of truth for the port is the C++ code in `origins/max-cpp-port/`; RE is used
for verification and for the gaps.

## Key established facts

- Format: MZ + DOS/32A v9.1.2 (bound) + LE; objects are 1-based (#1 code 0x10000,
  #2 ISR COM2, #3 data 0x150000).
- Static game entry: **0x10C704**; runtime (under DOSBox-X): obj#1 at base
  0x170010, entry **0x26C714** (`runtime = static + 0x160010`), main() = 0x20884E.
- Mapping to C++: 18,372 lines of the binary, 2,583 mapped to C++ files.
- Function catalog (radare2 + LE fixups): 6,857 functions, 159 with C++ names.

## Artifacts

| What | Where |
|---|---|
| Flat image, strings, function catalog | `origins/max-original-dasm/{maxrun.flat,01-strings.txt,string-matches.csv,functions-named.csv}` |
| Formats (RES/WRL/sprites/sound) | `origins/max-original-dasm/formats/*.md` + reference parsers in `tools/` |
| Dynamic analysis (DOSBox-X) | `origins/max-original-dasm/tools/dosbox/*.md` |
| Code findings (structures/enums) | `origins/max-original-dasm/findings-order-state-cargo.md` (R2: `UnitInfo.state`=0x3E, states 0x0A/0x15 are unused; R4: `Cargo` layout 6×int16, `power`/`life` are the complex balance deltas) |
| Tools and procedures | `origins/max-original-dasm/TOOLS.md`, `README.md` |

Details are in the referenced files; this document is only a map.
