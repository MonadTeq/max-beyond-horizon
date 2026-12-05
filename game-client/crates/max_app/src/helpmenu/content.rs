//! Help text content: topic lookup, line counts and cursor scaling.
//!
//! Split from `helpmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Loaded `help.json` (once).
pub(crate) fn help_file() -> &'static HelpFile {
    static FILE: OnceLock<HelpFile> = OnceLock::new();

    FILE.get_or_init(|| {
        serde_json::from_str::<HelpFile>(HELP_JSON)
            .unwrap_or_else(|error| panic!("data/help.json сгенерирован некорректно: {error}"))
    })
}

/// Section entries (empty if the section is not in `help.json`).
pub fn section_entries(section: HelpSection) -> &'static [HelpEntry] {
    help_file()
        .sections
        .get(section.as_str())
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// Entry index by name (`UNIT_PICT`, …).
pub fn entry_by_name(section: HelpSection, name: &str) -> Option<usize> {
    let wanted = name.trim();

    section_entries(section)
        .iter()
        .position(|entry| entry.name.eq_ignore_ascii_case(wanted))
}

/// Name of entry `index`.
pub fn entry_name(section: HelpSection, index: usize) -> Option<&'static str> {
    section_entries(section)
        .get(index)
        .map(|entry| entry.name.as_str())
}

/// Text of entry `index` (en-US).
pub fn entry_text(section: HelpSection, index: usize) -> &'static str {
    section_entries(section)
        .get(index)
        .map(|entry| entry.text.as_str())
        .unwrap_or("")
}

/// `HelpMenu_ScaleCursor` (`helpmenu.cpp:412-471`): screen click point →
/// coordinates in the `help.json` system.
///
/// For the setup/`CargoMenu` windows (`WINDOW_MAIN_WINDOW`) the coordinates coincide with
/// the frame. In game (`WINDOW_MAIN_MAP`) C++ first converts clicks on
/// the tools into fixed entry points (`COORDINATES` → 250/297,473;
/// `UNIT_DESCRIPTION` → 448,473; `TURN_COUNTER` → 498,11; `TURN_TIMER` →
/// 565,11; `ENDTURN_BUTTON` → 426,11; the top-right tool → 610,11), and
/// leaves clicks on the map as is (in the original 640×480 scale).
pub fn scale_cursor(section: HelpSection, x: i32, y: i32) -> (i32, i32) {
    if section != HelpSection::GameScreen {
        return (x, y);
    }

    let coordinates = max_render::layout::COORDINATES;
    let description = max_render::layout::UNIT_DESCRIPTION;
    let counter = max_render::layout::TURN_COUNTER;
    let timer = max_render::layout::TURN_TIMER;
    let end_turn = max_render::layout::END_TURN_BUTTON;
    let top_instrument = PixelRect::new(timer.lrx() + 5, timer.uly, 20, timer.height);

    if coordinates.contains(x, y) {
        let offset = (coordinates.width * 20) / 100 + coordinates.ulx;

        return if x < offset { (250, 473) } else { (297, 473) };
    }

    if description.contains(x, y) {
        return (448, 473);
    }

    if counter.contains(x, y) {
        return (498, 11);
    }

    if timer.contains(x, y) {
        return (565, 11);
    }

    if end_turn.contains(x, y) {
        return (426, 11);
    }

    if top_instrument.contains(x, y) {
        return (610, 11);
    }

    (x, y)
}

/// Section entry under the frame point — `Help::GetEntry` (`help.cpp:140-167`):
/// the first entry whose coordinates cover the point (the order is the file order).
pub fn entry_at(section: HelpSection, x: i32, y: i32) -> Option<usize> {
    let (x, y) = scale_cursor(section, x, y);

    section_entries(section)
        .iter()
        .position(|entry| x >= entry.ux && x <= entry.lx && y >= entry.uy && y <= entry.ly)
}

/// Section text: all non-empty paragraphs separated by an empty line.
pub fn section_text(section: HelpSection) -> String {
    section_entries(section)
        .iter()
        .map(|entry| entry.text.as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Key hint text (`_(ceb6)`, the `Keys` button).
pub fn keys_text() -> &'static str {
    &help_file().keys
}

/// How many lines the section occupies at the window width of 265 px.
pub fn section_line_count(section: HelpSection) -> usize {
    wrap_gnw_text(&section_text(section), TEXT_RECT.width).len()
}
