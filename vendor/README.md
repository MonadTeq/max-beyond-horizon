# max-brh-vendor — vendoring of third-party libraries

The directory of git submodules and local forks for third-party infrastructure
libraries (outside cargo/crates.io), so that the build is reproducible and does
not depend on the network at build time.

## SDL3

| Aspect | Value |
|---|---|
| Submodule | `SDL/` → `https://github.com/MonadTeq/mtq-sdl.git` (an SDL fork) |
| Version | **SDL 3.5.0** (commit `c8da179`, branch `main`; the patch — «Fixed error: variable 'vkCreateSamplerYcbcrConversionKHR' set but not used») |
| Fork crate | `sdl3-src-fork/` (name `sdl3-src`, version `=3.4.20` for compatibility with `sdl3-sys`; `SOURCE_DIR` points at the submodule) |
| Mechanism | `[patch.crates-io] sdl3-src = { path = "../max-brh-vendor/sdl3-src-fork" }` in `max-brh/Cargo.toml`; the fork sets `SOURCE_DIR` = `../SDL` |

Used by the Rust client (`max-brh`) through `sdl3` → `sdl3-sys` → `sdl3-src`
(the `sdl-from-source` feature, default). The fork changes a single thing: the
`SOURCE_DIR` constant — instead of «the SDL source inside the unpacked crate»
it points at the `max-brh-vendor/SDL` submodule. The SDL sources themselves are
**not** copied into the fork.

## The `sdl3` crate

| Aspect | Value |
|---|---|
| Fork crate | `sdl3-fork/` (name `sdl3`, version `0.22.1` — upstream crates.io) |
| Why | `ScaleMode::PixelArt` (`SDL_SCALEMODE_PIXELART`, SDL ≥ 3.4) for the HD presentation; 0.22.1 has no such variant |
| Change | `src/sdl3/render.rs`: the enum variant + the `From`/`TryFrom` branches — the only diff; the rest is a copy of the package |
| Mechanism | `[patch.crates-io] sdl3 = { path = "../max-brh-vendor/sdl3-fork" }` in `max-brh/Cargo.toml` |
| Package version | equal to upstream (`0.22.1`), otherwise `[patch.crates-io]` will not satisfy `sdl3 = "0.22"` |
| Details / diff | `sdl3-fork/FORK.md` |

The runtime guard lives in the client, not in the fork:
`SdlWindow::present_canvas` checks the linked SDL version (`SDL_GetVersion`) and
on `SDL < 3.4` falls back to `Nearest` with one log line.

## Version divergence (conscious)

- **Rust client:** SDL **3.5.0** (the `MonadTeq/mtq-sdl` fork, the submodule).
- **C++ oracle (`max-cpp-port`):** SDL **3.4.18** (the tarball + md5 in
  `max-cpp-port/dependencies/`).

The divergence is conscious: each side passes its own CRC/behavioral gates
independently. If a bug depending on the SDL version appears in the future —
look here. Version synchronization is a separate task when needed.

## SDL update order

1. `git -C max-brh-vendor/SDL fetch` and `git checkout <new-commit>`.
2. Update the `REVISION*` constants in `sdl3-src-fork/src/lib.rs`.
3. Keep the `sdl3-src-fork/Cargo.toml` version equal to the `sdl3-sys`
   constraint (now `=3.4.20`) — that is the crate version for
   `[patch.crates-io]`, not the SDL version.
4. Check `cargo tree -p sdl3-src` (it must point at the fork) and the
   `cargo build` with `sdl-from-source`.
5. When updating the `sdl3` crate: unpack the new version into `sdl3-fork/`,
   re-apply the `ScaleMode::PixelArt` patch (or delete the fork if the variant
   appeared upstream), sync the `sdl3-fork/Cargo.toml` version with the
   `max_render` requirement, check `cargo tree -p max_render -i sdl3`.
