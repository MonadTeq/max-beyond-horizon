//! GNW button press/release state machine — the `*D` picture and activation.
//!
//! Oracle: `origins/max-cpp-port/src/button.c` (`GNW_check_buttons`, `:398-795`) and
//! `button.cpp` (`Button::SetCaption`, `:412-449`; the released label is
//! `Fonts_GoldColor (165,175,199)`, the pressed one `Fonts_DarkOrageColor
//! (5,56,199)`).
//!
//! # Behavior (`button.c`)
//!
//! * the left button goes down **over** a button (`mbuttons & 3`, `:562-644`):
//!   `w->last_click = b`, the `*D` picture is drawn — **no action yet**;
//! * the pointer leaves the button while the button is still held (`:478-503`):
//!   the `*U` picture is drawn again, `last_over` is cleared;
//! * the left button is released **over the pressed button** (`:670-760`):
//!   the release handler runs (`r_func`/`rr_func`) — only now the action happens;
//! * release anywhere else: no action at all.
//!
//! # Port model
//!
//! The state is a press point plus the current pointer:
//!
//! * [`arm`] — LMB down (`MouseClick`): remembers the press origin and the pointer;
//! * [`track`] — `MouseMove`: the pointer follows the cursor, so [`pressed`] shows
//!   the down picture only while the cursor is still over the pressed control;
//! * [`release`] — LMB up: restores the `*U` picture immediately (`button.c:670-760`)
//!   and keeps the release point for the current event, so [`released_in`] can
//!   decide whether the action belongs to the pressed control;
//! * [`advance`] — one drawn frame: ends the one-event activation window.
//!
//! [`pressed`] requires **both** the origin and the current pointer to be inside the
//! rectangle **while the button is held**: leaving the button while held restores the
//! `*U` picture exactly like `button.c:478-503`, and the release restores it as well
//! (a released button never keeps its `*D` picture — the old release pulse lit the
//! up-state caption with the down colours for four frames, which the `caption=…:up`
//! QA assertion caught). [`released_in`] is the activation predicate: the release
//! must be over the control that was pressed.
//!
//! The state is presentation-only: it is not part of the snapshot/CRC. Rendering is
//! single-threaded, so a thread-local is enough and keeps the read side
//! (`draw_image_button` and friends, which have no `App` at hand) unchanged.

use std::cell::Cell;

use max_render::buffer::PixelRect;

/// Activation window of a release: one input event. The visual pressed picture is
/// **not** kept after the button is released (`button.c:670-760` draws `*U` on the
/// release); this window only lets the release handler see the origin while the
/// same event is dispatched.
pub const RELEASE_FRAMES: u8 = 1;

/// Held counter: the button is pressed until the release event.
const HELD: u8 = u8::MAX;

#[derive(Debug, Clone, Copy, Default)]
struct Press {
    /// Point where the left button went down.
    origin_x: i32,
    origin_y: i32,
    /// Current pointer (follows `MouseMove` until the release).
    x: i32,
    y: i32,
    frames: u8,
}

impl Press {
    /// Both the press origin and the current pointer are inside `rect` while the
    /// button is physically held.
    const fn held_over(&self, rect: PixelRect) -> bool {
        self.frames == HELD
            && rect.contains(self.origin_x, self.origin_y)
            && rect.contains(self.x, self.y)
    }
}

thread_local! {
    static PRESS: Cell<Press> = const { Cell::new(Press {
        origin_x: 0,
        origin_y: 0,
        x: 0,
        y: 0,
        frames: 0,
    }) };
}

/// Arms the feedback at `(x, y)`: the left button went down.
pub fn arm(x: i32, y: i32) {
    PRESS.with(|press| {
        press.set(Press {
            origin_x: x,
            origin_y: y,
            x,
            y,
            frames: HELD,
        });
    });
}

/// Follows the cursor while a press is active (`MouseMove`).
///
/// After the release the point is the release point: moving the mouse must not
/// re-press a button ([`release`] already fixed `x`/`y`).
pub fn track(x: i32, y: i32) {
    PRESS.with(|press| {
        let mut state = press.get();

        if state.frames == HELD {
            state.x = x;
            state.y = y;
            press.set(state);
        }
    });
}

