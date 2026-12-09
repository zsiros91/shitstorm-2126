use super::{LeavePrompt, PauseAction, apply_pause_action};
use crate::session::SessionState;
use crate::states::{GameState, Paused};
use bevy::prelude::*;

#[test]
fn resuming_clears_the_pause_click_before_gameplay_restarts() {
    let mut mouse = ButtonInput::default();
    mouse.press(MouseButton::Left);
    let mut paused = Paused(true);
    let mut leave = LeavePrompt(true);
    let mut session = SessionState::default();
    let mut next_state = NextState::<GameState>::Unchanged;

    apply_pause_action(
        PauseAction::Resume,
        &mut paused,
        &mut leave,
        &mut session,
        &mut next_state,
        &mut mouse,
    );

    assert!(!paused.0);
    assert!(!leave.0);
    assert!(!mouse.pressed(MouseButton::Left));
}

#[test]
fn pause_actions_round_trip_through_their_order() {
    for action in [PauseAction::Resume, PauseAction::QuitToMenu] {
        assert_eq!(PauseAction::from_order(action.order()), action);
    }
    assert_eq!(PauseAction::Resume.order(), 0);
    assert_eq!(PauseAction::QuitToMenu.order(), PauseAction::COUNT - 1);
}
