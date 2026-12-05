# sdl3-fork — the vendor patch of the `sdl3` crate

A local fork of the Rust crate **`sdl3` 0.22.1** (crates.io, repository
`https://github.com/vhspace/sdl3-rs`) for the M.A.X. : Beyond Rust Horizon
client.

## Why

The remaster outputs the HD frame with the `SDL_SCALEMODE_PIXELART` filter (the
owner's 2026-11-28 decision, `max-brh-docs/development/scaling-quality.md`):
nearest sampling with improved pixel-art scaling — even blocks at a fractional
window scale `k`. The constant exists in SDL since 3.4 and in the `sdl3-sys`
0.7.3 binding, but the `sdl3` 0.22.1 wrapper does not expose it: `ScaleMode`
knows only `Nearest`/`Linear`.

## What is changed

### 1. `ScaleMode::PixelArt` — `src/sdl3/render.rs`

| Place | Change |
|---|---|
| `enum ScaleMode` | the `PixelArt = SDL_ScaleMode::PIXELART.0` variant added (the `// FORK:` comment) |
| `impl From<ScaleMode> for SDL_ScaleMode` | the `PixelArt -> PIXELART` branch |
| `impl TryFrom<SDL_ScaleMode> for ScaleMode` | the `PIXELART -> PixelArt` branch |

### 2. GPU: device properties and the adapter name — `src/sdl3/gpu/device.rs`

The `GPU adapter` line of the `Setup` dialog and `display.gpu_adapter`
(`max-brh-docs/development/gpu-aa-design.md`) show the **name** of the Vulkan
adapter the AA-path device was created on. `SDL_GetGPUDeviceProperties` and
`SDL_PROP_GPU_DEVICE_NAME_STRING` exist in `sdl3-sys` 0.7.3 and in SDL 3.5.0,
but the `sdl3` 0.22.1 wrapper did not expose them:

| Place | Change |
|---|---|
| `Device::properties()` | `SDL_GetGPUDeviceProperties` → `Properties` (SDL-owned, `const_from_ll`), the `// FORK:` comment |
| `Device::name()` | the adapter name from `SDL_PROP_GPU_DEVICE_NAME_STRING` (`None` for an empty one) |

### 3. GPU: texture read-back — `src/sdl3/gpu/pass.rs`

The manual AA gate (`max_render/examples/gpu_aa.rs --dump`) dumps the AA target
as PPM for the per-pixel Off/FXAA/SMAA comparison; the crate had only upload:

| Place | Change |
|---|---|
| `CopyPass::download_from_gpu_texture` | `SDL_DownloadFromGPUTexture`, the `// FORK:` comment |

Nothing else is changed: `src/` (except the three files above), `build.rs`,
`LICENSE` and `README.md` — a copy of the crates package as is. The upstream
examples and integration tests are not included in the fork (the workspace does
not build them), the dev-dependencies are removed from `Cargo.toml`,
`autolib/autobins/autoexamples/autotests/autobenches` are kept.

**The package version** stays `0.22.1` — it must satisfy the `sdl3 = "0.22"`
requirement from `max-brh/crates/max_render/Cargo.toml`; when the upstream crate
is updated, the fork is rebuilt from the new version with the same patch.

## Wiring

`max-brh/Cargo.toml`:

```toml
[patch.crates-io]
sdl3 = { path = "../max-brh-vendor/sdl3-fork" }
sdl3-src = { path = "../max-brh-vendor/sdl3-src-fork" }
```

Check: `cargo tree -p max_render --features sdl-from-source -i sdl3` must show
the `max-brh-vendor/sdl3-fork` path, not
`registry+https://github.com/rust-lang/crates.io-index`.

## Runtime guard

`ScaleMode::PixelArt` is the value **2**, which only SDL >= 3.4 understands. In
the default build (`sdl-from-source`) SDL 3.5.0 from `max-brh-vendor/SDL` is
linked, but system-SDL/`sdl-vcpkg` builds may give an older library, so
`SdlWindow::present_canvas` checks the version (`SDL_GetVersion`) and on
`SDL < 3.4` falls back to `Nearest` with one log line. The fork itself does not
check the version: that is the calling code's responsibility (see
`max_render/src/sdl_window.rs`).
