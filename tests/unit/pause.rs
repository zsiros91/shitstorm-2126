use super::{PauseAction, apply_pause_action};
use crate::states::{GameState, Paused};
use bevy::prelude::*;

#[test]
fn resuming_clears_the_pause_click_before_gameplay_restarts() {
    let mut mouse = ButtonInput::default();
    mouse.press(MouseButton::Left);
    let mut paused = Paused(true);
    let mut next_state = NextState::<GameState>::Unchanged;

    apply_pause_action(
        PauseAction::Resume,
        &mut paused,
        &mut next_state,
        &mut mouse,
    );

    assert!(!paused.0);
    assert!(!mouse.pressed(MouseButton::Left));
}
