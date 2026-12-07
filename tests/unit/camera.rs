use super::{MAX_VIEW_SCALE, VIEW_SCALE, adjusted_view_scale, screen_shake_strength};

#[test]
fn low_trauma_still_produces_visible_shake() {
    assert!(screen_shake_strength(0.05) > 0.1);
    assert_eq!(screen_shake_strength(1.0), 3.0);
}

#[test]
fn wheel_adjusts_zoom_within_limits() {
    assert!(adjusted_view_scale(VIEW_SCALE, -1.0) > VIEW_SCALE);
    assert!(adjusted_view_scale(MAX_VIEW_SCALE, 1.0) < MAX_VIEW_SCALE);
    assert_eq!(adjusted_view_scale(MAX_VIEW_SCALE, -1.0), MAX_VIEW_SCALE);
    assert_eq!(adjusted_view_scale(VIEW_SCALE, 1.0), VIEW_SCALE);
}
