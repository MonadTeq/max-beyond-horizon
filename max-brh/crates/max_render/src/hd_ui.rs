//! Substitution of the **interface pictures** of `MAX.RES` in the HD frame
//! (`max-brh-docs/development/remaster-hd.md` §R5).
//!
//! # Where it applies
//!
//! The full-screen **menu and dialog screens** — the ones whose whole picture is
//! an interface image — go through [`HdUiBank::apply`] and get the HD texture per
//! asset. The **in-game frame does not**: §R5 keeps the 640×480 interface (window
//! chrome, panels, buttons, dialogs) on the exact nearest `×S` upscale there,
//! because the button captions are baked into the button pictures
//! (`Button::SetCaption`, `button.cpp:412-449`) and every filtered upscale of a
//! picture is a filtered upscale of the label on it — see
//! `App::composite_foreground` and the owner review of 2026-12-01.
//!
//! The menus and panels draw `SimpleImage`/`BigImage` records through a handful
//! of primitives (`blit_simple`, `draw_big_image`, `Panels::blit`, …) that only
//! hold the decoded picture, not its resource name. The HD layer therefore works
//! in three steps:
//!
//! 1. [`HdUiRegistry`] is built once from the same `max_assets::interface`
//!    enumeration as the art bank: a stable content key ([`SimpleImage::content_key`]/
//!    [`BigImage::content_key`]) maps to the `MAX.RES` name and therefore to the
//!    `chrome_<RES>_x<S>` tag.
//! 2. While an HD frame is being drawn, [`record_simple`]/[`record_big`] see every
//!    interface primitive, look the picture up by content and record its logical
//!    rectangle, its clip and the **1:1 picture it intended to paint**. The record
//!    is a side channel (a thread-local capture), so the 1:1 render path is
//!    untouched when no capture is active (`S = 1`, golden frames).
//! 3. [`HdUiBank::apply`] draws the HD texture of every record at `×S` (the R3
//!    equal-block mapping, clipped like the original draw) and then restores the
//!    pixels the 1:1 layer painted **over** the picture — labels, arrows, counters —
//!    by comparing the finished 1:1 layer with the recorded picture. An interface
//!    picture is thus replaced per asset, while the text over it keeps its exact
//!    1:1 look (fonts are identity in this phase) and the draw order is preserved.
//!
//! The HD textures are resolved **lazily** by [`HdUiBank`] and kept in a bounded
//! LRU cache: a screen loads only the pictures it draws, so the 537 assets of the
//! bank never sit in VRAM at once (the quota gate of §R7 stays meaningful).

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use max_assets::image::{BigImage, SimpleImage};
use max_assets::remaster::{chrome_image_tag, RemasterCache};

use crate::buffer::{PixelRect, Rgba, RgbaBuffer};
use crate::hd_chrome::{scaled_rect_by, stretch_into_clipped, HdImage};
use crate::render_scale::RenderScale;
use crate::ui::Rect;

/// HD-texture budget of the lazy interface cache at `S = 2` (12 MiB).
///
/// The match working set of the other layers already takes ~90 MiB of the 105 MiB
/// R0 quota, so the interface cache must stay small: one ×2 menu background is
/// ≈4.9 MiB and a dialog ≈2.7 MiB, which is all a screen draws at once.
pub const UI_CACHE_BUDGET_X2_BYTES: usize = 12 * 1024 * 1024;
/// HD-texture budget of the lazy interface cache at `S = 4` (32 MiB).
pub const UI_CACHE_BUDGET_X4_BYTES: usize = 32 * 1024 * 1024;

/// HD-texture budget of the lazy interface cache at `scale` (0 at `S = 1`).
pub const fn ui_cache_budget(scale: RenderScale) -> usize {
    match scale {
        RenderScale::PixelPerfect => 0,
        RenderScale::Hd2 => UI_CACHE_BUDGET_X2_BYTES,
        RenderScale::Hd4 => UI_CACHE_BUDGET_X4_BYTES,
    }
}

/// Content-key → `MAX.RES` resource name of every interface picture.
///
/// The registry is immutable and shared between the render thread and the
/// presenter; it only maps a decoded picture back to its tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdUiRegistry {
    names: BTreeMap<u64, Option<String>>,
    window_palette: [[u8; 3]; 256],
}

