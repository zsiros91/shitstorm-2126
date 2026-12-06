use super::{MAX_VIEW_SCALE, VIEW_SCALE, adjusted_view_scale};

#[test]
fn wheel_adjusts_zoom_within_limits() {
    assert!(adjusted_view_scale(VIEW_SCALE, -1.0) > VIEW_SCALE);
    assert!(adjusted_view_scale(MAX_VIEW_SCALE, 1.0) < MAX_VIEW_SCALE);
    assert_eq!(adjusted_view_scale(MAX_VIEW_SCALE, -1.0), MAX_VIEW_SCALE);
    assert_eq!(adjusted_view_scale(VIEW_SCALE, 1.0), VIEW_SCALE);
}
