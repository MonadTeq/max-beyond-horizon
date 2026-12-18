//! Layers 2–4 of the QA strategy (`qa/plans/qa-plan.md`): the scripted
//! UI driver, manual game recording and golden frames — without SDL, a window or the network.
//!
//! | Module | What it does |
//! |---|---|
//! | [`script`] | `.qa` script parser: line → [`script::Command`] |
//! | [`runner`] | executor: the same `InputEvent`s as the mouse/keyboard, frames to PNG, asserts |
//! | [`recorder`] | records a manual game into a `.qa` script (`--ui --record`) |
//! | [`png`] | PNG codec and per-pixel comparison (no external crates) |
//! | [`saves`] | the `qa/saves/` fixture bank: manifest schema v1, recipe writes, state digest |
//!
//! The entry points are the `max_app` examples:
//!
//! ```sh
//! # layer 2: run a scenario, get log.txt + PNG (SDL not needed)
//! cargo run -p max_app --no-default-features --example qa_run -- qa/scripts/sp-full.qa ../qa/out/sp-full
//!
//! # layer 3: compare frames with the references (threshold 1% of pixels, Δ > 30)
//! cargo run -p max_app --no-default-features --example qa_golden_check -- ../qa/out/visual-screens qa/golden
//!
//! # layer 2.5: record a manual game into .qa (from game-client/; GUI — default)
//! cargo run -p max_app -- --ui --record ../qa/scripts/my.qa
//! ```
//!
//! Why this is possible without a window: the screens and the `max_app` game loop are pure
//! functions of [`crate::ui::InputEvent`] (`Screen::handle_input`,
//! `ui::handle_session_input`, `local::App::local_update`). The driver holds the same
//! `App`/`Screen`/`UiContext` as `main.rs` and runs the same game loop,
//! so the script exercises the real player path, not workaround calls.

mod ai_observe;
mod ai_report;
pub mod png;
pub mod recorder;
pub mod runner;
pub mod saves;
pub mod script;
pub(crate) mod trace;

pub use png::{compare, FrameDiff, Image};
pub use recorder::{RecordContext, Recorder, DEFAULT_PAUSE_CAP};
pub use runner::{QaConfig, QaReport, QaRunner};
pub use saves::{SaveFacts, SaveFixture, SavesManifest};
pub use script::{
    parse_script, Assertion, Cmp, Command, MenuTarget, PhaseName, ScreenName, SetupAction, Step,
    UpgradeCommand, FRAME_HEIGHT, FRAME_WIDTH,
};

/// Deterministic join-list roster of the transport-free QA/golden driver.
pub(crate) fn fixture_hosts() -> Vec<crate::networkmenu::LobbyHost> {
    use crate::net::DirectEndpoint;
    use crate::networkmenu::LobbyHost;

    vec![
        LobbyHost::fixture(
            "QA Skirmish",
            1,
            2,
            DirectEndpoint {
                host: "127.0.0.1".to_string(),
                port: 31_554,
            },
        ),
        LobbyHost::fixture(
            "QA Duel",
            2,
            2,
            DirectEndpoint {
                host: "127.0.0.1".to_string(),
                port: 31_555,
            },
        ),
    ]
}
