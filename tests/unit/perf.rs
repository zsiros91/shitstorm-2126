use super::*;

#[test]
fn frame_window_reports_average_and_worst_after_the_refresh_interval() {
    let mut window = FrameWindow::default();

    assert!(window.record(0.016).is_none());
    assert!(window.record(0.030).is_none());
    let sample = window.record(0.5).expect("window should be full");

    assert!((sample.worst_ms - 500.0).abs() < 0.01);
    assert!((sample.average_ms - 182.0).abs() < 0.5);
    assert!(
        window.record(0.016).is_none(),
        "a new window starts afterwards"
    );
}

#[test]
fn overlay_text_lists_frame_counts_and_network_state() {
    let frame = FrameSample {
        average_ms: 16.6,
        worst_ms: 30.0,
    };
    let counts = Counts {
        entities: 1200,
        enemies: 56,
        projectiles: 12,
        turrets: 2,
    };
    let net = NetSample {
        rtt_ms: 31.0,
        up_bps: 2048.0,
        down_bps: 10240.0,
        loss_percent: 0.5,
    };

    let online = format_overlay(&frame, &counts, Some(&net));
    assert!(online.contains("ENTITIES 1200"));
    assert!(online.contains("PROJECTILES 12"));
    assert!(online.contains("UP 2.0 KB/S"));
    assert!(online.contains("DOWN 10.0 KB/S"));

    assert!(format_overlay(&frame, &counts, None).ends_with("NET OFFLINE"));
}
