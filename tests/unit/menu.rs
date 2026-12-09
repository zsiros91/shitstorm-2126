use std::net::SocketAddr;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::window::CursorMoved;

use crate::gameplay::{ActiveGameMode, GameMode};
use crate::session::{InviteKey, SessionCommand};
use crate::states::GameState;

use super::{
    MAIN_ACTIONS, MenuAction, MenuCommand, MenuField, MenuPage, MenuState, PageAction,
    activate_menu, parse_invite_key, parse_join_address, pop_field_char, push_field_char,
};

fn menu_app() -> App {
    let mut app = App::new();
    app.add_message::<KeyboardInput>()
        .add_message::<CursorMoved>()
        .add_message::<AppExit>()
        .add_message::<SessionCommand>()
        .init_resource::<MenuState>()
        .init_resource::<ActiveGameMode>()
        .insert_resource(NextState::<GameState>::Unchanged)
        .insert_resource(ButtonInput::<MouseButton>::default())
        .insert_resource(ButtonInput::<KeyCode>::default());
    app
}

fn spawn_page_actions(app: &mut App, page: MenuPage, actions: &[MenuAction]) {
    for (order, action) in actions.iter().enumerate() {
        app.world_mut().spawn(PageAction {
            page,
            order,
            action: *action,
        });
    }
}

#[test]
fn main_menu_options_are_in_requested_order() {
    let labels = MAIN_ACTIONS.map(|action| action.label());
    assert_eq!(labels, ["SURVIVAL", "MULTIPLAYER", "SETTINGS", "EXIT"]);
}

#[test]
fn keyboard_navigation_wraps_and_marks_keyboard_active() {
    let mut app = menu_app();
    app.add_systems(Update, super::input::menu_keyboard_input);
    spawn_page_actions(&mut app, MenuPage::Main, &MAIN_ACTIONS);

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    app.update();

    let state = app.world().resource::<MenuState>();
    assert_eq!(state.selection, MAIN_ACTIONS.len() - 1);
    assert!(state.keyboard_active);
}

