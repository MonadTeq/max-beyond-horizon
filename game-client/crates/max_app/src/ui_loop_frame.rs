//! The drawn frame of the SDL menu loop: 1:1 → HD → present.
//!
//! Split from `ui_loop` under HR-2.2; behaviour-neutral. The local phase probe
//! (`MAX_NET_PROFILE=1`) times the drawing and the nested present here, so the
//! local `render`/`present` figures come from the same phases as the network
//! driver's `SessionFrame::render`.

use super::*;
use max_render::buffer::RgbaBuffer;

/// Renders and presents one drawn frame of the menu loop.
///
/// `hd_session` — a session frame in the HD mode is built at `640·S × 480·S` by
/// `render_session_hd`; the 1:1 frame would be discarded, so it is not built
/// (that halves the CPU cost of an HD frame). `Screen::render` has exactly one
/// side effect — it steps the button-press pulse (`press::advance`) — which is
/// kept for the HD path so the interface timing is identical to the 1:1 path.
pub(crate) fn present_frame(
    presentation: &mut WindowPresentation,
    screen: &Screen,
    app: &App,
    ctx: &UiContext,
    buffer: &mut RgbaBuffer,
    hd_session: bool,
) -> Result<()> {
    // Local phase probe: the drawing phase of this frame (observation only).
    let _render = max_app::net::perf::phase(max_app::net::perf::Phase::Render);

    if hd_session {
        max_app::press::advance();
    } else {
        presentation.begin_ui_capture();
        screen.render(buffer, ctx.view(Some(app)));
        presentation.end_ui_capture();
    }

    presentation.render_hd(screen, ctx.view(Some(app)), buffer);

    {
        // Nested in `render`: `render - present` is the drawing cost.
        let _present = max_app::net::perf::phase(max_app::net::perf::Phase::Present);
        presentation.present(buffer, bloom_regions_for(screen, app))?;
    }

    max_app::net::perf::note_drawn_frame();

    Ok(())
}
