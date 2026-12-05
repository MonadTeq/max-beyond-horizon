//! Tag taxonomy: unit/effect/misc sets, widget state pairs, non-image kinds and statistics.
//!
//! Split from `model` under HR-2.2; behaviour-neutral.

use super::*;

/// The image category by tag/format and the archive-wide widget set.
pub fn image_category(name: &str, kind: Kind, controls: &HashSet<String>) -> Category {
    if kind == Kind::NonImage {
        return Category::NonImage;
    }
    if kind == Kind::Shadow {
        return if EFFECT_SHADOWS.contains(&name) {
            Category::Effects
        } else {
            Category::Units
        };
    }
    if kind == Kind::Sprite && UNIT_SPRITES.contains(&name) {
        return if EFFECT_TYPES.contains(&name) {
            Category::Effects
        } else {
            Category::Units
        };
    }
    if is_misc(name) {
        return if is_portrait(name) {
            Category::Portraits
        } else if CURSOR_RESOURCES.contains(&name) {
            Category::UiControls
        } else {
            Category::Misc
        };
    }
    if is_control(name, controls) {
        return Category::UiControls;
    }

    Category::UiPanels
}

/// The tag is a unit portrait: a `P_*` or `A_*` big image.
pub fn is_portrait(name: &str) -> bool {
    name.starts_with("P_") || name.starts_with("A_")
}

/// The interface tag is a widget with a state.
///
/// `controls` is the archive-wide widget set from [`control_tags`]; the
/// single-tag rules below cover the widgets without a sibling state (a slider,
/// a zoom pointer, the end-turn buttons).
pub fn is_control(name: &str, controls: &HashSet<String>) -> bool {
    if controls.contains(name) {
        return true;
    }
    if matches!(name, "CHECKED" | "UNCHKED" | "PRFSLIDE" | "ZOOMPTR") {
        return true;
    }
    if name == "ENDTRN_U" || name.ends_with("_ENDT_D") || name.ends_with("_ENDT_U") {
        return true;
    }
    if matches!(name, "CRGSELDX" | "CRGSELUX") {
        return true;
    }

    false
}

/// The tags that form a widget state pair: `_U`/`_D`, `_UP`/`_DN`, `_ON`/`_OF(F)`,
/// `_BUP`/`_BDN`, the disabled `_X`, and the menu-button and arrow variants
/// without a separator (`MNUBTN1U`, `FILE10UP`, `MNUDAROU`, `DPTBAYUP`).
///
/// A tag is a widget only when its stem is shared by at least two different
/// states; a lone `_D` tag (a static picture that merely ends in `D`) is not.
pub fn control_tags<'a>(names: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut states: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();

    for name in names {
        if let Some((stem, state)) = split_widget_state(name) {
            states.entry(stem).or_default().push((name, state));
        }
    }

    let mut controls = HashSet::new();

    for members in states.values() {
        let distinct: HashSet<&str> = members.iter().map(|(_, state)| *state).collect();

        if distinct.len() >= 2 {
            controls.extend(members.iter().map(|(tag, _)| (*tag).to_string()));
        }
    }

    controls
}

/// The tag belongs to the misc family (icons, portraits, markers, logos, cursors…).
pub fn is_misc(name: &str) -> bool {
    if CURSOR_RESOURCES.contains(&name) {
        return true;
    }
    if MARKER_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
    {
        return true;
    }
    if PLANET_PICTURES.contains(&name) || name == "ILOGO" {
        return true;
    }
    if name.starts_with("I_")
        || name.starts_with("P_")
        || name.starts_with("A_")
        || name.starts_with("E_")
    {
        return true;
    }
    if name.starts_with("CLN") && name.ends_with("LOGO") {
        return true;
    }
    if name.starts_with("CH_CN") || name.starts_with("CH_TM") {
        return true;
    }

    false
}

/// The non-image subtype and the reference file name.
pub fn classify_non_image(name: &str, bytes: &[u8]) -> (NonImageKind, Option<String>) {
    if name.starts_with("FONT_") || looks_like_ttf(bytes) {
        return (NonImageKind::Ttf, None);
    }

    if let Some(reference) = parse_file_ref(bytes) {
        let kind = match reference
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .as_deref()
        {
            Some("spw") => NonImageKind::WavRef,
            Some("wrl") => NonImageKind::WrlRef,
            Some("flc") => NonImageKind::FlcRef,
            Some("msc") => NonImageKind::MscRef,
            Some("mve") => NonImageKind::MveRef,
            Some("ttf") | Some("fon") => NonImageKind::Ttf,
            _ => NonImageKind::Data,
        };

        return (kind, Some(reference.to_owned()));
    }

    if looks_like_text(bytes) {
        let trimmed = bytes
            .iter()
            .position(|byte| !byte.is_ascii_whitespace())
            .map(|start| &bytes[start..])
            .unwrap_or(&[]);
        let kind = match trimmed.first() {
            Some(b';') | Some(b'[') => NonImageKind::Script,
            _ => NonImageKind::Text,
        };

        return (kind, None);
    }

    (NonImageKind::Data, None)
}

