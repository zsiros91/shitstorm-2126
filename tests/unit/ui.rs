use super::{
    MENU_OPTIONS, MenuOption, MenuSelection, activate_mouse_selection, menu_option_label,
    move_menu_selection, sync_mouse_menu_selection,
};
use bevy::prelude::*;

#[test]
fn main_menu_options_are_in_requested_order() {
    let labels = MENU_OPTIONS.map(menu_option_label);
    assert_eq!(labels, ["SURVIVAL", "MULTIPLAYER", "SETTINGS", "EXIT"]);
}

#[test]
fn hovering_an_option_moves_the_menu_selection() {
    let mut selection = MenuSelection::default();
    sync_mouse_menu_selection(&mut selection, Some(MenuOption::Settings));
    assert_eq!(selection.index, 2);
    assert!(!selection.keyboard_active);

    sync_mouse_menu_selection(&mut selection, None);
    assert_eq!(selection.index, 2);
}

#[test]
fn keyboard_navigation_takes_precedence_over_hover_highlight() {
    let mut selection = MenuSelection::default();
    sync_mouse_menu_selection(&mut selection, Some(MenuOption::Settings));

    move_menu_selection(&mut selection, 1);
    sync_mouse_menu_selection(&mut selection, Some(MenuOption::Settings));

    assert_eq!(selection.index, 3);
    assert!(selection.keyboard_active);

    activate_mouse_selection(&mut selection);
    sync_mouse_menu_selection(&mut selection, Some(MenuOption::Settings));
    assert_eq!(selection.index, 2);
    assert!(!selection.keyboard_active);
}

#[test]
fn clicking_survival_consumes_the_click_and_starts_gameplay() {
    let mut app = App::new();
    app.add_message::<AppExit>()
        .insert_resource(NextState::<crate::states::GameState>::Unchanged)
        .insert_resource(ButtonInput::<MouseButton>::default())
        .init_resource::<MenuSelection>()
        .init_resource::<super::MultiplayerMenu>()
        .add_systems(Update, super::menu_button_action);

    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.world_mut()
        .spawn((Button, Interaction::Pressed, MenuOption::Survival));

    app.update();

    assert!(
        !app.world()
            .resource::<ButtonInput<MouseButton>>()
            .pressed(MouseButton::Left)
    );
    assert!(matches!(
        app.world()
            .resource::<NextState<crate::states::GameState>>(),
        NextState::Pending(crate::states::GameState::Playing)
    ));
}

#[test]
fn host_action_opens_lobby_without_starting_a_server() {
    let mut menu = super::MultiplayerMenu::default();
    menu.page = super::MenuPage::Host;
    menu.server_name = "Dustwind".to_string();
    menu.host_address = "192.168.1.10".to_string();

    super::activate_page_action(super::MenuAction::Host, &mut menu);

    assert_eq!(menu.page, super::MenuPage::Lobby);
    assert_eq!(menu.server_name, "Dustwind");
    assert_eq!(menu.host_address, "192.168.1.10");
    assert!(menu.status.is_empty());
}

#[test]
fn join_action_reports_unimplemented_without_connecting() {
    let mut menu = super::MultiplayerMenu::default();
    menu.page = super::MenuPage::Join;
    menu.join_address = "127.0.0.1:7777".to_string();

    super::activate_page_action(super::MenuAction::Join, &mut menu);

    assert_eq!(menu.page, super::MenuPage::Join);
    assert_eq!(menu.status, "JOINING IS NOT IMPLEMENTED");
}

#[test]
fn multiplayer_fields_accept_only_supported_text() {
    let mut menu = super::MultiplayerMenu::default();

    super::append_field_text(
        &mut menu,
        super::MenuField::JoinAddress,
        "host.example:7777",
    );
    super::append_field_text(
        &mut menu,
        super::MenuField::ServerName,
        "Dustwind! Junction",
    );

    assert_eq!(menu.join_address, "host.example:7777");
    assert_eq!(menu.server_name, "Dustwind Junction");
}

#[test]
fn multiplayer_field_sync_system_has_disjoint_text_queries() {
    let mut app = App::new();
    app.init_resource::<super::MultiplayerMenu>()
        .add_systems(Update, super::sync_menu_fields);

    app.update();
}

#[test]
fn inactive_menu_pages_are_removed_from_layout() {
    let mut app = App::new();
    app.init_resource::<super::MultiplayerMenu>()
        .add_systems(Update, super::sync_menu_pages);
    app.world_mut()
        .spawn((Node::default(), super::MenuPage::Main));
    app.world_mut()
        .spawn((Node::default(), super::MenuPage::Host));

    app.update();

    let mut pages = app.world_mut().query::<(&super::MenuPage, &Node)>();
    let displays = pages
        .iter(app.world())
        .map(|(page, node)| (*page, node.display))
        .collect::<Vec<_>>();
    assert!(displays.contains(&(super::MenuPage::Main, Display::Flex)));
    assert!(displays.contains(&(super::MenuPage::Host, Display::None)));
}