impl HdUiRegistry {
    /// Builds a registry from `(content key, resource name)` pairs and the window
    /// palette (`FRAMEPIC`).
    ///
    /// Two different pictures with the same 64-bit key are an (astronomically
    /// unlikely) collision: the key is marked ambiguous and never substituted,
    /// so a hash collision can never paint the wrong interface picture.
    pub fn new(
        entries: impl IntoIterator<Item = (u64, String)>,
        window_palette: [[u8; 3]; 256],
    ) -> Self {
        let mut names: BTreeMap<u64, Option<String>> = BTreeMap::new();

        for (key, name) in entries {
            match names.get(&key) {
                None => {
                    names.insert(key, Some(name));
                }
                Some(Some(existing)) if existing != &name => {
                    names.insert(key, None);
                }
                Some(_) => {}
            }
        }

        Self {
            names,
            window_palette,
        }
    }

    /// Resource name of a picture content key; `None` for an unknown/ambiguous one.
    pub fn name(&self, key: u64) -> Option<&str> {
        self.names.get(&key)?.as_deref()
    }

    /// The `FRAMEPIC` window palette the bank bakes into a `SimpleImage` asset.
    pub fn window_palette(&self) -> &[[u8; 3]; 256] {
        &self.window_palette
    }

    /// Number of mapped pictures.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// `true` when no picture is mapped.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// One recorded interface draw of the 1:1 layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdUiDraw {
    /// `MAX.RES` resource name (and therefore the `chrome_<RES>_x<S>` tag base).
    pub name: String,
    /// Logical destination rectangle (the whole picture, top-left at `x`/`y`).
    pub rect: Rect,
    /// Logical clip rectangle of the draw (`Panels::blit_clipped`/frame bounds).
    pub clip: Rect,
    /// Picture width in source pixels.
    pub width: u32,
    /// Picture height in source pixels.
    pub height: u32,
    /// The 1:1 picture the primitive painted, RGBA8, row-major; `A = 0` for a
    /// texel the primitive skipped as transparent.
    pub picture: Vec<u8>,
}

/// The draws of one 1:1 interface layer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HdUiCapture {
    draws: Vec<HdUiDraw>,
}

impl HdUiCapture {
    /// Recorded draws, in draw order.
    pub fn draws(&self) -> &[HdUiDraw] {
        &self.draws
    }

    /// `true` when nothing was recorded.
    pub fn is_empty(&self) -> bool {
        self.draws.is_empty()
    }

    /// Number of recorded pictures.
    pub fn len(&self) -> usize {
        self.draws.len()
    }
}

/// Per-thread capture state (the primitives are free functions without a context).
struct CaptureState {
    registry: Arc<HdUiRegistry>,
    draws: Vec<HdUiDraw>,
}

thread_local! {
    static CAPTURE: RefCell<Option<CaptureState>> = const { RefCell::new(None) };
}

/// Starts capturing interface draws against `registry`; a previous capture is
/// discarded (one layer at a time).
pub fn capture_begin(registry: &Arc<HdUiRegistry>) {
    CAPTURE.with(|cell| {
        *cell.borrow_mut() = Some(CaptureState {
            registry: Arc::clone(registry),
            draws: Vec::new(),
        });
    });
}

/// Ends the capture and returns its draws; `None` when no capture was active.
pub fn capture_end() -> Option<HdUiCapture> {
    CAPTURE.with(|cell| {
        cell.borrow_mut()
            .take()
            .map(|state| HdUiCapture { draws: state.draws })
    })
}

/// `true` while a capture is active.
pub fn capture_active() -> bool {
    CAPTURE.with(|cell| cell.borrow().is_some())
}

