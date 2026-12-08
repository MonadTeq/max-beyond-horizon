//! The UI palette and its nearest-color lookup.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// Game window palette.
///
/// In a match the system palette is the `FRAMEPIC` palette (C++:
/// `WindowManager_LoadBigImage(FRAMEPIC, …, palette_from_image=true)`), not
/// the sprite `COLOR.PAL`. Indices 0x01/0x02/0x04 in it are bright red,
/// green and yellow, while 0xA2/0xA7/0xE6 are the text and shadow colors; `COLOR.PAL`
/// gives different colors for these indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiPalette {
    colors: [[u8; 3]; 256],
}

impl UiPalette {
    /// Palette from `FRAMEPIC` (8-bit channels, without `*4`).
    pub fn from_big_image(image: &max_assets::image::BigImage) -> Self {
        let mut colors = [[0u8; 3]; 256];

        for (index, color) in colors.iter_mut().enumerate() {
            *color = image.color(index as u8);
        }

        Self { colors }
    }

    /// Palette from ready colors (for tests and synthetic frames).
    pub const fn from_colors(colors: [[u8; 3]; 256]) -> Self {
        Self { colors }
    }

    /// Window system palette after loading the world: indices 64…159 are taken from
    /// `.WRL` (`World::Load` → `WindowManager_ColorPalette[i] = palette[i]/4`
    /// in C++; here — already 8-bit `TerrainAtlas` colors).
    pub fn with_wrl_palette(mut self, wrl: &max_render::terrain::PaletteRgba) -> Self {
        for (index, color) in wrl.iter().enumerate().skip(64).take(96) {
            self.colors[index] = [color[0], color[1], color[2]];
        }

        self
    }

    /// Palette from the loaded chrome; `None` if `FRAMEPIC` is not loaded.
    pub fn from_assets(assets: &Assets) -> Option<Self> {
        assets
            .chrome
            .as_ref()
            .map(|chrome| Self::from_big_image(&chrome.frame))
    }

    /// Color by palette index.
    pub fn rgba(&self, index: u8) -> Rgba {
        Rgba::from_rgb(self.colors[usize::from(index)])
    }

    /// Raw RGB table (the HD interface layer needs it to rebuild the 1:1 picture).
    pub fn colors(&self) -> &[[u8; 3]; 256] {
        &self.colors
    }

    /// The whole palette in the render format (`[[u8; 4]; 256]`) — for simple images
    /// (resource markers, cursors) indexed by the window system palette,
    /// not by the `.WRL`/`COLOR.PAL` palette.
    pub fn palette_rgba(&self) -> max_render::terrain::PaletteRgba {
        self.colors.map(|color| [color[0], color[1], color[2], 255])
    }

    /// Nearest palette color — the literal `Color_MapColor(palette, r, g, b, true)`
    /// (`color.cpp:79`): a scan of all 256 colors by the sum of squared differences,
    /// the first minimum wins.
    ///
    /// Needed for planet minimaps: `Menu_LoadPlanetMinimap` converts the `.WRL`
    /// colors into the window palette with this call. Both palettes are 8-bit in the
    /// port (`from_big_image`), so the target keeps the raw `.WRL` channel; the
    /// C++ `/4` only normalises its 6-bit storage.
    pub fn map_color(&self, rgb: [u8; 3]) -> Rgba {
        let mut best = 0usize;
        let mut best_distance = i32::MAX;

        for (index, color) in self.colors.iter().enumerate() {
            let red = i32::from(color[0]) - i32::from(rgb[0]);
            let green = i32::from(color[1]) - i32::from(rgb[1]);
            let blue = i32::from(color[2]) - i32::from(rgb[2]);
            let distance = red * red + green * green + blue * blue;

            if distance < best_distance {
                best_distance = distance;
                best = index;

                if distance == 0 {
                    break;
                }
            }
        }

        Rgba::from_rgb(self.colors[best])
    }

