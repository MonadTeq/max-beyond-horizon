# QA save fixtures — the `qa/saves/` bank

V70 saves committed for the test suite, derived from the licensed original game data
(`origins/max-original/`, `origins/max-cpp-port/`). They are **test-only**: never
shipped, never loaded by a player build, never regenerated at build time. The bank
exists so that a regression in the save format, in the load normalizations or in the
simulation shows up as one reproducible state instead of a hand-driven play session
(`docs/qa/saves-fixtures-analysis.md` §3–4).

> **Licensing.** A port-generated V70 save embeds the licensed map/surface/resource
> bytes. The owner's decision is to keep these files in git **for tests only**; they
> are not distributed with the game and are not part of `game-assets/`.

## Ownership

| Part | Owner | Contract |
|---|---|---|
| Recipe (`recipes/<stem>.qa`) | QA | drives the match to the state, ends with `save_v70 --recipe <file>` |
| Manifest (`manifest.json`), the commands, the CI lock | Developer | schema v1, the digest definition, `check_saves_manifest.py`, `regenerate.sh` |

A file is produced **only** by its recipe. Manual byte edits are forbidden: the V70
object table is numbered in first-appearance order, so a shifted byte corrupts the
graph (`docs/qa/saves-fixtures-analysis.md` §3(c)).

## Determinism

A fixture must reproduce bit for bit on any machine with the licensed data:

* the toolchain is pinned — **Rust 1.94.0** (`rust-toolchain.toml`), the version the
  digests below were produced with;
* the match setup is part of the recipe: the world, the RNG seed and the play mode
  come from the setup screens (no wall clock, no `thread_rng`, HR-3.4);
* frames are counted, not timed: `tick`/`wait` advance the simulation by a fixed
  step, so the number of commands after the landing fixes the state;
* the recipe always ends with `save_v70 --recipe`, which writes the bytes, recomputes
  the state digest and pins it in the manifest.

## Layout

```
qa/saves/
├── README.md               this file
├── manifest.json           schema v1: the index of the bank
└── recipes/
    └── <stem>.qa           the recipe of <stem>.<ext> (the file name minus the extension)
```

The fixture files themselves (`*.dta`, `*.hot`, `*.cam`) also live directly in
`qa/saves/`. The CI lock ignores `README.md`, `manifest.json` and `recipes/`; every
other file in the directory must be declared in the manifest.

## Manifest schema v1

```json
{
  "schema": 1,
  "saves": [
    {
      "file": "sp-turn1.dta",
      "category": "custom",
      "producer": "qa_run save_v70 --recipe; Rust 1.94.0",
      "preconditions": "Single player, turn based, landed at (30, 22), turn 1",
      "snapshot_digest": "sha256:<64 lowercase hex>",
      "bound_tests": [
        "game-client/crates/max_app/tests/qa_saves.rs::fixture_sp_turn1"
      ]
    }
  ]
}
```

| Field | Type | Meaning |
|---|---|---|
| `schema` | integer | exactly `1`; a format change bumps it and the lock |
| `file` | string | file name in `qa/saves/`, no path components |
| `category` | enum | `custom`, `training`, `campaign`, `hot_seat`, `multiplayer`, `demo`, `scenario`, `multi_player_scenario` |
| `producer` | string | the command and toolchain that produced the file (the producer line) |
| `preconditions` | string | the state the recipe establishes before `save_v70 --recipe` |
| `snapshot_digest` | string | `sha256:` + 64 lowercase hex characters |
| `bound_tests` | array | `"<repo-relative .rs path>::<test fn>"`, at least one |

### Category and extension

The category must agree with the extension (`saveload.cpp:1695-1739`):

| Category | Extension |
|---|---|
| `custom` | `.dta` |
| `training` | `.tra` |
| `campaign` | `.cam` |
| `hot_seat` | `.hot` |
| `multiplayer` | `.mlt` |
| `demo` | `.dmo` |
| `scenario` | `.sce` |
| `multi_player_scenario` | `.mps` |

`save_v70 --recipe` also checks the category **inside** the written file (the V70
header `save_game_type`) against the manifest entry, so a recipe that reaches the
wrong kind of match fails instead of writing a mislabeled fixture.

### `snapshot_digest`

The V70 file carries no checksum (`docs/qa/saves-fixtures-analysis.md` §2); the
manifest pins what the file **loads into**:

1. `SaveFile::parse` — the whole buffer, no trailing bytes;
2. `GameUniverse::from_save` — the state with the C++ load normalizations;
3. `StateRef::snapshot_bytes` — the canonical simulation bytes;
4. SHA-256 of those bytes, written as `sha256:<hex>`.

The same function (`max_app::qa::saves::file_facts`) computes the value in
`save_v70 --recipe`, in the manifest tests and in `regenerate.sh`. A format change,
a load-normalization change or a simulation drift moves the digest; the fixture file
bytes may stay identical while the digest changes (the digest covers the state, not
the file).

## The initial bank

The first bank (schema v1) covers the oracle categories the offline driver can
produce. Each fixture is the recipe contract (`recipes/<stem>.qa` →
`<stem>.<ext>`), the pinned state and the bound test in
`game-client/crates/max_app/tests/qa_saves.rs`.

