//! The input queue of the window: the SDL-free key and event types and the poll loop
//! that turns SDL events into [`WindowInput`] values.
//!
//! Split from `sdl_window` under HR-2.2; behaviour-neutral.

use super::*;

/// A window key in UI terms: `max_app` does not depend on SDL types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKey {
    /// Esc.
    Escape,
    /// Enter / KpEnter.
    Enter,
    /// Tab.
    Tab,
    /// Backspace.
    Backspace,
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// F1 (`GNW_KB_KEY_F1`): focus the last spotted enemy.
    F1,
    /// Printable ASCII character (SDL reports the base layout: `a`, `0`, `.`).
    ///
    /// The numpad `+`/`-` also land here: the oracle's `GNW_KB_KEY_KP_PLUS`/
    /// `GNW_KB_KEY_KP_MINUS` are the ASCII codes `43`/`45` of the printable
    /// `+`/`-` (`input.cpp:185-200`), and the game zooms on both spellings.
    Char(char),
    /// Printable ASCII character with Alt held (`Alt+P` — pause in the game).
    Alt(char),
    /// Any other key (modifiers, F-keys, …).
    Other,
}

/// Window event suitable for a UI loop without leaking SDL types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowInput {
    /// Key press (auto-repeat filtered out).
    Key(WindowKey),
    /// Mouse movement in window pixels.
    MouseMove {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// The second press of a **real double click** (SDL `MouseButtonEvent.clicks >= 2`
    /// inside the hint window, or the 500 ms fallback detector).
    ///
    /// Pushed **immediately before** the matching [`Self::MouseClick`]: the UI attaches
    /// the flag to the press that follows and never treats the marker as a separate
    /// click (a marker without a click is dropped).
    MouseDoubleClick {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Left mouse button press.
    MouseClick {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Left mouse button release (ends the pressed picture, `GNW` `MOUSE_RELEASE`).
    MouseRelease {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Right mouse button press (move order/cancel in the game).
    MouseRightClick {
        /// x coordinate.
        x: i32,
        /// y coordinate.
        y: i32,
    },
    /// Vertical mouse wheel in whole notches (positive = wheel up).
    ///
    /// The SDL float delta is quantized with a remainder, exactly as the oracle
    /// does (`mouse_quantize_wheel_axis`, `origins/max-cpp-port/src/mouse.c:302`), so
    /// high-resolution wheels accumulate into notches instead of losing sub-notch
    /// deltas.
    MouseWheel {
        /// Wheel notches since the previous event (`y` axis).
        notches: i32,
    },
}

/// Translates an SDL key with modifiers: `Alt+<printable>` → [`WindowKey::Alt`]
/// (C++ `GNW_KB_KEY_LALT_P`).
fn window_key_mod(code: Keycode, modifiers: Mod) -> WindowKey {
    let alt = modifiers.intersects(Mod::LALTMOD | Mod::RALTMOD);

    if alt {
        if let raw @ 0x20..=0x7E = code as u32 {
            return WindowKey::Alt(char::from_u32(raw).unwrap_or('?'));
        }
    }

    match code {
        Keycode::Escape => WindowKey::Escape,
        Keycode::Return | Keycode::Return2 | Keycode::KpEnter => WindowKey::Enter,
        Keycode::Tab | Keycode::KpTab => WindowKey::Tab,
        Keycode::Backspace | Keycode::KpBackspace => WindowKey::Backspace,
        Keycode::Up => WindowKey::Up,
        Keycode::Down => WindowKey::Down,
        Keycode::Left => WindowKey::Left,
        Keycode::Right => WindowKey::Right,
        Keycode::PageUp => WindowKey::PageUp,
        Keycode::PageDown => WindowKey::PageDown,
        Keycode::F1 => WindowKey::F1,
        // Numpad `+`/`-` — `GNW_KB_KEY_KP_PLUS`/`GNW_KB_KEY_KP_MINUS`
        // (`input.cpp:199-200`). The oracle's codes for the pair are the ASCII
        // characters (`43` = `+`, `45` = `-`): the printable `+`/`-` keys arrive
        // through `SDL_EVENT_TEXT_INPUT` (`input.cpp:260-272`, `:185-186`) and get
        // the same codes, so both spellings are one key for the game switch
        // (`GameManager_ProcessInput` zooms on them, `game_manager.cpp:5489-5500`).
        // Mapped like `KpEnter` above — onto the shared printable key.
        Keycode::KpPlus => WindowKey::Char('+'),
        Keycode::KpMinus => WindowKey::Char('-'),
        _ => {
            // The basic SDL3 ASCII codes match ASCII (`A = 97`, `_0 = 48`).
            match code as u32 {
                raw @ 0x20..=0x7E => WindowKey::Char(char::from_u32(raw).unwrap_or('?')),
                _ => WindowKey::Other,
            }
        }
    }
}

/// Longest gap between the two presses of a real double click, in milliseconds
/// (owner rule for the QoL direct screen).
///
/// The same value is published to SDL as `SDL_HINT_MOUSE_DOUBLE_CLICK_TIME` before
/// `SDL_Init`, so `SDL_MouseButtonEvent.clicks` counts a repeat inside this window.
pub const DOUBLE_CLICK_TIME_MS: u64 = 500;

/// Position tolerance of the fallback double-click detector, in **frame** pixels.
///
/// SDL's own radius is expressed in window points and is set to the same number;
/// the fallback compares the already converted frame points, so it is independent
/// of the window scale.
pub const DOUBLE_CLICK_RADIUS_FRAME_PX: i32 = 4;

/// A left press as the double-click detector sees it: the SDL event timestamp
/// (converted from SDL's nanoseconds to milliseconds) and the point in logical
/// frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClickSample {
    /// SDL event timestamp in milliseconds (`SDL_GetTicksNS` / 1_000_000).
    pub timestamp: u64,
    /// x coordinate in frame pixels.
    pub x: i32,
    /// y coordinate in frame pixels.
    pub y: i32,
}

/// SDL3 event timestamps are **nanoseconds** (`SDL_CommonEvent.timestamp`,
/// `SDL_GetTicksNS`); the double-click detector compares milliseconds.
pub(crate) fn event_timestamp_ms(timestamp_ns: u64) -> u64 {
    timestamp_ns / 1_000_000
}

/// Whether `press` is the second press of a real double click.
///
/// The primary signal is SDL's click counter: with `SDL_HINT_MOUSE_DOUBLE_CLICK_TIME`
/// (500 ms) and `SDL_HINT_MOUSE_DOUBLE_CLICK_RADIUS` applied, SDL reports
/// `clicks >= 2` only for a repeat inside the window at the same place.
///
/// `clicks == 1` means SDL did not see a repeat. The fallback — the owner's rule —
/// accepts the press anyway when the previous press is at most
/// [`DOUBLE_CLICK_TIME_MS`] old and within [`DOUBLE_CLICK_RADIUS_FRAME_PX`] on both
/// axes, so a stack without a working click counter still gets the QoL behaviour.
pub fn is_double_click(last: Option<ClickSample>, press: ClickSample, clicks: u8) -> bool {
    if clicks >= 2 {
        return true;
    }

    last.is_some_and(|last| {
        press.timestamp.saturating_sub(last.timestamp) <= DOUBLE_CLICK_TIME_MS
            && (press.x - last.x).abs() <= DOUBLE_CLICK_RADIUS_FRAME_PX
            && (press.y - last.y).abs() <= DOUBLE_CLICK_RADIUS_FRAME_PX
    })
}

/// Publishes the double-click hints to SDL — call it **before** `SDL_Init`, so
/// every window of the process computes `SDL_MouseButtonEvent.clicks` with the
/// owner's 500 ms window.
///
/// The radius hint uses the fallback tolerance: SDL counts it in window points,
/// the fallback in frame pixels, and both cover a small hand jitter without
/// reaching a neighbouring map cell.
pub(crate) fn set_double_click_hints() {
    // `SDL_SetHint` is safe before `SDL_Init`.
    sdl3::hint::set(
        "SDL_MOUSE_DOUBLE_CLICK_TIME",
        &DOUBLE_CLICK_TIME_MS.to_string(),
    );
    sdl3::hint::set(
        "SDL_MOUSE_DOUBLE_CLICK_RADIUS",
        &DOUBLE_CLICK_RADIUS_FRAME_PX.to_string(),
    );
}

/// `mouse_quantize_wheel_axis` (`origins/max-cpp-port/src/mouse.c:302`) — keeps the
/// sub-notch part of a wheel delta across events and returns whole notches.
///
/// SDL reports wheel deltas as floats; the oracle accumulates them and truncates
/// toward zero, so a high-resolution wheel produces notches at the right rate
/// instead of losing every sub-notch delta.
pub fn quantize_wheel_axis(delta: f32, remainder: &mut f32) -> i32 {
    *remainder += delta;
    let notches = remainder.trunc() as i32;
    *remainder -= notches as f32;

    notches
}

/// `Alt+Enter` / `Alt+KpEnter` — the fullscreen shortcut of the C++ oracle
/// (`input.cpp:307-310` → `Svga_ToggleFullscreen`).
///
/// Handled in [`SdlWindow::poll_input`] as a presentation action: it is not
/// forwarded to the UI as a key, so a menu cannot interpret it as `Enter`.
pub fn is_toggle_fullscreen_shortcut(code: Keycode, modifiers: Mod) -> bool {
    let alt = modifiers.intersects(Mod::LALTMOD | Mod::RALTMOD);

    alt && matches!(code, Keycode::Return | Keycode::Return2 | Keycode::KpEnter)
}

/// Maps a window point to the logical coordinates the current screen expects.
///
/// A native 640×480 menu centered in a wide HD frame receives its own
/// coordinates ([`ScreenGeometry::window_to_centered_frame`]); every other
/// screen maps to the window's logical frame ([`ScreenGeometry::window_to_frame`]).
/// Keeping both mappings here means the polled events and
/// [`SdlWindow::window_to_frame`] can never disagree.
pub(crate) fn map_window_point(
    geometry: ScreenGeometry,
    input_frame: Option<(u32, u32)>,
    x: i32,
    y: i32,
) -> Option<(i32, i32)> {
    match input_frame {
        Some((width, height)) => geometry.window_to_centered_frame(x, y, width, height),
        None => geometry.window_to_frame(x, y),
    }
}

impl SdlWindow {
    /// Polls the event queue and returns the events to the UI layer.
    ///
    /// Mouse coordinates are translated from window points to the logical frame
    /// through [`Self::window_to_frame`] (points → pixels → frame): at 150% DPI a
    /// click in a 640×480-point window still arrives at the UI as a 640×480-frame
    /// point. A click on a black bar outside the frame yields `(-1, -1)` — the UI
    /// ignores it.
    ///
    /// `running == false` means the window was closed (`Quit`); Esc does **not** close
    /// the window at this level — the UI decides itself (in the menu — exit, in a subscreen —
    /// back). For the old "Esc closes the window" behavior there is [`Self::poll`].
    ///
    /// `Alt+Enter` toggles fullscreen here (presentation only, the oracle's
    /// `Svga_ToggleFullscreen`) and does not reach the UI as a key. Focus,
    /// minimize, occlusion, resize, DPI and monitor changes update the
    /// presentation state/geometry only.
    pub fn poll_input(&mut self) -> (bool, Vec<WindowInput>) {
        let mut running = true;
        let mut inputs = Vec::new();
        // The window may have been resized since the previous frame — update the layout before
        // recomputing the mouse coordinates.
        self.refresh_layout();
        let mut geometry = self.geometry;
        let input_frame = self.input_frame;
        // Drain the queue first: the iterator borrows `self.events`, while the
        // handlers below need `&mut self` (fullscreen toggle, layout refresh).
        let events: Vec<sdl3::event::Event> = self.events.poll_iter().collect();

        for event in events {
            match event {
                sdl3::event::Event::Quit { .. } => running = false,
                sdl3::event::Event::KeyDown {
                    keycode: Some(code),
                    repeat: false,
                    keymod,
                    ..
                } if is_toggle_fullscreen_shortcut(code, keymod) => {
                    if let Err(error) = self.toggle_fullscreen() {
                        eprintln!("SDL: {error}");
                    }
                    geometry = self.geometry;
                }
                sdl3::event::Event::KeyDown {
                    keycode: Some(code),
                    repeat: false,
                    keymod,
                    ..
                } => inputs.push(WindowInput::Key(window_key_mod(code, keymod))),
                sdl3::event::Event::MouseMotion { x, y, .. } => {
                    let (x, y) =
                        map_window_point(geometry, input_frame, x.round() as i32, y.round() as i32)
                            .unwrap_or((-1, -1));
                    inputs.push(WindowInput::MouseMove { x, y });
                }
                sdl3::event::Event::MouseButtonDown {
                    timestamp,
                    mouse_btn: MouseButton::Left,
                    clicks,
                    x,
                    y,
                    ..
                } => {
                    let (x, y) =
                        map_window_point(geometry, input_frame, x.round() as i32, y.round() as i32)
                            .unwrap_or((-1, -1));

                    // The QoL marker precedes the press it belongs to, so the UI sees
                    // the flag before it arms the click (`WindowInput::MouseDoubleClick`).
                    if x >= 0 && y >= 0 {
                        // SDL3 timestamps are nanoseconds (`SDL_CommonEvent.timestamp`,
                        // `SDL_GetTicksNS`); the detector compares milliseconds.
                        let press = ClickSample {
                            timestamp: event_timestamp_ms(timestamp),
                            x,
                            y,
                        };

                        if is_double_click(self.last_click, press, clicks) {
                            inputs.push(WindowInput::MouseDoubleClick { x, y });
                        }

                        self.last_click = Some(press);
                    }

                    inputs.push(WindowInput::MouseClick { x, y });
                }
                sdl3::event::Event::MouseButtonDown {
                    mouse_btn: MouseButton::Right,
                    x,
                    y,
                    ..
                } => {
                    let (x, y) =
                        map_window_point(geometry, input_frame, x.round() as i32, y.round() as i32)
                            .unwrap_or((-1, -1));
                    inputs.push(WindowInput::MouseRightClick { x, y });
                }
                sdl3::event::Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    let (x, y) =
                        map_window_point(geometry, input_frame, x.round() as i32, y.round() as i32)
                            .unwrap_or((-1, -1));
                    inputs.push(WindowInput::MouseRelease { x, y });
                }
                // Mouse wheel — `mouse_add_wheel_event` (`origins/max-cpp-port/src/mouse.c:312`):
                // a float delta is quantized into notches with a remainder, so a
                // high-resolution wheel accumulates sub-notch deltas.
                sdl3::event::Event::MouseWheel { y, .. } => {
                    let notches = quantize_wheel_axis(y, &mut self.wheel_remainder);

                    if notches != 0 {
                        inputs.push(WindowInput::MouseWheel { notches });
                    }
                }
                // P4 (TC-1107), 1.4.2: alt-tab/minimize/restore do not stop the loop.
                // Presentation state only; the geometry is refreshed when the
                // drawable or the display changes. An explicit branch so that the
                // behavior is visible and covered by the tests.
                sdl3::event::Event::Window { win_event, .. } => {
                    match win_event {
                        WindowEvent::FocusLost => {
                            self.presentation.focus_lost();
                            eprintln!(
                                "SDL: Р С•Р С”Р Р…Р С• Р С—Р С•РЎвЂљР ВµРЎР‚РЎРЏР В»Р С• РЎвЂћР С•Р С”РЎС“РЎРѓ РІР‚вЂќ РЎвЂ Р С‘Р С”Р В» Р С‘ РЎРѓР С‘Р СРЎС“Р В»РЎРЏРЎвЂ Р С‘РЎРЏ Р С—РЎР‚Р С•Р Т‘Р С•Р В»Р В¶Р В°РЎР‹РЎвЂљРЎРѓРЎРЏ, \
                                 Р С”Р В°Р Т‘РЎР‚ Р Р…Р Вµ РЎР‚Р С‘РЎРѓРЎС“Р ВµРЎвЂљРЎРѓРЎРЏ РЎвЂљР С•Р В»РЎРЉР С”Р С• Р С—РЎР‚Р С‘ РЎРѓР Р†Р С•РЎР‚Р В°РЎвЂЎР С‘Р Р†Р В°Р Р…Р С‘Р С‘"
                            );
                        }
                        WindowEvent::FocusGained => {
                            self.presentation.focus_gained();
                            // A focused window is visible: do not stay in the
                            // "occluded" state if the expose event was missed.
                            self.presentation.exposed();
                            eprintln!("SDL: РЎвЂћР С•Р С”РЎС“РЎРѓ Р Р†Р С•Р В·Р Р†РЎР‚Р В°РЎвЂ°РЎвЂР Р… РІР‚вЂќ Р С”Р В°Р Т‘РЎР‚ Р С—Р ВµРЎР‚Р ВµРЎР‚Р С‘РЎРѓР С•Р Р†РЎвЂ№Р Р†Р В°Р ВµРЎвЂљРЎРѓРЎРЏ");
                        }
                        WindowEvent::Minimized | WindowEvent::Hidden => {
                            self.presentation.minimized();
                            eprintln!("SDL: Р С•Р С”Р Р…Р С• РЎРѓР Р†РЎвЂРЎР‚Р Р…РЎС“РЎвЂљР С•/РЎРѓР С”РЎР‚РЎвЂ№РЎвЂљР С• РІР‚вЂќ Р С”Р В°Р Т‘РЎР‚РЎвЂ№ Р Р…Р Вµ Р Р†РЎвЂ№Р Р†Р С•Р Т‘РЎРЏРЎвЂљРЎРѓРЎРЏ");
                        }
                        WindowEvent::Restored
                        | WindowEvent::Exposed
                        | WindowEvent::Shown
                        | WindowEvent::Maximized => {
                            self.presentation.restored();
                            self.presentation.exposed();
                        }
                        WindowEvent::Occluded => self.presentation.occluded(),
                        WindowEvent::Resized(..)
                        | WindowEvent::PixelSizeChanged(..)
                        | WindowEvent::DisplayChanged(..) => {
                            self.refresh_layout();
                            geometry = self.geometry;
                        }
                        WindowEvent::EnterFullscreen => self.fullscreen.observe(true),
                        WindowEvent::LeaveFullscreen => {
                            self.fullscreen.observe(false);
                            self.refresh_layout();
                            geometry = self.geometry;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        (running, inputs)
    }

    /// Polls the event queue.
    ///
    /// Returns `false` when it is time to close the window (window close or Esc).
    /// This is the former behavior of `--connect --sdl`; the UI loop uses
    /// [`Self::poll_input`] to handle Esc as navigation.
    pub fn poll(&mut self) -> bool {
        let (running, inputs) = self.poll_input();

        running
            && !inputs
                .iter()
                .any(|input| matches!(input, WindowInput::Key(WindowKey::Escape)))
    }
}

/// P4 (TC-1107): window events that carry no input and must not
/// stop the loop — focus loss/gain (alt-tab), minimize,
/// restore, show/hide/redraw, cursor enter/leave.
///
/// With them the window stays alive: `poll_input` returns `running = true`, and
/// the next frame is drawn as usual. An explicit predicate — so that this behavior
/// is visible in the code and is checked by a test without a real window.
pub fn window_event_is_input_neutral(event: WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::FocusLost
            | WindowEvent::FocusGained
            | WindowEvent::Minimized
            | WindowEvent::Restored
            | WindowEvent::Maximized
            | WindowEvent::Shown
            | WindowEvent::Hidden
            | WindowEvent::Exposed
            | WindowEvent::Occluded
            | WindowEvent::MouseEnter
            | WindowEvent::MouseLeave
    )
}