    /// Message box background for one frame pixel — the style colour tables
    /// (`MessageManager_MessageBox_BgColorArray`, `message_manager.cpp:50-54`):
    ///
    /// * `INFO` — `ResourceManager_DarkeningColorIndexTable` (`world.cpp:499-509`):
    ///   `c' = max(7, c) * 31 / 63`;
    /// * `NOTICE` — `Color_GenerateIntensityTable2` (`color.cpp:167-200`) with
    ///   `(63, 63, 63)` and `(63, 0, 0)` on snow;
    /// * `WARNING` — `Color_GenerateIntensityTable3` (`color.cpp:202-220`) with
    ///   `(63, 0, 0)` and factor `31` (`63` on snow).
    ///
    /// The C++ tables are indexed by palette index; a frame pixel already holds the
    /// palette RGB, so applying the formula directly and snapping to the nearest
    /// palette colour (`Color_MapColor`) is equivalent.
    pub fn message_box_color(&self, style: MessageBoxStyle, snow: bool, color: Rgba) -> Rgba {
        let r = i32::from(color.r);
        let g = i32::from(color.g);
        let b = i32::from(color.b);

        let (red, green, blue) = match style {
            MessageBoxStyle::Info => (
                (r.max(7) * 31) / 63,
                (g.max(7) * 31) / 63,
                (b.max(7) * 31) / 63,
            ),
            MessageBoxStyle::Notice => {
                let (r_level, g_level, b_level) = if snow { (63, 0, 0) } else { (63, 63, 63) };
                let max_level = r_level.max(g_level).max(b_level).max(1);
                let max_color = (r.max(g).max(b) + max_level) / 2;

                (
                    (max_color * r_level) / max_level,
                    (max_color * g_level) / max_level,
                    (max_color * b_level) / max_level,
                )
            }
            MessageBoxStyle::Warning => {
                let factor = if snow { 63 } else { 31 };
                let tint = |channel: i32, level: i32| (channel.max(level / 4) * level) / factor;

                (tint(r, 63), tint(g, 0), tint(b, 0))
            }
        };

        let clamp = |value: i32| value.clamp(0, 255) as u8;

        self.map_color([clamp(red), clamp(green), clamp(blue)])
    }

    /// Palette color by index as `[r, g, b]`.
    pub fn color_rgb(&self, index: u8) -> [u8; 3] {
        self.colors[usize::from(index)]
    }

    /// Palette index by the exact frame color (`None` if the color is absent —
    /// e.g. the pixel did not come from this palette).
    ///
    /// Needed by `Color_RecolorPixels`: the backing is recolored by palette
    /// **indices**, while the frame stores RGB already.
    pub fn index_of(&self, color: Rgba) -> Option<u8> {
        self.colors
            .iter()
            .position(|candidate| {
                candidate[0] == color.r && candidate[1] == color.g && candidate[2] == color.b
            })
            .map(|index| index as u8)
    }

    /// `Color_GenerateIntensityTable1(red, green, blue, factor1, factor2, table)`
    /// (`color.cpp:132`): the palette "dimming" table — each palette color
    /// is blended with the level and replaced by the nearest palette color
    /// (Color_MapColor with a full scan, the first minimum wins).
    ///
    /// The mine allocation dialog (`AllocMenu`) builds such a table
    /// `(0, 0, 25, 1, 1)` and recolors the backing under the bar number with it
    /// (`Color_RecolorPixels`).
    pub fn intensity_table(
        &self,
        red_level: i32,
        green_level: i32,
        blue_level: i32,
        factor1: i32,
        factor2: i32,
    ) -> [u8; 256] {
        let factor_sum = (factor1 + factor2).max(1);
        let mut table = [0u8; 256];

        for (index, slot) in table.iter_mut().enumerate() {
            let color = self.colors[index];
            let target = [
                (i32::from(color[0]) * factor2 + red_level * factor1) / factor_sum,
                (i32::from(color[1]) * factor2 + green_level * factor1) / factor_sum,
                (i32::from(color[2]) * factor2 + blue_level * factor1) / factor_sum,
            ];

            // `Color_GetColorDistance` to its own color; at zero
            // distance the C++ search loop does not run at all.
            let mut best = index;
            let mut best_distance = palette_distance(self.colors[index], target);

            if best_distance > 0 {
                for (candidate, value) in self.colors.iter().enumerate() {
                    let distance = palette_distance(*value, target);

                    if distance < best_distance {
                        best_distance = distance;
                        best = candidate;
                    }
                }
            }

            *slot = best as u8;
        }

        table
    }
}

/// `Color_GetColorDistance` (`color.cpp:120`) — the sum of squared differences.
pub(crate) fn palette_distance(color: [u8; 3], target: [i32; 3]) -> i32 {
    let red = i32::from(color[0]) - target[0];
    let green = i32::from(color[1]) - target[1];
    let blue = i32::from(color[2]) - target[2];

    red * red + green * green + blue * blue
}
