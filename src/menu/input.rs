use bevy::input::ButtonState;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use bevy::window::CursorMoved;

use crate::gameplay::ActiveGameMode;
use crate::session::SessionCommand;
use crate::states::GameState;

use super::{
    MenuAction, MenuCommand, MenuPage, MenuState, PageAction, activate_menu, cycle_focus, go_back,
    page_fields, pop_field_char, push_field_char,
};

#[allow(clippy::too_many_arguments)]
pub(super) fn menu_keyboard_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut keyboard: MessageReader<KeyboardInput>,
    mut state: ResMut<MenuState>,
    actions: Query<&PageAction>,
    mut next_state: ResMut<NextState<GameState>>,
    mut active_mode: ResMut<ActiveGameMode>,
    mut app_exit: MessageWriter<AppExit>,
    mut session_commands: MessageWriter<SessionCommand>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    if state.focused.is_some() {
        if keys.just_pressed(KeyCode::Escape) {
            state.focused = None;
            return;
        }
        if keys.just_pressed(KeyCode::Tab) {
            cycle_focus(&mut state, shift_pressed(&keys));
            return;
        }
        if enter_pressed(&keys) {
            submit_focused_page(
                &mut state,
                &mut next_state,
                &mut active_mode,
                &mut app_exit,
                &mut session_commands,
                &mut mouse,
            );
            return;
        }

        edit_focused_field(&mut keyboard, &mut state);
        return;
    }

    if keys.just_pressed(KeyCode::Escape) {
        go_back(&mut state);
        return;
    }

    if keys.just_pressed(KeyCode::Tab) {
        if page_fields(state.page).is_empty() {
            return;
        }
        cycle_focus(&mut state, shift_pressed(&keys));
        state.keyboard_active = true;
        return;
    }

    let count = page_action_count(&actions, state.page);
    if count == 0 {
        return;
    }

    if navigation_up(&keys) {
        state.selection = previous_selection(state.selection, count);
        state.keyboard_active = true;
        return;
    }
    if navigation_down(&keys) {
        state.selection = next_selection(state.selection, count);
        state.keyboard_active = true;
        return;
    }

    if confirm_pressed(&keys)
        && let Some(action) = action_at(&actions, state.page, state.selection)
    {
        apply_action(
            action,
            &mut state,
            &mut next_state,
            &mut active_mode,
            &mut app_exit,
            &mut session_commands,
            &mut mouse,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn menu_mouse_input(
    mut cursor_moved: MessageReader<CursorMoved>,
    mut state: ResMut<MenuState>,
    buttons: Query<(&Interaction, &PageAction)>,
    clicks: Query<(&Interaction, &PageAction), Changed<Interaction>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut active_mode: ResMut<ActiveGameMode>,
    mut app_exit: MessageWriter<AppExit>,
    mut session_commands: MessageWriter<SessionCommand>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    let mouse_moved = cursor_moved.read().next().is_some();
    if mouse_moved && state.focused.is_none() {
        state.keyboard_active = false;
    }

    if !state.keyboard_active
        && state.focused.is_none()
        && let Some(action) = buttons.iter().find_map(|(interaction, action)| {
            (*interaction == Interaction::Hovered && action.page == state.page).then_some(*action)
        })
    {
        state.selection = action.order;
    }

    for (interaction, page_action) in &clicks {
        if *interaction != Interaction::Pressed || page_action.page != state.page {
            continue;
        }

        state.selection = page_action.order;
        state.keyboard_active = false;
        if !matches!(page_action.action, MenuAction::FocusField(_)) {
            state.focused = None;
        }

        mouse.reset(MouseButton::Left);
        apply_action(
            page_action.action,
            &mut state,
            &mut next_state,
            &mut active_mode,
            &mut app_exit,
            &mut session_commands,
            &mut mouse,
        );
    }
}

fn edit_focused_field(keyboard: &mut MessageReader<KeyboardInput>, state: &mut MenuState) {
    let Some(field) = state.focused else {
        return;
    };

    let mut changed = false;
    for event in keyboard.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }

        if event.key_code == KeyCode::Backspace {
            changed |= pop_field_char(state, field);
            continue;
        }

        if let Some(text) = &event.text {
            for character in text.chars() {
                changed |= push_field_char(state, field, character);
            }
        }
    }

    if changed {
        state.status.clear();
    }
}

fn submit_focused_page(
    state: &mut MenuState,
    next_state: &mut NextState<GameState>,
    active_mode: &mut ActiveGameMode,
    app_exit: &mut MessageWriter<AppExit>,
    session_commands: &mut MessageWriter<SessionCommand>,
    mouse: &mut ButtonInput<MouseButton>,
) {
    let action = match state.page {
        MenuPage::Join => MenuAction::SubmitJoin,
        MenuPage::Host => MenuAction::SubmitHost,
        MenuPage::Main | MenuPage::Multiplayer => return,
    };

    state.focused = None;
    apply_action(
        action,
        state,
        next_state,
        active_mode,
        app_exit,
        session_commands,
        mouse,
    );
}

#[allow(clippy::too_many_arguments)]
fn apply_action(
    action: MenuAction,
    state: &mut MenuState,
    next_state: &mut NextState<GameState>,
    active_mode: &mut ActiveGameMode,
    app_exit: &mut MessageWriter<AppExit>,
    session_commands: &mut MessageWriter<SessionCommand>,
    mouse: &mut ButtonInput<MouseButton>,
) {
    let Some(command) = activate_menu(state, action) else {
        return;
    };

    match command {
        MenuCommand::StartGame(mode) => {
            active_mode.0 = mode;
            mouse.reset_all();
            next_state.set(GameState::Playing);
        }
        MenuCommand::Host {
            server_name,
            endpoint,
            invite_key,
        } => {
            session_commands.write(SessionCommand::Host {
                server_name,
                endpoint,
                invite_key,
            });
            mouse.reset_all();
        }
        MenuCommand::Join {
            endpoint,
            invite_key,
        } => {
            session_commands.write(SessionCommand::Join {
                endpoint,
                invite_key,
            });
            mouse.reset_all();
        }
        MenuCommand::Exit => {
            app_exit.write(AppExit::Success);
        }
    }
}

fn page_action_count(actions: &Query<&PageAction>, page: MenuPage) -> usize {
    actions.iter().filter(|action| action.page == page).count()
}

fn action_at(actions: &Query<&PageAction>, page: MenuPage, order: usize) -> Option<MenuAction> {
    actions
        .iter()
        .find(|action| action.page == page && action.order == order)
        .map(|action| action.action)
}

fn next_selection(selection: usize, count: usize) -> usize {
    (selection + 1) % count
}

fn previous_selection(selection: usize, count: usize) -> usize {
    (selection + count - 1) % count
}

fn navigation_up(keys: &ButtonInput<KeyCode>) -> bool {
    keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW)
}

fn navigation_down(keys: &ButtonInput<KeyCode>) -> bool {
    keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS)
}

fn enter_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)
}

fn confirm_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    enter_pressed(keys) || keys.just_pressed(KeyCode::Space)
}

fn shift_pressed(keys: &ButtonInput<KeyCode>) -> bool {
    keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)
}
