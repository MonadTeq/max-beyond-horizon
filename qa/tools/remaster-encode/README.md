# remaster-encode — the build-time KTX2 encoder (R2, HD remaster)

The tool of the **R2** gate of the `docs/development/remaster-hd.md`
track: lossless sources → `.ktx2` (ETC1S + UASTC) + `remaster-manifest.json` in
`target/remaster/` (outside git). A standalone Cargo project with its own
`Cargo.lock`, **not part** of the `game-client` workspace and does not change the
game's prod code: it reads `origins/max-original/` through `max_assets`/`max_render`
(the same decoders as the client) and writes only into `target/`.

## Commands

```sh
cd qa/tools/remaster-encode

# 1. Lossless sources from real data: the GREEN_1.WRL tile (64×64 and ×4 256×256),
#    FRAMEPIC 640×480, a TANK frame → target/remaster-sources/*.png
cargo run --release -- sample

# 2. Encoding a source directory → target/remaster/*.ktx2 + remaster-manifest.json
cargo run --release -- encode

# 3. The same run with a determinism self-check (each file encoded twice)
cargo run --release -- encode --verify

# 4. The «two runs byte-for-byte» gate: two directories and diff
cargo run --release -- encode --out ../../../target/remaster-run1
cargo run --release -- encode --out ../../../target/remaster-run2
```

`--root` — the repository root (the directory with `origins/max-original/MAX.RES`);
without it, the search goes up from the current directory. `--sources`/`--out`
override the directories, `--primary etc1s|uastc` — the codec `assets[].path`
points to.

## Codec per tag (the art bank)

`encode::run_with(sources, out, &primary_for, verify)` — the same run, but
`assets[].path` is chosen **by tag** (`encode::run` is the special case with a
constant codec). The art bank needs this (`qa/tools/art-bank`,
`hd-art-production.md`): sprite index maps, shadow masks and font atlases are
encoded as UASTC, pictures (tiles/chrome/UI) — as ETC1S, all in one manifest.
Both codecs are still written for every tag; the manifest then has
`encoder.primary_codec = "mixed"`. Determinism is unaffected: the policy is a
pure function of the tag.

## Allowlisted gaps (the art bank)

`encode::run_planned(sources, out, &primary_for, &gap_for, verify)` additionally
accepts `gap_for(tag) -> Option<GapSpec>`: a tag for which the policy returned a
gap is **not encoded** (no `.ktx2`, no `assets[]`), and a `gaps[]` section is
written into the manifest:

```json
"gaps": [
  { "pattern": "unit_sprite_*_x2", "tags": 1530,
    "reason": "x2 index sprites not supplied: UASTC 4x4 block is lossy on the index channel at x2; fallback to x1 identity (0 bytes)" }
]
```

`encode::run_with` is the same run without gaps; the R1 loader ignores the
section, and the art-bank gate cross-checks it against the actually skipped
tags. An empty list is not serialized, so the manifest of a plain `encode`
stays byte-for-byte the same.

## Source format

A flat directory (no subdirectories), files are processed in name order — the
manifest does not depend on the directory enumeration order:

| file | meaning |
|---|---|
| `<tag>.png` | lossless PNG, `scale = 1` |
| `<tag>@4x.png` | the same, the source was made for presentation scale 4 |
| `<tag>_x<S>.png` | art bank: the tag **itself** ends with `_x<S>`, the scale is read from it, the tag is unchanged |
| `<tag>_<W>x<H>.rgba` | raw RGBA8 bytes (`W*H*4`), the sizes from the name |
| `<tag>@2x_<W>x<H>.rgba` | the same + scale |

The tag is the file name without `@<N>x` and `_<W>x<H>`; tags are unique
(otherwise — an error: one manifest tag corresponds to one asset).

## What `encode` does

1. For each source it encodes **both** codecs with the `ktx-rs` encoder (pure
   Rust, a port of Khronos KTX-Software / libktx, the version pinned `=4.4.4`):
   ETC1S (BasisLZ) and UASTC LDR 4×4 — the same parameters that were measured in
   R0: `quality_level = 128`, `uastc_flags = LEVEL_DEFAULT | FAVOR_UASTC_ERROR`.
2. Writes `<tag>.etc1s.ktx2` and `<tag>.uastc.ktx2` into `--out`.
3. Writes `remaster-manifest.json`: the R1 loader schema
   (`max_assets::remaster`) plus the R2 build fields.

Old `*.ktx2` in the output directory are removed before the run, so the
directory always matches the source directory.

## Determinism

The R2 gate — «two runs on one machine → byte-for-byte». Ensured as follows:

- `ktx-rs = "=4.4.4"`, `Cargo.lock` is committed (pinning of all transitive versions);
- all encoder parameters are constants in `src/encode.rs` (`QUALITY_LEVEL`,
  `UASTC_FLAGS`) and **`THREAD_COUNT = 1`**: the output does not depend on the
  scheduler;
- sources are walked in name order, the manifest is serialized from a
  `BTreeMap` (sorted keys), the JSON is written with a trailing newline;
- the SHA-256 of every `.ktx2` and of every source is written into the
  manifest, so comparing two runs requires no trust in the tool itself.

Check: `encode --verify` (double encoding in-process) and the diff of two
`--out` directories (the external gate check).

## Manifest

```json
{
  "version": 1,
  "encoder": {
    "tool": "remaster-encode",
    "tool_version": "0.1.0",
    "library": "ktx-rs",
    "library_version": "4.4.4",
    "thread_count": 1,
    "quality_level": 128,
    "uastc_flags": 10,
    "primary_codec": "etc1s"
  },
  "assets": {
    "terrain_tile": {
      "path": "terrain_tile.etc1s.ktx2",
      "scale": 1,
      "hash": "sha256:<hex>",
      "source": {
        "path": "terrain_tile.png",
        "width": 64,
        "height": 64,
        "sha256": "<hex>"
      },
      "variants": {
        "etc1s": {"path": "terrain_tile.etc1s.ktx2", "bytes": 1152, "sha256": "<hex>"},
        "uastc": {"path": "terrain_tile.uastc.ktx2", "bytes": 4288, "sha256": "<hex>"}
      }
    }
  }
}
```

- `assets[tag].path`/`hash`/`scale` — exactly what the R1 loader reads
  (`path` — the primary codec, `hash` in its `sha256:<hex>` convention);
- `source.sha256` — the hash of the source **file**: a changed source changes
  the entry;
- `variants` — both codecs with size and hash (R2);
- fields unknown to the R1 loader are ignored by it (`serde` without
  `deny_unknown_fields`), the compatibility is pinned by tests (`cargo test`).

## Tests

`cargo test` — module unit tests (`src/*.rs`) and the integration ones in
`tests/`: the manifest schema is parsed by the real
`max_assets::remaster::RemasterManifest`, the encoder gives the same bytes on a
repeated call, .ktx2 → RGBA8 through the stock runtime transcoder gives the
same pixels.
