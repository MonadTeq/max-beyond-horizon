//! Assertion group of the QA script runner.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    pub(crate) fn check_group_d(&mut self, assertion: Assertion) -> Result<Flow, String> {
        match assertion {
            Assertion::CaptionColor(button, down) => {
                // Point check of the caption area: the label is baked into the
                // button picture (`Button::SetCaption`, `button.cpp:412-449`), so
                // only the rebuilt glyph mask tells a caption shadow pixel from a
                // picture pixel of the same colour. A wrong shadow (`0xE6` up
                // instead of `0x24` down) is therefore counted exactly, not
                // averaged away by the global 1 % drift threshold.
                let state_name = |value: bool| if value { "down" } else { "up" };
                let label = format!("caption={button:?}:{}", state_name(down));
                let Some(palette) = self
                    .app
                    .assets()
                    .and_then(crate::panels::UiPalette::from_assets)
                else {
                    return self.expect(false, label, "нет палитры FRAMEPIC".to_string());
                };
                let frame = self.app.render_frame();
                // The expected colours are the oracle's, not whatever
                // `caption_colors` currently returns: `game_manager.cpp:7841-7844`
                // passes `FontColor(0xA2, 0xA7, 0xE6)` to the up picture and
                // `FontColor(0xA2, 0xA3, 0x24)` to the down one. Pinning them here
                // keeps the check from moving together with a regression.
                let expected = if down {
                    (
                        crate::panels::TEXT,
                        crate::panels::CAPTION_OUTLINE_DOWN,
                        crate::panels::CAPTION_SHADOW_DOWN,
                    )
                } else {
                    (
                        crate::panels::TEXT,
                        crate::panels::CAPTION_OUTLINE,
                        crate::panels::SHADOW,
                    )
                };
                let other_shadow = if down {
                    crate::panels::SHADOW
                } else {
                    crate::panels::CAPTION_SHADOW_DOWN
                };
                let (base, outline, shadow) = expected;

                match crate::panels::caption_pixels(
                    &frame,
                    &palette,
                    button,
                    expected,
                    other_shadow,
                ) {
                    Some(counts) => {
                        let ok = counts.shadow > 0 && counts.wrong_shadow == 0 && counts.other == 0;

                        self.expect(
                            ok,
                            label,
                            format!(
                                "тень 0x{shadow:02X}: {} px, чужой тенью 0x{other_shadow:02X}: {} px, \
                                 обводка 0x{outline:02X}: {} px, заливка 0x{base:02X}: {} px, прочие: {} px",
                                counts.shadow,
                                counts.wrong_shadow,
                                counts.outline,
                                counts.base,
                                counts.other
                            ),
                        )
                    }
                    None => self.expect(false, label, "у кнопки нет подписи".to_string()),
                }
            }
            Assertion::OverlayPixels(cmp, expected) => {
                // The button "works" if its layer is actually drawn:
                // `crate::overlays` returns the number of filled pixels.
                let (_, stats) = self.app.render_frame_with_stats();
                let actual = i64::from(stats.overlay_pixels);
                let expected = i64::from(expected);
                let ok = match cmp {
                    crate::qa::script::Cmp::Eq => actual == expected,
                    crate::qa::script::Cmp::Ge => actual >= expected,
                    crate::qa::script::Cmp::Le => actual <= expected,
                    crate::qa::script::Cmp::Gt => actual > expected,
                    crate::qa::script::Cmp::Lt => actual < expected,
                };

                self.expect(
                    ok,
                    format!("overlay {:?} {expected}", cmp),
                    format!("overlay {actual}"),
                )
            }
            Assertion::CargoMode(expected) => {
                let actual = self
                    .mobilization()
                    .map(|m| m.mode == crate::mobilize::CargoMode::Buy);

                self.expect(
                    actual == Some(expected),
                    format!("cargo-mode={}", if expected { "buy" } else { "upgrade" }),
                    match actual {
                        Some(true) => "cargo-mode=buy".to_string(),
                        Some(false) => "cargo-mode=upgrade".to_string(),
                        None => "экрана мобилизации нет".to_string(),
                    },
                )
            }
            Assertion::CargoTypes(cmp, expected) => {
                let actual = self.mobilization().map(|m| m.types.len() as i64);

                self.expect(
                    actual.is_some_and(|actual| cmp.test(actual, i64::from(expected))),
                    format!("cargo-types{}{expected}", cmp.as_str()),
                    match actual {
                        Some(actual) => format!("cargo-types={actual}"),
                        None => "экрана мобилизации нет".to_string(),
                    },
                )
            }
            Assertion::CargoCredits(cmp, expected) => {
                let actual = self.mobilization().map(|m| i64::from(m.credits));

                self.expect(
                    actual.is_some_and(|actual| cmp.test(actual, i64::from(expected))),
                    format!("cargo-credits{}{expected}", cmp.as_str()),
                    match actual {
                        Some(actual) => format!("cargo-credits={actual}"),
                        None => "экрана мобилизации нет".to_string(),
                    },
                )
            }
            Assertion::CargoDescription(cmp, expected) => {
                let actual = self
                    .mobilization()
                    .map(|m| m.description().chars().count() as i64);

                self.expect(
                    actual.is_some_and(|actual| cmp.test(actual, i64::from(expected))),
                    format!("cargo-description{}{expected}", cmp.as_str()),
                    match actual {
                        Some(actual) => format!("cargo-description={actual}"),
                        None => "экрана мобилизации нет".to_string(),
                    },
                )
            }
            Assertion::CargoStatIcons(cmp, expected) => {
                let actual = self.mobilization().map(|m| m.stats_icon_count() as i64);

                self.expect(
                    actual.is_some_and(|actual| cmp.test(actual, i64::from(expected))),
                    format!("cargo-stat-icons{}{expected}", cmp.as_str()),
                    match actual {
                        Some(actual) => format!("cargo-stat-icons={actual}"),
                        None => "экрана мобилизации нет".to_string(),
                    },
                )
            }
            Assertion::CargoPortrait(expected) => {
                let actual = self.mobilization().map(|m| m.has_portrait());

                self.expect(
                    actual == Some(expected),
                    format!("cargo-portrait={}", if expected { "yes" } else { "no" }),
                    match actual {
                        Some(true) => "cargo-portrait=yes".to_string(),
                        Some(false) => "cargo-portrait=no".to_string(),
                        None => "экрана мобилизации нет".to_string(),
                    },
                )
            }
            _ => Err("assertion group mismatch".to_string()),
        }
    }
}
