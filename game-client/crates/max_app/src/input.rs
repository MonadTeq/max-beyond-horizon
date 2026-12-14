//! Pointer and button input state of the UI loop.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Remembers the mouse position for edge scrolling (`MouseMove`).
    pub fn note_mouse_move(&mut self, x: i32, y: i32) {
        if x < 0 || y < 0 {
            self.scroll.clear_pointer();
        } else {
            self.scroll.set_pointer(x, y);
        }
    }
    /// LMB click: with `click_scroll` enables the "hold" for scrolling.
    pub fn note_mouse_click(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 {
            self.scroll.press(x, y);
        }
    }
    /// Arms the GNW press state of a left button press (`MouseClick`).
    ///
    /// `button.c:562-644`: the pressed picture appears while the pointer is held over
    /// the button — the action itself runs only on the release
    /// ([`crate::press::released_in`], `button.c:670-760`).
    pub fn note_button_press(&mut self, x: i32, y: i32) {
        if x >= 0 && y >= 0 {
            crate::press::arm(x, y);
        }
    }
    /// `MouseMove`: the pressed picture follows the cursor
    /// (`button.c:478-503` — leaving the button restores `*U`).
    pub fn track_button_pointer(&mut self, x: i32, y: i32) {
        crate::press::track(x, y);
    }
    /// Left button release at `(x, y)`: ends the hold and starts the release pulse.
    pub fn release_button_press_at(&mut self, x: i32, y: i32) {
        crate::press::release(x, y);
    }
    /// Remembers the double-click marker of the window layer for the press that
    /// follows (`InputEvent::MouseDoubleClick`).
    ///
    /// `x`/`y` are frame pixels of the second press: a real double click is two
    /// left presses at the same place no more than 500 ms apart — the SDL click
    /// counter (`SDL_HINT_MOUSE_DOUBLE_CLICK_TIME`) or the window layer's fallback
    /// decides that. The session turns the marker into the QoL direct screen
    /// ([`App::open_double_click_menu`]) and never adds it to the log or a frame.
    pub fn note_double_click(&mut self, x: i32, y: i32) {
        self.hud_mut().note_double_click(x, y);
    }
    /// Takes the double-click marker for the left press at `(x, y)`: the press
    /// consumes it, so a marker of another point is dropped.
    pub fn take_double_click(&mut self, x: i32, y: i32) -> bool {
        self.hud_mut().take_double_click(x, y)
    }
    /// Left button release without a coordinate (an input source that only reports
    /// the event): keeps the last tracked pointer.
    pub fn release_button_press(&mut self) {
        crate::press::release_here();
    }
    /// Drops the press feedback immediately (the click changed the screen).
    pub fn clear_button_press(&mut self) {
        crate::press::clear();
    }
    /// The pressed point, if the feedback is still visible (for tests/frames).
    pub fn button_press(&self) -> Option<(i32, i32)> {
        crate::press::point()
    }
    /// One drawn frame: shrinks the release pulse.
    pub fn advance_button_press(&self) {
        crate::press::advance();
    }
    /// Scroll state (pointer/hold) — for tests and the live UI.
    pub fn scroll_state(&self) -> &scroll::ScrollState {
        &self.scroll
    }
    /// One frame of edge scrolling — a port of `GameManager_ProcessInput` →
    /// `GameManager_SetGridOffset` → `GameManager_ScrollMainMapView`.
    ///
    /// Returns the camera shift in screen pixels, if any. The shift
    /// is applied to [`App::viewport`] by the same function
    /// [`Viewport::scroll_by_screen`] as the rest of the mouse input, so clicks
    /// after scrolling hit the same cells.
    ///
    /// `click_scroll`: with `true` the map moves only while the LMB is "held"
    /// (`GameManager_SetGridOffset`, `game_manager.cpp:6352`); with `false` — on
    /// hover. `quick_scroll` — "Scroll Speed" (`GridStepLevel`,
    /// `game_manager.cpp:1711`).
    pub fn update_scroll(&mut self, dt: f32) -> Option<(i32, i32)> {
        self.scroll.tick(dt);

        let (width, height) = self.wide_layout().frame_size();
        let (dx, dy) = self.scroll.step_in(
            dt,
            self.preferences.click_scroll,
            self.preferences.quick_scroll,
            width as i32,
            height as i32,
        )?;

        if dx == 0 && dy == 0 {
            return None;
        }

        let before = self.viewport.center();
        self.viewport.scroll_by_screen(dx, dy);

        // `GameManager_ScrollMainMapView` returns `false` if the map boundaries
        // did not change; at the map edge the step is not counted as scrolling.
        if self.viewport.center() == before {
            return None;
        }

        // A real scroll is a `MAP_VIEW_SCROLL` update: the command popup closes
        // (`GameManager_DeinitPopupButtons`, `game_manager.cpp:1769`).
        self.deinit_popup_buttons();

        Some((dx, dy))
    }
}
