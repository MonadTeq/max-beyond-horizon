# FLC reference vectors (C++ reference of the decoder)

Generator of reference pixels and frame hashes for `game-client/crates/max_assets/src/flic.rs`.

## Why

The canon is the C++ port `origins/max-cpp-port/src/flicsmgr.cpp` (frame loading
`Flicsmgr_load_frame`, dispatcher `flicsmgr_decode_frame`, decoders
`flicsmgr_decode_{color,byte_run,delta_flc}`) and `game_manager.cpp`
(`GameManager_MenuCreateFlic` creates the 128×128 buffer `GameManager_Flic.sw`
and passes it to `flicsmgr_construct`; `GameManager_AdvanceFlic` pages frames at
15 FPS).

`main.cpp` — a self-contained copy of these functions: no SDL, no resource
manager, a `width × height` buffer with `full = width` (like the `sw` window).
So the reference can be regenerated with a single command, without building the
port.

## Build and run

```bash
docker run --rm -v "D:/dev/max-port-debug:/src" \
  -w /src/game-client/tools/flic_vectors rust:1.94.0-bookworm \
  bash -c "g++ -O2 -std=c++17 -Wall -Wextra -Werror main.cpp -o gen && \
           ./gen /src/origins/max-original > vectors.txt"
```

Without arguments after the directory, all `*.FLC` in it are decoded; you can
pass specific names (`./gen ../../../origins/max-original AGT.FLC`).

## `vectors.txt` format (v1)

```
# lines starting with '#' are comments
vector <file> <frame> <width> <height> <hex pixels, width*height*2 chars>
digests <file> <frames> <fnv1a-32 of frame 0> <fnv1a-32 of frame 1> …
files <number of files> <total frames>
```

* `vector` — 6 full frames: `AGT.FLC` frames 0/1/29 (BRUN, first and last
  delta), `AA_ISO.FLC` 0 (a static resource, 35 of those), `COMMTWR.FLC` 0,
  `SAVELOAD.FLC` 0 (128×256 — the only FLC of another size);
* `digests` — one line per each of the 71 FLC resources of MAX.RES: FNV-1a-32
  (`h = 2166136261; h ^= b; h *= 16777619`, overflow modulo 2³²) over the
  pixels of every frame. This covers **all 1115 frames**, not just the first.

## Checking in Rust

`game-client/crates/max_assets/tests/flic_vectors.rs`:

* `vectors_match_cpp_flicsmgr_for_every_frame` — the pixels of the selected
  frames bit-for-bit and the FNV-1a of every frame of every file (through
  `FlicPlayer`, i.e. the same incremental path as C++), plus a from-scratch
  `decode_frame` cross-check;
* `vectors_cover_every_flc_resource_referenced_by_max_res` — the file set in
  the reference matches the 71 `flc-ref` entries of `MAX.RES`.

```bash
cd game-client
cargo test -p max_assets --test flic_vectors
```

## Regeneration

If you changed `main.cpp` (new vectors/frames) — rebuild with the command above
and commit `vectors.txt` together with the code. `cargo test -p max_assets`
must stay green; a mismatch means the Rust decoder no longer matches C++.