/// Ends the hold at `(x, y)`. The `*U` picture is restored immediately; the
/// release point is kept for the current event so the screen can decide whether the
/// action belongs to the pressed button (`button.c:670-760`).
pub fn release(x: i32, y: i32) {
    PRESS.with(|press| {
        let mut state = press.get();

        state.x = x;
        state.y = y;

        // A release without a press (the port receives events from several places,
        // e.g. a menu transition) must not fabricate a button press.
        if state.frames == HELD {
            state.frames = RELEASE_FRAMES;
        } else if state.frames > RELEASE_FRAMES {
            state.frames = RELEASE_FRAMES;
        }

        press.set(state);
    });
}

/// Ends the hold without dragging (`MouseRelease` without coordinates):
/// keeps the last tracked point.
pub fn release_here() {
    PRESS.with(|press| {
        let mut state = press.get();

        if state.frames == HELD {
            state.frames = RELEASE_FRAMES;
        }

        press.set(state);
    });
}

/// Drops the feedback at once (e.g. the screen changed on this click: the pressed
/// picture of the old screen must not light up a same-position button of the new one).
pub fn clear() {
    PRESS.with(|press| press.set(Press::default()));
}

/// One drawn frame: the release activation window shrinks (a held button stays
/// pressed, but its picture is already up after the release).
pub fn advance() {
    PRESS.with(|press| {
        let mut state = press.get();

        if state.frames > 0 && state.frames != HELD {
            state.frames -= 1;
        }

        press.set(state);
    });
}

/// The feedback point (the pointer while held, the release point in the activation
/// window).
pub fn point() -> Option<(i32, i32)> {
    PRESS.with(|press| {
        let state = press.get();

        (state.frames > 0).then_some((state.x, state.y))
    })
}

/// Where the left button went down, if a press/release is still being tracked.
pub fn origin() -> Option<(i32, i32)> {
    PRESS.with(|press| {
        let state = press.get();

        (state.frames > 0).then_some((state.origin_x, state.origin_y))
    })
}

/// Whether the left button is physically held right now (a press without a release).
///
/// The dragging widgets need the physical hold, not the release activation window:
/// the `OptionsMenu` sliders point their value at the cursor for as long as
/// `MOUSE_PRESS_LEFT` is down (`optionsmenu.cpp:486-498`) and the zoom slider does
/// the same on every frame (`game_manager.cpp:6651-6672`). [`released_in`] and
/// [`started_in`] stay true for one event after the release — a drag must not.
pub fn held() -> bool {
    PRESS.with(|press| press.get().frames == HELD)
}

/// Whether the pressed control is `rect` **and** the pointer is still over it.
///
/// `button.c:478-503`: dragging the pointer off a held button restores `*U`; a
/// release restores it immediately (`:670-760`), so the release window is not
/// visible.
pub fn pressed(rect: PixelRect) -> bool {
    PRESS.with(|press| press.get().held_over(rect))
}

/// Whether the current release happened over the control that was pressed.
///
/// The activation predicate of a click: `origin` inside `rect` and the release
/// point inside `rect` (the caller passes the rectangle of the control under the
/// release point). `false` without a tracked press — a plain `MouseRelease`.
pub fn released_in(rect: PixelRect) -> bool {
    PRESS.with(|press| {
        let state = press.get();

        state.frames > 0
            && rect.contains(state.origin_x, state.origin_y)
            && rect.contains(state.x, state.y)
    })
}

/// Whether the press **began** in `rect` (regardless of the current pointer).
///
/// Used by the screens that act on a release and want "the same button was pressed"
/// without asking for the release point again.
pub fn started_in(rect: PixelRect) -> bool {
    PRESS.with(|press| {
        let state = press.get();

        state.frames > 0 && rect.contains(state.origin_x, state.origin_y)
    })
}

#[cfg(test)]
#[path = "press_tests.rs"]
mod tests;