| Fixture | Category | State | Test |
|---|---|---|---|
| `campaign1-turn5.cam` | campaign | mission 1 (`SC_C0001`), turn 5 | `fixture_campaign1_turn5` |
| `hs2-green-turn1.hot` | hot seat | two humans, round 1 on GREEN's turn | `fixture_hs2_green_turn1` |
| `hs2-turn2.hot` | hot seat | two humans, round 2 on RED's turn | `fixture_hs2_turn2` |
| `mlt-host-guest.mlt` | multiplayer | host+guest setup, two human teams, turn 1 | `fixture_mlt_host_guest` |
| `scenario1-start.sce` | scenario | `SAVE1.SCE`, turn 1, 195 units | `fixture_scenario1_start` |
| `training1-start.tra` | training | `SAVE1.TRA`, turn 1, 5 units | `fixture_training1_start` |
| `sp-turn1.dta` | custom | the three-unit loadout plus the starting base, turn 1 | `fixture_sp_turn1` |
| `sp-tb-turn2.dta` | custom | three teams, round 2 | `fixture_sp_tb_turn2` |
| `sp-build-site.dta` | custom | the Training Hall site is placed | `fixture_sp_build_site` |
| `sp-combat.dta` | custom | a missile hit, the explosion is playing | `fixture_sp_combat` |
| `sp-deficit.dta` | custom | the mine complex and the treasury drained | `fixture_sp_deficit` |
| `sp-research.dta` | custom | a powered Research Centre, turn 13 | `fixture_sp_research` |
| `sp-soak20.dta` | custom | twenty rounds with a live AI economy, turn 21 | `fixture_sp_soak20` |
| `sp-upgrade.dta` | custom | one committed armour upgrade | `fixture_sp_upgrade` |
| `sp-xfer.dta` | custom | five cargo units transferred, turn 4 | `fixture_sp_xfer` |

`scenario1-start.sce` and `training1-start.tra` are derived from the licensed
`SAVE1.SCE`/`SAVE1.TRA` by a `load`; the files themselves stay test-only.
`mlt-host-guest.mlt` is the one fixture whose category is stamped by a QA
command: the offline driver rejects a network `StartSession`, so `multiplayer
setup` rewrites only the mission category and the V70 header type of the
two-human setup the recipe played.

## Adding a fixture

1. Add the entry to `manifest.json` with a unique `file`, the matching `category`,
   a `producer` line, the `preconditions` text, a placeholder digest
   (`sha256:` + 64 zeros) and at least one `bound_tests` entry.
2. Write `recipes/<stem>.qa`: the exact player path to the state (copy the opening
   from an existing scenario) and the final line `save_v70 --recipe <file>`.
3. Bind the fixture: add a `#[test] fn fixture_<stem>()` to
   `game-client/crates/max_app/tests/qa_saves.rs` that calls
   `load_fixture("<file>")` and asserts the declared preconditions (mission,
   turn, teams, unit composition). The lock requires every bound test to
   mention the file name and exist.
4. Run the recipe:

   ```sh
   cd game-client
   cargo run -q -p max_app --no-default-features --example qa_run -- \
       ../qa/saves/recipes/<stem>.qa ../qa/out/saves-<stem>
   ```

   The command writes `qa/saves/<file>` and pins the digest in the manifest.
5. Review the manifest diff (the digest is the only field that changes), commit the
   file, the recipe, the manifest entry and the test together.

## Regenerating and checking the bank

Every recipe is re-run and every digest is compared with the committed one:

```sh
# Linux/macOS/Git Bash (also the CI/Docker form)
bash cicd/scripts/regenerate.sh

# Windows
powershell -ExecutionPolicy Bypass -File cicd/scripts/regenerate.ps1
```

The script copies the committed manifest to a temporary baseline, runs
`save_v70 --recipe` for every entry (the command rewrites the manifest), then
compares the recomputed digests with the baseline. Exit code `0` — every recipe
converged; `1` — a digest moved, a file is missing, the recipe failed or the bank is
incomplete (a `mismatch` table is printed). A moved digest is a deliberate
re-pin: review the state change against the oracle, commit the new file and the new
digest together (HR-3.2).

Requirements: the licensed `origins/max-original/` data (`MAX.RES`, `COLOR.PAL`,
`.WRL`) and `PATCHES.RES` (the `bin/linux-server-template/` or
`origins/max-cpp-port/assets/` fallback). A clean checkout **with** the data is the
supported environment; without it the script reports the missing data and exits `1`.

The structural lock needs no data and runs in stage 0 of CI:

```sh
python cicd/scripts/check_saves_manifest.py
python cicd/scripts/check_saves_manifest.py --self-test
```

It validates the schema, the category/extension pairs, the digest format, the unique
file names, that every file in `qa/saves/` is declared, that every `bound_tests`
entry exists as a `#[test]`/`#[tokio::test]` function, and that a test which names a
fixture is bound to it (and vice versa).

## Size

A V70 save of a landed match is about 90–250 KB. The initial bank is **10–15
fixtures** (roughly 2–3 MB in git), which is small enough that **git LFS is not
needed** — the files are plain blobs and diff as binary noise only when a digest is
re-pinned.

**Limit of the bank:** keep it at 15–20 fixtures and under ~5 MB. Past that the bank
stops being reviewable in a pull request; the next step is an owner decision between
a smaller curated set and a generated-on-demand bank, not silently growing the
directory.
