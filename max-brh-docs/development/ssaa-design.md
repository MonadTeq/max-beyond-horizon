# SSAA (super-sampling anti-aliasing) plan — OBSOLETE

> **Status: cancelled (2026-11-27).** Owner decision: SSAA is replaced by GPU-AA
> (`--aa off|fxaa|smaa`, `gpu-aa-design.md`). `AaMode { Off, X2, X4 }`,
> `--aa 0|1|2|4`, `display.aa` as a number, the `aa`/`box`/`render_factor` fields
> in the renderer and `downscale_box` **were removed from the code**; this
> document is kept as the history of the decision and does not describe the
> current behavior. The current design is
> [`gpu-aa-design.md`](gpu-aa-design.md).

Version 0.1 (Graphics Programmer design) · 2026-11-27.

## Summary (historical)

| Question | Decision |
|---|---|
| Embedding | `aa` is an orthogonal axis on top of `S`, presentation only (`max_app` + the pure function `max_render`). `SdlWindow`/`max_core`/snapshot/CRC are not touched. |
| Geometry | render `640·S·aa` → downsample → `640·S`; window `640·S·window_scale` (does not depend on `aa`). |
| Filter | **Box 2×2/4×4 on the CPU** (integer, deterministic). SDL Linear rejected (non-deterministic + not box). |
| Parameter | `AaMode { Off, X2, X4 }`; CLI `--aa 0|off|1|2|4`; `settings.jsonc display.aa`; GUI `Settings→Antialiasing`; priority CLI > jsonc > default Off. |
| S=1 | `aa` forced Off (golden 1:1 byte-for-byte). |
| 60 fps | Not on the CPU at S=2+aa; `aa` is an optional quality preset, default Off. |

## Why it was cancelled

1. **Cost.** A CPU box filter over the `S·aa` frame costs seconds in debug and
   noticeable milliseconds in release; `--aa 4` at `S=4` is 16× the frame area.
2. **Place in the layers.** Anti-aliasing is a property of the **output**, not of
   the render: the `640·S` frame must not depend on the selected picture
   quality. GPU-AA fixes this (`gpu-aa-design.md`, owner decision 2026-11-27).
3. **Quality.** A box filter over whole blocks blurs both horizontals and
   verticals equally; FXAA works along the edge direction and does not touch
   flat areas.

## Order of work (historical)

1. `max_render`: `AaMode` (`render_scale.rs`) + `downscale_box` (`frame_scale.rs`) + re-export + unit tests.
2. `max_app::settings`: `display.aa`, `CliPresentation.aa`, `PresentationSettings.aa`, `resolve` + S=1→Off.
3. `main.rs` CLI: `--aa` parsing/validation.
4. `render` + `ui`: pass `aa` through to `render_frame_hd*`/`render_session_hd`; HD adapters — nearest ×aa in S·aa.
5. `WindowPresentation`: the `aa` field, `ss_buffer`, the `present` branch (Off=current / aa>1=downscale), `set_aa` without reopening the window.
6. `window_menu.rs`: the Antialiasing item (Off/2x/4x) + `SetAa` (historical: the window menu was removed, the settings were moved to the `Setup` dialog).
7. Gates: `presentation_gate.rs` (aa determinism), `hd_presentation.rs` (aa=off identity + SSAA-golden), `hd_frame_bench.rs --aa`.
8. Docs: `remaster-hd.md`, the `settings.rs` header, the `settings.jsonc` template.

## Gates (DoD, historical)

- PixelPerfect 1:1 byte-for-byte (aa=Off at S=1).
- aa=off identity (== the current HD frame).
- aa=2x/4x smooths edges (interiors do not change).
- Determinism: snapshot/CRC do not depend on aa.
- VRAM: the SSAA buffer is CPU RAM, not VRAM (the HdStats quota stays ×S).

## Owner forks (decision 2026-11-27, superseded)

1. UI chrome/font: **uniform** (whole-frame resolve).
2. `aa` default: **Off** (optional quality/screenshot preset).
3. `aa` range: **only {2,4}** (integer box; 3/non-integer — startup error).