#[test]
fn typing_goes_to_the_focused_field() {
    let mut app = menu_app();
    app.add_systems(Update, super::input::menu_keyboard_input);
    {
        let mut state = app.world_mut().resource_mut::<MenuState>();
        state.page = MenuPage::Join;
        state.focused = Some(MenuField::JoinAddress);
    }

    app.world_mut().write_message(KeyboardInput {
        key_code: KeyCode::KeyA,
        logical_key: Key::Character("a".into()),
        state: ButtonState::Pressed,
        text: Some("a".into()),
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();

    assert_eq!(
        app.world().resource::<MenuState>().join_address,
        "a".to_string()
    );
}

#[test]
fn enter_submits_the_focused_join_field() {
    let mut app = menu_app();
    app.add_systems(Update, super::input::menu_keyboard_input);
    {
        let mut state = app.world_mut().resource_mut::<MenuState>();
        state.page = MenuPage::Join;
        state.focused = Some(MenuField::JoinAddress);
        state.join_address = "192.168.1.10".to_string();
        state.join_invite_key = "squad passphrase".to_string();
    }

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.update();

    let state = app.world().resource::<MenuState>();
    assert_eq!(state.page, MenuPage::Join);
    let commands = app
        .world()
        .resource::<Messages<SessionCommand>>()
        .iter_current_update_messages()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        commands,
        vec![SessionCommand::Join {
            endpoint: "192.168.1.10:7777".parse().unwrap(),
            invite_key: InviteKey("squad passphrase".to_string()),
        }]
    );
}

#[test]
fn clicking_survival_consumes_the_click_and_starts_gameplay() {
    let mut app = menu_app();
    app.add_systems(Update, super::input::menu_mouse_input);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.world_mut().spawn((
        Button,
        Interaction::Pressed,
        PageAction {
            page: MenuPage::Main,
            order: 0,
            action: MenuAction::StartGame(GameMode::Survival),
        },
    ));

    app.update();

    assert!(
        !app.world()
            .resource::<ButtonInput<MouseButton>>()
            .pressed(MouseButton::Left)
    );
    assert!(matches!(
        app.world().resource::<NextState<GameState>>(),
        NextState::Pending(GameState::Playing)
    ));
    assert_eq!(
        app.world().resource::<ActiveGameMode>().0,
        GameMode::Survival
    );
}

#[test]
fn host_action_opens_a_lobby_with_the_validated_endpoint() {
    let mut state = MenuState {
        page: MenuPage::Host,
        server_name: "Dustwind".to_string(),
        host_invite_key: "host passphrase".to_string(),
        host_address: "192.168.1.10".to_string(),
        host_port: "7777".to_string(),
        ..default()
    };

    let command = activate_menu(&mut state, MenuAction::SubmitHost);

    assert_eq!(
        command,
        Some(MenuCommand::Host {
            server_name: "Dustwind".to_string(),
            endpoint: "192.168.1.10:7777".parse().unwrap(),
            invite_key: InviteKey("host passphrase".to_string()),
        })
    );
    assert_eq!(state.page, MenuPage::Host);
    assert!(state.status.is_empty());
}

#[test]
fn host_action_rejects_invalid_fields_without_entering_the_lobby() {
    let mut state = MenuState {
        page: MenuPage::Host,
        server_name: "Dustwind".to_string(),
        host_invite_key: "ab".repeat(32),
        host_address: "192.168.1.10".to_string(),
        host_port: "0".to_string(),
        ..default()
    };

    assert!(activate_menu(&mut state, MenuAction::SubmitHost).is_none());

    assert_eq!(state.page, MenuPage::Host);
    assert_eq!(state.status, "INVALID PORT (1-65535)");
}

#[test]
fn host_action_requires_a_non_empty_invite_key() {
    let mut state = MenuState {
        page: MenuPage::Host,
        server_name: "Dustwind".to_string(),
        host_address: "192.168.1.10".to_string(),
        host_port: "7777".to_string(),
        ..default()
    };

    assert!(activate_menu(&mut state, MenuAction::SubmitHost).is_none());
    assert_eq!(state.status, "ENTER AN INVITE KEY");
}

#[test]
fn join_address_defaults_to_the_default_port() {
    assert_eq!(
        parse_join_address("192.168.1.10"),
        Ok(SocketAddr::from(([192, 168, 1, 10], 7777)))
    );
    assert_eq!(parse_join_address(""), Err("ENTER A SERVER IP ADDRESS"));
    assert_eq!(
        parse_join_address("not-an-ip"),
        Err("INVALID ADDRESS (USE IP OR IP:PORT)")
    );
}

#[test]
fn invite_key_accepts_any_non_empty_string() {
    let long_key = "é mixed ! invite key ".repeat(128);
    assert_eq!(parse_invite_key(&long_key), Ok(InviteKey(long_key)));
    assert_eq!(
        parse_invite_key(" spaces and symbols !@#$ "),
        Ok(InviteKey(" spaces and symbols !@#$ ".to_string()))
    );
    assert_eq!(parse_invite_key(""), Err("INVITE KEY CANNOT BE EMPTY"));
}

#[test]
fn multiplayer_fields_filter_unsupported_text() {
    let mut state = MenuState::default();

    for character in "192.168.1.10:7777".chars() {
        push_field_char(&mut state, MenuField::JoinAddress, character);
    }
    for character in "Dustwind! Junction".chars() {
        push_field_char(&mut state, MenuField::ServerName, character);
    }
    for character in "key with spaces!é".chars() {
        push_field_char(&mut state, MenuField::JoinInviteKey, character);
        push_field_char(&mut state, MenuField::HostInviteKey, character);
    }
    push_field_char(&mut state, MenuField::JoinAddress, 'x');

    assert_eq!(state.join_address, "192.168.1.10:7777");
    assert_eq!(state.join_invite_key, "key with spaces!é");
    assert_eq!(state.host_invite_key, "key with spaces!é");
    assert_eq!(state.server_name, "Dustwind Junction");
}

#[test]
fn invite_key_fields_accept_unlimited_text() {
    let mut state = MenuState::default();
    let key = "a".repeat(1024);

    for character in key.chars() {
        push_field_char(&mut state, MenuField::JoinInviteKey, character);
        push_field_char(&mut state, MenuField::HostInviteKey, character);
    }

    assert_eq!(state.join_invite_key, key);
    assert_eq!(state.host_invite_key, key);
}

#[test]
fn backspace_removes_the_last_character() {
    let mut state = MenuState {
        join_address: "127.0.0.1".to_string(),
        ..default()
    };

    assert!(pop_field_char(&mut state, MenuField::JoinAddress));
    assert_eq!(state.join_address, "127.0.0.");
    assert!(!pop_field_char(&mut state, MenuField::ServerName));
}

#[test]
fn inactive_menu_pages_are_removed_from_layout() {
    let mut app = App::new();
    app.init_resource::<MenuState>()
        .add_systems(Update, super::style::sync_menu_pages);
    app.world_mut().spawn((Node::default(), MenuPage::Main));
    app.world_mut().spawn((Node::default(), MenuPage::Host));

    app.update();

    let mut pages = app.world_mut().query::<(&MenuPage, &Node)>();
    let displays = pages
        .iter(app.world())
        .map(|(page, node)| (*page, node.display))
        .collect::<Vec<_>>();
    assert!(displays.contains(&(MenuPage::Main, Display::Flex)));
    assert!(displays.contains(&(MenuPage::Host, Display::None)));
}
