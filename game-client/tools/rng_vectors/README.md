# RNG reference vectors (P1)

Generator of the reference vectors for `max_core::rng` (`game-client/crates/max_core/src/rng.rs`).

`main.cpp` contains a **self-contained copy** of the oracle algorithm:

- `SplitMix64` — from `XoshiroCpp.hpp` (`SplitMix64::operator()`);
- `Xoshiro128**` — from `XoshiroCpp.hpp`
  (`Xoshiro128StarStar(uint64_t seed)` and `operator()`);
- `Randomizer_Generate<T>` — from `origins/max-cpp-port/src/randomizer.hpp`
  (`static_cast<T>((static_cast<int64_t>(next) * value) >> 32)`).

`origins/max-cpp-port` itself is **not modified** and not built: the copy is
intentional, so that the generator depends only on `g++`.

## Build and run

The recommended way is Ubuntu 24.04 (as in the task description):

```bash
docker run --rm -v "D:/dev/max-port-debug:/src" \
  -w /src/game-client/tools/rng_vectors ubuntu:24.04 \
  bash -c "apt-get update -qq && apt-get install -y -qq g++ >/dev/null && \
           g++ -O2 -std=c++17 -Wall -Wextra main.cpp -o gen && ./gen > vectors.txt"
```

Locally (any Linux/macOS with `g++`):

```bash
g++ -O2 -std=c++17 -Wall -Wextra main.cpp -o gen && ./gen > vectors.txt
```

`vectors.txt` is committed and used by the Rust test through
`include_str!("../../../tools/rng_vectors/vectors.txt")`.

## `vectors.txt` format (v1)

Lines starting with `#` are comments. The rest is a stream of tokens separated
by spaces/newlines:

| Record | Value |
|---|---|
| `state <seed> <s0> <s1> <s2> <s3>` | the `[u32;4]` state right after `set_seed(seed)` |
| `next <seed> <count>` + `count` values | the `next_u32()` sequence |
| `gen_u16 <seed> <range> <count>` + `count` values | `Randomizer_Generate<uint16_t>(range)` |
| `gen_i32 <seed> <range> <count>` + `count` values | `Randomizer_Generate<int32_t>(range)` |
| `gen_u64 <seed> <range> <count>` + `count` values | `Randomizer_Generate<uint64_t>(range)` (the `size_t` branch) |
| `reseed <seed> <count=64>` + 64 values | 32 values after `set_seed(seed)` and another 32 after a repeated `set_seed(seed)` (the blocks must match) |

Lengths: `count = 1000` for all sequences; `range` = `101` (`u16`),
`1000` (`i32`), `8` (`u64`). Seeds:

```
0, 1, 2, 0xDEADBEEF, 1234567890, 0x0BADF00D, 0x12345678, 0xFFFFFFFF
```

The first five are set by DESIGN.md §7 (P1); the last three are deterministic
«random» seeds for extra coverage.

## What the Rust test checks

`rng::tests::matches_cpp_reference_vectors` parses `vectors.txt` and compares
**bit-for-bit**:

- the initial state for every seed (i.e. the SplitMix64 seeding);
- 8 × 1000 values of `next_u32()`;
- 8 × 1000 values of `generate<u16>(101)`, `generate<i32>(1000)`,
  `generate<u64>(8)`;
- 8 pairs of reseed blocks (`set_seed` idempotency).

Total: **32 000** values of four sequences + 512 reseed values + 32 state
words.

## Regeneration

If the format or the seed set changes, update `main.cpp` and the Rust parser in
`rng.rs` together, then regenerate `vectors.txt` with the command above and
make sure `cargo test` is green.
