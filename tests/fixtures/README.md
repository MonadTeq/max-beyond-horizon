# Synthetic test fixtures

The directory contains the **minimal** data the `game-client` tests lack. The full
game resources are deliberately not stored here: the real `MAX.RES`,
`COLOR.PAL`, `*.WRL`, `*.FLC`, `*.SPW`, `MAXINT.MVE` and the saves live only in
the local `origins/max-original/` directory (they are not in git — see
`origins/max-original/README.md`).

## `assets/PATCHES.RES`

A minimal synthetic `PATCHES.RES` archive (496 bytes, 2 entries):

- `SC_CUST1` — a mission descriptor of the `Custom` category (XOR-obfuscated
  JSON, as in the original);
- `SC_HOTS1` — a mission descriptor of the `Hot-seat` category.

There is nothing else in the archive. This is enough for
`max_assets::ResArchive`, `MissionRegistry` and the `max_app` asset loader to
open the archive as a real `PATCHES.RES`, without feeding the tests the full
798-KiB file from `origins/max-cpp-port/assets/` (the `origins/max-cpp-port` submodule is not
checked out in GitHub CI).

The tests that need **real** campaign descriptors (`SC_C0001`/`SC_C0009`) take
the copy `game-client/crates/max_assets/tests/data/PATCHES.RES` from the local
directory with the licensed data (it is not in git; see `mission_story.rs`,
`mission_map.rs`).

## Generation

```text
python tests/fixtures/generate_patches_res.py
```

The script is deterministic: it edits both the entry table and the XOR encoding
(`GENERIC_TABLE` from `max_assets/src/mission.rs`). Manual editing of the
binary is not supported — change the script and regenerate the file.

## Why not the full `PATCHES.RES`

The owner's rule (P0, the audit `qa/plans/test-quality-audit.md`): do
not add the full `PATCHES.RES` to git. Assets-as-a-test-subject are checked on
a minimal fixture; the real content (the MVE/FLC corpus) stays in `#[ignore]`
tests with an explicit reason and synthetic alternative coverage.

## Test policy

The fixtures are split into two classes:

- **Synthetic, tracked by git** (`assets/PATCHES.RES`, `*.bin`,
  `crater_3_surface.txt`, …). Their absence is a **failure**, not a «green»
  test: such a file must be in the checkout.
- **Real data that is not in git** (`origins/max-original/` and the derived copies:
  `save1_v70.cam`, `save2_v70.cam`, `CRATER_3.WRL`, `PATCHES.RES` in
  `game-client/crates/*/tests/data/`). On a clean checkout such a test is marked
  `#[cfg_attr(not(has_*), ignore = "...")]` and shows as `skipped` in JUnit;
  on a machine with the licensed copy it really runs. There is no silent
  «green» pass without the data.
