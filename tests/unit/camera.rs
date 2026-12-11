use bevy::prelude::Vec2;

use super::{
    LOOK_AHEAD, MAX_VIEW_SCALE, VIEW_SCALE, adjusted_view_scale, look_ahead_focus,
    screen_shake_strength,
};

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

#[test]
fn the_camera_leans_toward_the_cursor_up_to_the_look_ahead_limit() {
    let player = Vec2::new(10.0, 20.0);

    let far = look_ahead_focus(player, Some(player + Vec2::new(500.0, 0.0)), false);
    assert!((far - (player + Vec2::new(LOOK_AHEAD, 0.0))).length() < 0.001);

    let near = look_ahead_focus(player, Some(player + Vec2::new(0.0, 10.0)), false);
    assert!((near - (player + Vec2::new(0.0, 10.0))).length() < 0.001);
}

#[test]
fn an_open_inventory_or_missing_cursor_keeps_the_view_on_the_player() {
    let player = Vec2::new(10.0, 20.0);
    let cursor = Some(player + Vec2::new(300.0, 100.0));

    assert_eq!(look_ahead_focus(player, cursor, true), player);
    assert_eq!(look_ahead_focus(player, None, false), player);
    assert_eq!(look_ahead_focus(player, Some(player), false), player);
}