/// Records a `SimpleImage` draw if the picture is a known interface asset.
///
/// `colors` is the palette the primitive uses (the window palette on every screen
/// except the landing screen, which overrides indices 64…159 with the `.WRL`
/// palette). A mismatch with the palette the bank baked disables the substitution
/// for that draw: the HD texture would otherwise show different colours.
///
/// `transparent` mirrors `blit_simple`: when `false` the transparent index is
/// painted like any other index.
pub fn record_simple(
    image: &SimpleImage,
    ulx: i32,
    uly: i32,
    transparent: bool,
    colors: &[[u8; 3]; 256],
    clip: Rect,
) {
    let width = u32::from(image.width as u16);
    let height = u32::from(image.height as u16);

    if width == 0 || height == 0 {
        return;
    }

    let key = image.content_key();

    CAPTURE.with(|cell| {
        let mut borrowed = cell.borrow_mut();

        let Some(state) = borrowed.as_mut() else {
            return;
        };

        if colors != state.registry.window_palette() {
            return;
        }

        let Some(name) = state.registry.name(key) else {
            return;
        };

        let mut picture = vec![0_u8; (width * height * 4) as usize];

        for y in 0..height {
            for x in 0..width {
                let Some(index) = image.pixel(x, y) else {
                    continue;
                };

                if transparent && index == image.transparent {
                    continue;
                }

                let at = ((y * width + x) * 4) as usize;
                let rgb = colors[usize::from(index)];

                picture[at..at + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }

        state.draws.push(HdUiDraw {
            name: name.to_string(),
            rect: Rect::new(ulx, uly, width as i32, height as i32),
            clip,
            width,
            height,
            picture,
        });
    });
}

/// Records a `BigImage` draw in its **own** palette (the `draw_big_image` path).
///
/// `draw_big_image_at` paints a `BigImage` through the window palette instead
/// (`P_*` portraits); the bank bakes the own palette, so that path is not
/// recorded and keeps the palette picture.
pub fn record_big(image: &BigImage, ulx: i32, uly: i32, clip: Rect) {
    let width = u32::from(image.width as u16);
    let height = u32::from(image.height as u16);

    if width == 0 || height == 0 {
        return;
    }

    let key = image.content_key();

    CAPTURE.with(|cell| {
        let mut borrowed = cell.borrow_mut();

        let Some(state) = borrowed.as_mut() else {
            return;
        };

        let Some(name) = state.registry.name(key) else {
            return;
        };

        let mut picture = vec![0_u8; (width * height * 4) as usize];

        for y in 0..height {
            for x in 0..width {
                let Some(rgb) = image.rgb(x, y) else {
                    continue;
                };
                let at = ((y * width + x) * 4) as usize;

                picture[at..at + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }

        state.draws.push(HdUiDraw {
            name: name.to_string(),
            rect: Rect::new(ulx, uly, width as i32, height as i32),
            clip,
            width,
            height,
            picture,
        });
    });
}

/// Lazily resolved HD textures of the interface pictures of one presentation
/// scale, with a bounded LRU cache and the content-key registry.
#[derive(Debug, Clone)]
pub struct HdUiBank {
    scale: RenderScale,
    cache: RemasterCache,
    registry: Arc<HdUiRegistry>,
    images: BTreeMap<String, HdImage>,
    lru: VecDeque<String>,
    bytes: usize,
    budget: usize,
}

impl HdUiBank {
    /// Builds the bank for `scale` over `cache` and `registry`.
    pub fn new(cache: RemasterCache, scale: RenderScale, registry: Arc<HdUiRegistry>) -> Self {
        Self {
            scale,
            cache,
            registry,
            images: BTreeMap::new(),
            lru: VecDeque::new(),
            bytes: 0,
            budget: ui_cache_budget(scale),
        }
    }

    /// Presentation scale of the textures.
    pub fn scale(&self) -> RenderScale {
        self.scale
    }

    /// The content-key registry (for [`capture_begin`]).
    pub fn registry(&self) -> &HdUiRegistry {
        &self.registry
    }

    /// Shared registry handle (thread-local capture needs an owned one).
    pub fn registry_arc(&self) -> &Arc<HdUiRegistry> {
        &self.registry
    }

    /// Number of HD textures currently resident.
    pub fn count(&self) -> usize {
        self.images.len()
    }

    /// Resident bytes of the decoded HD textures.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Texture budget of the cache.
    pub fn budget(&self) -> usize {
        self.budget
    }

    /// Resolves `name` (`chrome_<name>_x<S>`) and caches it; `None` when the
    /// manifest has no such tag or the payload does not decode.
    ///
    /// The per-asset fallback is the caller's: a `None` leaves the 1:1 picture
    /// (already in the frame) in place.
    pub fn resolve(&mut self, name: &str) -> Option<&HdImage> {
        if !self.scale.is_hd() {
            return None;
        }

        if self.images.contains_key(name) {
            if let Some(position) = self.lru.iter().position(|entry| entry == name) {
                self.lru.remove(position);
            }

            self.lru.push_back(name.to_string());

            return self.images.get(name);
        }

        let texture = self
            .cache
            .resolve(&chrome_image_tag(name, self.scale.scale()))?;
        let image = HdImage::from_texture(&texture)?;
        let len = image.pixels().len();

        self.images.insert(name.to_string(), image);
        self.lru.push_back(name.to_string());
        self.bytes += len;

        // Evict the least recently used pictures until the budget holds, but
        // keep the one just resolved (a single ×4 background may exceed it).
        while self.bytes > self.budget && self.images.len() > 1 {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };

            if oldest == name {
                self.lru.push_back(oldest);

                continue;
            }

            if let Some(image) = self.images.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(image.pixels().len());
            }
        }

        self.images.get(name)
    }

    /// Draws the captured interface pictures over `dst` and restores the 1:1
    /// pixels painted on top of them; returns the number of substituted assets.
    ///
    /// `dst` is the `S·aa` frame, `layer` the 1:1 interface layer the capture was
    /// taken from. The two use the same logical coordinates.
    ///
    /// # Captions are part of the picture
    ///
    /// The original bakes a button caption into the button picture
    /// (`Button::SetCaption`, `button.cpp:412-449`), so [`restore_overlays`] can
    /// only see the pixels a *later* primitive painted: a baked caption is
    /// indistinguishable from the picture and is replaced by the texture — which
    /// is why the in-game frame does not call this drawer at all
    /// (`App::composite_foreground`). The menu screens, where a whole picture is
    /// the interface, use it: their captions are painted over backgrounds.
    pub fn apply(
        &mut self,
        dst: &mut RgbaBuffer,
        layer: &RgbaBuffer,
        capture: &HdUiCapture,
        factor: u32,
    ) -> usize {
        if !self.scale.is_hd() || factor == 0 {
            return 0;
        }

        let mut applied = 0;

        for draw in &capture.draws {
            // The originals are drawn into the 1:1 layer; an asset without an HD
            // texture keeps that picture (per-asset fallback).
            let Some(image) = self.resolve(&draw.name) else {
                continue;
            };

            let dest = scaled_rect_by(draw.rect, factor);
            let clip = scaled_rect_by(draw.clip, factor);
            let clip = intersect(clip, dst.bounds());
            let painted = stretch_into_clipped(dst, image, dest, clip);

            if painted == 0 {
                continue;
            }

            applied += 1;
            restore_overlays(dst, layer, draw, factor);
        }

        applied
    }
}

/// Pixels of `rect` clipped by `clip`.
fn intersect(rect: PixelRect, clip: PixelRect) -> PixelRect {
    let ulx = rect.ulx.max(clip.ulx);
    let uly = rect.uly.max(clip.uly);
    let right = (rect.ulx + rect.width).min(clip.ulx + clip.width);
    let bottom = (rect.uly + rect.height).min(clip.uly + clip.height);

    PixelRect::new(ulx, uly, (right - ulx).max(0), (bottom - uly).max(0))
}

/// Restores the 1:1 pixels the layer painted over the recorded picture.
///
/// A pixel equal to the recorded picture is the picture itself; a different (or
/// additionally painted) pixel is an overlay — a label, an arrow, a counter — and
/// is copied back as the exact nearest `factor × factor` block, just like the
/// fallback upscale would have shown it.
fn restore_overlays(dst: &mut RgbaBuffer, layer: &RgbaBuffer, draw: &HdUiDraw, factor: u32) {
    let factor = factor as i32;

    for y in 0..draw.height as i32 {
        let ly = draw.rect.y + y;
        let at_y = y * draw.width as i32;

        if ly < draw.clip.y || ly >= draw.clip.y + draw.clip.height {
            continue;
        }

        for x in 0..draw.width as i32 {
            let lx = draw.rect.x + x;

            if lx < draw.clip.x || lx >= draw.clip.x + draw.clip.width {
                continue;
            }

            let Some(actual) = layer.get(lx, ly) else {
                continue;
            };

            if actual.is_transparent() {
                continue;
            }

            let at = ((at_y + x) * 4) as usize;
            let intended = Rgba::from_rgba([
                draw.picture[at],
                draw.picture[at + 1],
                draw.picture[at + 2],
                draw.picture[at + 3],
            ]);

            // A cut-out of the original picture has no 1:1 colour: what shines
            // through is the frame below (an HD chrome/background picture). Keep
            // it instead of restoring the upscaled 1:1 pixel that happens to be
            // under the cut-out.
            if intended.a == 0 {
                continue;
            }

            if actual == intended {
                continue;
            }

            let dest_x = lx * factor;
            let dest_y = ly * factor;

            for dy in 0..factor {
                for dx in 0..factor {
                    dst.set(dest_x + dx, dest_y + dy, actual);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "hd_ui_tests.rs"]
mod tests;
