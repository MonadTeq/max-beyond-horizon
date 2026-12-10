use super::*;

/// A synthetic snapshot — the arithmetic of the derived rates.
#[test]
fn the_derived_rates_are_zero_safe_and_use_the_measured_period() {
    let empty = NetFrameStats::default();
    assert_eq!(empty.fps(), 0.0);
    assert_eq!(empty.frame_ms(), 0.0);
    assert_eq!(empty.work_ms(), 0.0);

    let stats = NetFrameStats {
        frames: 61,
        elapsed_ns: 1_000_000_000,
        tick: MeterStats {
            count: 61,
            total_ns: 610_000_000,
            ..MeterStats::default()
        },
        render: MeterStats {
            count: 61,
            total_ns: 305_000_000,
            ..MeterStats::default()
        },
        send: MeterStats {
            count: 61,
            total_ns: 61_000_000,
            ..MeterStats::default()
        },
        ..NetFrameStats::default()
    };

    // 60 intervals over one second.
    assert!((stats.fps() - 60.0).abs() < 0.001, "{}", stats.fps());
    assert!((stats.frame_ms() - 16.666_667).abs() < 0.001);
    // 10 + 5 + 1 ms of work per frame.
    assert!(
        (stats.work_ms() - 16.0).abs() < 0.001,
        "{}",
        stats.work_ms()
    );
}

/// The probe records the four phases and formats one `NETPROF:` line.
#[test]
fn the_summary_reports_the_phases_and_the_frame_rate() {
    // The probe shares `profile::enabled`; force it so the test does not depend
    // on the environment of the runner.
    crate::profile::enable();

    {
        let _pump = phase(Phase::Pump);
    }
    {
        let _tick = phase(Phase::Tick);
    }
    {
        let _render = phase(Phase::Render);
    }
    {
        let _send = phase(Phase::Send);
    }
    {
        let _present = phase(Phase::Present);
    }
    note_frame();
    note_frame();

    let snapshot = snapshot();
    assert!(snapshot.frames >= 2, "{snapshot:?}");
    assert!(snapshot.pump.count >= 1, "{snapshot:?}");
    assert!(snapshot.tick.count >= 1, "{snapshot:?}");
    assert!(snapshot.render.count >= 1, "{snapshot:?}");
    assert!(snapshot.send.count >= 1, "{snapshot:?}");
    assert!(snapshot.present.count >= 1, "{snapshot:?}");

    let text = summary();
    for field in [
        "NETPROF: frames=",
        "fps=",
        "frame_avg=",
        "work_avg=",
        "pump_avg=",
        "tick_avg=",
        "render_avg=",
        "present_avg=",
        "send_avg=",
        "cpu_avg=",
        "ram=",
        "mode=",
    ] {
        assert!(text.contains(field), "missing {field}: {text}");
    }
}

/// The line names the driver that fed the probe (`mode=local|network`).
#[test]
fn the_summary_carries_the_session_mode() {
    crate::profile::enable();

    set_mode(SessionMode::Local);
    let local = summary();
    assert!(local.ends_with("mode=local"), "{local}");

    set_mode(SessionMode::Network);
    let network = summary();
    assert!(network.ends_with("mode=network"), "{network}");
}