/// The first 4 bytes of a TTF/OTF (`00 01 00 00`) or an `FFTM` table in the header.
fn looks_like_ttf(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    if bytes.starts_with(&[0x00, 0x01, 0x00, 0x00]) {
        return true;
    }

    bytes[..bytes.len().min(64)]
        .windows(4)
        .any(|window| window == b"FFTM")
}

/// The slice looks like text: 95% printable ASCII/CR/LF/TAB, with no NUL.
fn looks_like_text(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(512)];

    if sample.is_empty() {
        return false;
    }

    let printable = sample
        .iter()
        .filter(|&&byte| {
            byte == b'\r' || byte == b'\n' || byte == b'\t' || (0x20..0x7F).contains(&byte)
        })
        .count();

    printable * 100 >= sample.len() * 95
}

/// A safe file name from the 8-byte tag.
pub fn sanitize_tag(tag: &str) -> String {
    let mut out = String::with_capacity(tag.len());

    for ch in tag.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }

    if out.is_empty() {
        "resource".to_string()
    } else {
        out
    }
}

/// Summary statistics for the archive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassificationStats {
    /// Total records.
    pub entries: usize,
    /// Images.
    pub images: usize,
    /// `ui/panels` — static interface art.
    pub panels: usize,
    /// `ui/controls` — interface widgets and cursors.
    pub controls: usize,
    /// `units/sprites` — unit/building sprites and shadows.
    pub unit_sprites: usize,
    /// `effects/sprites` — effect sprites and shadows.
    pub effect_sprites: usize,
    /// `units/portraits` — `P_*`/`A_*` portraits.
    pub portraits: usize,
    /// `misc` — icons, markers, planet pictures, logos.
    pub misc: usize,
    /// Non-images.
    pub non_images: usize,
    /// simple.
    pub simple: usize,
    /// big.
    pub big: usize,
    /// sprite.
    pub sprite: usize,
    /// shadow.
    pub shadow: usize,
    /// cursor.
    pub cursor: usize,
    /// Non-images by subtype.
    pub non_image_kinds: Vec<(NonImageKind, usize)>,
}

impl ClassificationStats {
    /// Computes statistics over the already classified records.
    pub fn from_infos(infos: &[ResourceInfo]) -> Self {
        let mut stats = Self {
            entries: infos.len(),
            ..Self::default()
        };
        let mut non_image_counts: Vec<(NonImageKind, usize)> = Vec::new();

        for info in infos {
            match info.kind {
                Kind::Simple => stats.simple += 1,
                Kind::Big => stats.big += 1,
                Kind::Sprite => stats.sprite += 1,
                Kind::Shadow => stats.shadow += 1,
                Kind::Cursor => stats.cursor += 1,
                Kind::NonImage => stats.non_images += 1,
            }

            if info.kind.is_image() {
                stats.images += 1;
                match info.category {
                    Category::UiPanels => stats.panels += 1,
                    Category::UiControls => stats.controls += 1,
                    Category::Units => stats.unit_sprites += 1,
                    Category::Effects => stats.effect_sprites += 1,
                    Category::Portraits => stats.portraits += 1,
                    Category::Misc => stats.misc += 1,
                    Category::NonImage => {}
                }
            } else if let Some(kind) = info.non_image {
                if let Some(entry) = non_image_counts
                    .iter_mut()
                    .find(|(existing, _)| *existing == kind)
                {
                    entry.1 += 1;
                } else {
                    non_image_counts.push((kind, 1));
                }
            }
        }

        non_image_counts.sort_by_key(|(kind, _)| *kind as u8);
        stats.non_image_kinds = non_image_counts;
        stats
    }

    /// The number of non-images of the given subtype.
    pub fn non_image_count(&self, kind: NonImageKind) -> usize {
        self.non_image_kinds
            .iter()
            .find(|(existing, _)| *existing == kind)
            .map(|(_, count)| *count)
            .unwrap_or(0)
    }
}
