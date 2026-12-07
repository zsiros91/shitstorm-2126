use bevy::input::ButtonState;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use bevy::sprite::{BorderRect, TextureSlicer};
use bevy::window::{CursorMoved, PrimaryWindow};
use std::net::UdpSocket;

use crate::assets::GameAssets;
use crate::states::GameState;
use crate::ui::ui_font;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum MenuOption {
    Survival,
    Multiplayer,
    Settings,
    Exit,
}

#[derive(Component)]
struct MenuStatus;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum MenuPage {
    Main,
    Multiplayer,
    Join,
    Host,
    Lobby,
}

#[derive(Component, Clone, Copy)]
struct PageAction {
    page: MenuPage,
    order: usize,
    action: MenuAction,
}

#[derive(Clone, Copy)]
enum MenuAction {
    OpenJoin,
    OpenHost,
    BackToMain,
    BackToMultiplayer,
    FocusJoinAddress,
    FocusServerName,
    FocusHostAddress,
    Join,
    Host,
    LobbyBack,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum MenuField {
    JoinAddress,
    ServerName,
    HostAddress,
}

#[derive(Component, Clone, Copy)]
struct MenuFieldText(MenuField);

#[derive(Resource)]
struct MultiplayerMenu {
    page: MenuPage,
    selection: usize,
    keyboard_active: bool,
    focused_field: Option<MenuField>,
    suppress_page_input_once: bool,
    join_address: String,
    server_name: String,
    host_address: String,
    status: String,
}

impl Default for MultiplayerMenu {
    fn default() -> Self {
        Self {
            page: MenuPage::Main,
            selection: 0,
            keyboard_active: false,
            focused_field: None,
            suppress_page_input_once: false,
            join_address: String::new(),
            server_name: String::new(),
            host_address: String::new(),
            status: String::new(),
        }
    }
}

#[derive(Resource, Default)]
struct MenuSelection {
    index: usize,
    keyboard_active: bool,
}

const MENU_OPTIONS: [MenuOption; 4] = [
    MenuOption::Survival,
    MenuOption::Multiplayer,
    MenuOption::Settings,
    MenuOption::Exit,
];

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuSelection>()
            .init_resource::<MultiplayerMenu>()
            .add_systems(
                OnEnter(GameState::Menu),
                (reset_menu_selection, reset_multiplayer_menu, spawn_menu).chain(),
            )
            .add_systems(
                Update,
                (
                    menu_input,
                    multiplayer_input,
                    menu_button_action,
                    page_button_action,
                    sync_menu_fields,
                    sync_menu_pages,
                    sync_mouse_menu_selection_system,
                    sync_mouse_page_selection,
                    style_menu_buttons,
                    style_page_buttons,
                )
                    .chain()
                    .run_if(in_state(GameState::Menu)),
            );
    }
}

fn sync_mouse_menu_selection_system(
    mut selection: ResMut<MenuSelection>,
    buttons: Query<(&Interaction, &MenuOption), With<Button>>,
) {
    let hovered_option = buttons.iter().find_map(|(interaction, option)| {
        (*interaction == Interaction::Hovered).then_some(*option)
    });
    sync_mouse_menu_selection(&mut selection, hovered_option);
}

fn spawn_menu(mut commands: Commands, assets: Res<GameAssets>) {
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.012, 0.016, 0.02, 0.98)),
            DespawnOnExit(GameState::Menu),
        ))
        .id();
    commands.entity(root).with_children(|root| {
        root.spawn((
            Node {
                width: Val::Px(720.0),
                height: Val::Px(500.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            ImageNode {
                image: assets.ui_panel.clone(),
                image_mode: NodeImageMode::Sliced(TextureSlicer {
                    border: BorderRect::all(5.0),
                    ..default()
                }),
                ..default()
            },
            BorderColor::all(Color::srgba(0.84, 0.69, 0.36, 0.7)),
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.55)),
            MenuPage::Main,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("SHITSTORM 2126"),
                ui_font(&assets, 48.0, true),
                TextColor(Color::srgb(0.95, 0.72, 0.28)),
                TextShadow {
                    offset: Vec2::new(3.0, 4.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
            ));
            panel.spawn((
                Node {
                    width: Val::Px(440.0),
                    height: Val::Px(2.0),
                    margin: UiRect::vertical(Val::Px(14.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.84, 0.69, 0.36, 0.45)),
            ));
            for option in MENU_OPTIONS.iter().copied() {
                panel
                    .spawn((
                        Button,
                        Node {
                            width: Val::Px(360.0),
                            height: Val::Px(48.0),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.72)),
                        BorderColor::all(Color::srgba(0.55, 0.58, 0.52, 0.65)),
                        option,
                    ))
                    .with_children(|button| {
                        button.spawn((
                            Text::new(menu_option_label(option)),
                            ui_font(&assets, 23.0, true),
                            TextColor(Color::srgb(0.9, 0.87, 0.77)),
                        ));
                    });
            }
            panel.spawn((
                Text::new("SELECT A MODE"),
                ui_font(&assets, 15.0, false),
                TextColor(Color::srgb(0.58, 0.78, 0.82)),
                MenuStatus,
            ));
            panel.spawn((
                Text::new("UP / DOWN  SELECT      ENTER  CONFIRM"),
                ui_font(&assets, 14.0, false),
                TextColor(Color::srgb(0.6, 0.7, 0.7)),
            ));
        });

        root.spawn((
            Node {
                display: Display::None,
                width: Val::Px(720.0),
                height: Val::Px(500.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            ImageNode {
                image: assets.ui_panel.clone(),
                image_mode: NodeImageMode::Sliced(TextureSlicer {
                    border: BorderRect::all(5.0),
                    ..default()
                }),
                ..default()
            },
            BorderColor::all(Color::srgba(0.84, 0.69, 0.36, 0.7)),
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.55)),
            MenuPage::Multiplayer,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("MULTIPLAYER"),
                ui_font(&assets, 36.0, true),
                TextColor(Color::srgb(0.95, 0.72, 0.28)),
            ));
            panel.spawn((
                Node {
                    width: Val::Px(440.0),
                    height: Val::Px(2.0),
                    margin: UiRect::vertical(Val::Px(14.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.84, 0.69, 0.36, 0.45)),
            ));
            spawn_page_button(
                panel,
                &assets,
                MenuPage::Multiplayer,
                0,
                MenuAction::OpenJoin,
                "JOIN GAME",
            );
            spawn_page_button(
                panel,
                &assets,
                MenuPage::Multiplayer,
                1,
                MenuAction::OpenHost,
                "HOST GAME",
            );
            spawn_page_button(
                panel,
                &assets,
                MenuPage::Multiplayer,
                2,
                MenuAction::BackToMain,
                "BACK",
            );
            panel.spawn((
                Text::new("CHOOSE HOW TO PLAY"),
                ui_font(&assets, 14.0, false),
                TextColor(Color::srgb(0.58, 0.78, 0.82)),
            ));
        });

        root.spawn((
            Node {
                display: Display::None,
                width: Val::Px(720.0),
                height: Val::Px(500.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            ImageNode {
                image: assets.ui_panel.clone(),
                image_mode: NodeImageMode::Sliced(TextureSlicer {
                    border: BorderRect::all(5.0),
                    ..default()
                }),
                ..default()
            },
            BorderColor::all(Color::srgba(0.84, 0.69, 0.36, 0.7)),
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.55)),
            MenuPage::Join,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("JOIN GAME"),
                ui_font(&assets, 36.0, true),
                TextColor(Color::srgb(0.95, 0.72, 0.28)),
            ));
            panel.spawn((
                Text::new("SERVER IP ADDRESS"),
                ui_font(&assets, 16.0, false),
                TextColor(Color::srgb(0.75, 0.78, 0.72)),
            ));
            spawn_field_button(
                panel,
                &assets,
                MenuPage::Join,
                0,
                MenuAction::FocusJoinAddress,
                MenuField::JoinAddress,
                "ENTER SERVER IP",
            );
            spawn_page_button(panel, &assets, MenuPage::Join, 1, MenuAction::Join, "JOIN");
            spawn_page_button(
                panel,
                &assets,
                MenuPage::Join,
                2,
                MenuAction::BackToMultiplayer,
                "BACK",
            );
            panel.spawn((
                Text::new(""),
                ui_font(&assets, 14.0, false),
                TextColor(Color::srgb(0.9, 0.62, 0.42)),
                MenuPageStatus(MenuPage::Join),
            ));
        });

        root.spawn((
            Node {
                display: Display::None,
                width: Val::Px(720.0),
                height: Val::Px(500.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            ImageNode {
                image: assets.ui_panel.clone(),
                image_mode: NodeImageMode::Sliced(TextureSlicer {
                    border: BorderRect::all(5.0),
                    ..default()
                }),
                ..default()
            },
            BorderColor::all(Color::srgba(0.84, 0.69, 0.36, 0.7)),
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.55)),
            MenuPage::Host,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("HOST GAME"),
                ui_font(&assets, 36.0, true),
                TextColor(Color::srgb(0.95, 0.72, 0.28)),
            ));
            panel.spawn((
                Text::new("SERVER NAME"),
                ui_font(&assets, 16.0, false),
                TextColor(Color::srgb(0.75, 0.78, 0.72)),
            ));
            spawn_field_button(
                panel,
                &assets,
                MenuPage::Host,
                0,
                MenuAction::FocusServerName,
                MenuField::ServerName,
                "ENTER SERVER NAME",
            );
            panel.spawn((
                Text::new("SERVER IP ADDRESS"),
                ui_font(&assets, 16.0, false),
                TextColor(Color::srgb(0.75, 0.78, 0.72)),
            ));
            spawn_field_button(
                panel,
                &assets,
                MenuPage::Host,
                1,
                MenuAction::FocusHostAddress,
                MenuField::HostAddress,
                "LOCAL IP",
            );
            spawn_page_button(panel, &assets, MenuPage::Host, 2, MenuAction::Host, "HOST");
            spawn_page_button(
                panel,
                &assets,
                MenuPage::Host,
                3,
                MenuAction::BackToMultiplayer,
                "BACK",
            );
            panel.spawn((
                Text::new(""),
                ui_font(&assets, 14.0, false),
                TextColor(Color::srgb(0.9, 0.62, 0.42)),
                MenuPageStatus(MenuPage::Host),
            ));
        });

        root.spawn((
            Node {
                display: Display::None,
                width: Val::Px(720.0),
                height: Val::Px(500.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(12.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            ImageNode {
                image: assets.ui_panel.clone(),
                image_mode: NodeImageMode::Sliced(TextureSlicer {
                    border: BorderRect::all(5.0),
                    ..default()
                }),
                ..default()
            },
            BorderColor::all(Color::srgba(0.84, 0.69, 0.36, 0.7)),
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.55)),
            MenuPage::Lobby,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("LOBBY"),
                ui_font(&assets, 36.0, true),
                TextColor(Color::srgb(0.95, 0.72, 0.28)),
            ));
            panel.spawn((
                Text::new("SERVER CREATED"),
                ui_font(&assets, 20.0, true),
                TextColor(Color::srgb(0.75, 0.86, 0.68)),
                LobbyDetails,
            ));
            panel.spawn((
                Text::new("HOSTING IS NOT STARTED"),
                ui_font(&assets, 14.0, false),
                TextColor(Color::srgb(0.58, 0.78, 0.82)),
            ));
            spawn_page_button(
                panel,
                &assets,
                MenuPage::Lobby,
                0,
                MenuAction::LobbyBack,
                "BACK TO MENU",
            );
        });
    });
}

#[derive(Component)]
struct MenuPageStatus(MenuPage);

#[derive(Component)]
struct LobbyDetails;

fn spawn_page_button(
    parent: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    page: MenuPage,
    order: usize,
    action: MenuAction,
    label: &str,
) {
    parent
        .spawn((
            Button,
            Node {
                width: Val::Px(360.0),
                height: Val::Px(48.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.72)),
            BorderColor::all(Color::srgba(0.55, 0.58, 0.52, 0.65)),
            PageAction {
                page,
                order,
                action,
            },
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(label),
                ui_font(assets, 21.0, true),
                TextColor(Color::srgb(0.9, 0.87, 0.77)),
            ));
        });
}

fn spawn_field_button(
    parent: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    page: MenuPage,
    order: usize,
    action: MenuAction,
    field: MenuField,
    placeholder: &str,
) {
    parent
        .spawn((
            Button,
            Node {
                width: Val::Px(440.0),
                height: Val::Px(44.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexStart,
                padding: UiRect::horizontal(Val::Px(14.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.82)),
            BorderColor::all(Color::srgba(0.55, 0.58, 0.52, 0.65)),
            PageAction {
                page,
                order,
                action,
            },
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(placeholder),
                ui_font(assets, 18.0, false),
                TextColor(Color::srgb(0.9, 0.87, 0.77)),
                MenuFieldText(field),
            ));
        });
}

fn menu_option_label(option: MenuOption) -> &'static str {
    match option {
        MenuOption::Survival => "SURVIVAL",
        MenuOption::Multiplayer => "MULTIPLAYER",
        MenuOption::Settings => "SETTINGS",
        MenuOption::Exit => "EXIT",
    }
}

fn menu_option_index(option: MenuOption) -> usize {
    MENU_OPTIONS
        .iter()
        .position(|candidate| *candidate == option)
        .expect("menu option must be in MENU_OPTIONS")
}

fn sync_mouse_menu_selection(selection: &mut MenuSelection, hovered_option: Option<MenuOption>) {
    if !selection.keyboard_active
        && let Some(option) = hovered_option
    {
        selection.index = menu_option_index(option);
    }
}

fn activate_mouse_selection(selection: &mut MenuSelection) {
    selection.keyboard_active = false;
}

fn move_menu_selection(selection: &mut MenuSelection, direction: isize) {
    selection.index =
        (selection.index as isize + direction).rem_euclid(MENU_OPTIONS.len() as isize) as usize;
    selection.keyboard_active = true;
}

fn reset_menu_selection(mut selection: ResMut<MenuSelection>) {
    *selection = MenuSelection::default();
}

fn menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut selection: ResMut<MenuSelection>,
    mut multiplayer: ResMut<MultiplayerMenu>,
    mut cursor_moved: MessageReader<CursorMoved>,
    primary_window: Single<Entity, With<PrimaryWindow>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut app_exit: MessageWriter<AppExit>,
    mut status: Query<&mut Text, With<MenuStatus>>,
) {
    let mouse_moved = cursor_moved
        .read()
        .any(|event| event.window == *primary_window);
    if multiplayer.page != MenuPage::Main {
        return;
    }

    if mouse_moved {
        activate_mouse_selection(&mut selection);
    }

    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        move_menu_selection(&mut selection, -1);
    } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        move_menu_selection(&mut selection, 1);
    }

    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        let selected_option = MENU_OPTIONS[selection.index];
        activate_menu_option(
            selected_option,
            &mut next_state,
            &mut app_exit,
            &mut status,
            &mut multiplayer,
        );
        if selected_option == MenuOption::Multiplayer {
            multiplayer.suppress_page_input_once = true;
        }
    }
}

fn menu_button_action(
    buttons: Query<(&Interaction, &MenuOption), (Changed<Interaction>, With<Button>)>,
    mut selection: ResMut<MenuSelection>,
    mut next_state: ResMut<NextState<GameState>>,
    mut app_exit: MessageWriter<AppExit>,
    mut status: Query<&mut Text, With<MenuStatus>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut multiplayer: ResMut<MultiplayerMenu>,
) {
    for (interaction, option) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }

        selection.index = menu_option_index(*option);
        activate_mouse_selection(&mut selection);
        mouse.reset(MouseButton::Left);
        activate_menu_option(
            *option,
            &mut next_state,
            &mut app_exit,
            &mut status,
            &mut multiplayer,
        );
    }
}

fn activate_menu_option(
    option: MenuOption,
    next_state: &mut NextState<GameState>,
    app_exit: &mut MessageWriter<AppExit>,
    status: &mut Query<&mut Text, With<MenuStatus>>,
    multiplayer: &mut MultiplayerMenu,
) {
    match option {
        MenuOption::Survival => next_state.set(GameState::Playing),
        MenuOption::Multiplayer => {
            multiplayer.page = MenuPage::Multiplayer;
            multiplayer.selection = 0;
            multiplayer.keyboard_active = false;
            multiplayer.focused_field = None;
            multiplayer.status.clear();
        }
        MenuOption::Settings => {
            let message = "SETTINGS ARE COMING SOON";
            if let Ok(mut text) = status.single_mut() {
                text.0 = message.to_string();
            }
        }
        MenuOption::Exit => {
            app_exit.write(AppExit::Success);
        }
    }
}

fn reset_multiplayer_menu(mut multiplayer: ResMut<MultiplayerMenu>) {
    *multiplayer = MultiplayerMenu::default();
}

fn multiplayer_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut keyboard: MessageReader<KeyboardInput>,
    mut cursor_moved: MessageReader<CursorMoved>,
    primary_window: Single<Entity, With<PrimaryWindow>>,
    mut multiplayer: ResMut<MultiplayerMenu>,
    actions: Query<&PageAction>,
) {
    let mouse_moved = cursor_moved
        .read()
        .any(|event| event.window == *primary_window);
    if multiplayer.page == MenuPage::Main {
        return;
    }

    if multiplayer.suppress_page_input_once {
        multiplayer.suppress_page_input_once = false;
        return;
    }

    if mouse_moved {
        multiplayer.keyboard_active = false;
    }

    let count = menu_page_action_count(multiplayer.page);
    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        multiplayer.selection = (multiplayer.selection + count - 1) % count;
        multiplayer.keyboard_active = true;
    } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        multiplayer.selection = (multiplayer.selection + 1) % count;
        multiplayer.keyboard_active = true;
    }

    if keys.just_pressed(KeyCode::Backspace) {
        if let Some(field) = multiplayer.focused_field {
            remove_last_field_char(&mut multiplayer, field);
        }
    }

    if keys.just_pressed(KeyCode::Escape) {
        match multiplayer.page {
            MenuPage::Multiplayer => {
                multiplayer.page = MenuPage::Main;
                multiplayer.selection = menu_option_index(MenuOption::Multiplayer);
            }
            MenuPage::Join | MenuPage::Host => {
                multiplayer.page = MenuPage::Multiplayer;
                multiplayer.selection = 0;
            }
            MenuPage::Lobby => {
                multiplayer.page = MenuPage::Main;
                multiplayer.selection = menu_option_index(MenuOption::Multiplayer);
            }
            MenuPage::Main => {}
        }
        multiplayer.focused_field = None;
        multiplayer.keyboard_active = true;
        return;
    }

    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        if let Some(action) = actions
            .iter()
            .find(|action| action.page == multiplayer.page && action.order == multiplayer.selection)
            .map(|action| action.action)
        {
            activate_page_action(action, &mut multiplayer);
        }
    }

    for event in keyboard.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }
        let Some(field) = multiplayer.focused_field else {
            continue;
        };
        let Some(text) = event.text.as_deref() else {
            continue;
        };
        append_field_text(&mut multiplayer, field, text);
    }
}

fn menu_page_action_count(page: MenuPage) -> usize {
    match page {
        MenuPage::Main => MENU_OPTIONS.len(),
        MenuPage::Multiplayer | MenuPage::Join => 3,
        MenuPage::Host => 4,
        MenuPage::Lobby => 1,
    }
}

fn append_field_text(menu: &mut MultiplayerMenu, field: MenuField, text: &str) {
    let target = match field {
        MenuField::JoinAddress => &mut menu.join_address,
        MenuField::ServerName => &mut menu.server_name,
        MenuField::HostAddress => &mut menu.host_address,
    };
    let max_len = if field == MenuField::ServerName {
        32
    } else {
        64
    };
    for character in text.chars() {
        let allowed = match field {
            MenuField::JoinAddress | MenuField::HostAddress => {
                character.is_ascii_alphanumeric() || ".:-_".contains(character)
            }
            MenuField::ServerName => character.is_ascii_alphanumeric() || " _-".contains(character),
        };
        if allowed && target.len() < max_len {
            target.push(character);
        }
    }
}

fn remove_last_field_char(menu: &mut MultiplayerMenu, field: MenuField) {
    let value = match field {
        MenuField::JoinAddress => &mut menu.join_address,
        MenuField::ServerName => &mut menu.server_name,
        MenuField::HostAddress => &mut menu.host_address,
    };
    value.pop();
}

fn activate_page_action(action: MenuAction, menu: &mut MultiplayerMenu) {
    match action {
        MenuAction::OpenJoin => {
            menu.page = MenuPage::Join;
            menu.join_address.clear();
            menu.selection = 0;
            menu.focused_field = None;
            menu.status.clear();
        }
        MenuAction::OpenHost => {
            menu.page = MenuPage::Host;
            menu.server_name.clear();
            menu.selection = 0;
            menu.focused_field = None;
            match current_local_ip() {
                Ok(address) => {
                    menu.host_address = address;
                    menu.status.clear();
                }
                Err(error) => {
                    menu.host_address = "127.0.0.1".to_string();
                    menu.status = format!("Could not detect local IP: {error}");
                }
            }
        }
        MenuAction::BackToMain | MenuAction::LobbyBack => {
            menu.page = MenuPage::Main;
            menu.selection = menu_option_index(MenuOption::Multiplayer);
            menu.focused_field = None;
            menu.status.clear();
        }
        MenuAction::BackToMultiplayer => {
            menu.page = MenuPage::Multiplayer;
            menu.selection = 0;
            menu.focused_field = None;
            menu.status.clear();
        }
        MenuAction::FocusJoinAddress => menu.focused_field = Some(MenuField::JoinAddress),
        MenuAction::FocusServerName => menu.focused_field = Some(MenuField::ServerName),
        MenuAction::FocusHostAddress => menu.focused_field = Some(MenuField::HostAddress),
        MenuAction::Join => {
            menu.status = if menu.join_address.trim().is_empty() {
                "ENTER A SERVER IP ADDRESS".to_string()
            } else {
                "JOINING IS NOT IMPLEMENTED".to_string()
            };
        }
        MenuAction::Host => {
            if menu.server_name.trim().is_empty() {
                menu.status = "ENTER A SERVER NAME".to_string();
            } else {
                menu.page = MenuPage::Lobby;
                menu.selection = 0;
                menu.focused_field = None;
                menu.status.clear();
            }
        }
    }
}

fn current_local_ip() -> std::io::Result<String> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect("8.8.8.8:80")?;
    Ok(socket.local_addr()?.ip().to_string())
}

fn page_button_action(
    buttons: Query<(&Interaction, &PageAction), (Changed<Interaction>, With<Button>)>,
    mut multiplayer: ResMut<MultiplayerMenu>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    for (interaction, page_action) in &buttons {
        if *interaction != Interaction::Pressed || page_action.page != multiplayer.page {
            continue;
        }
        multiplayer.selection = page_action.order;
        multiplayer.keyboard_active = false;
        mouse.reset(MouseButton::Left);
        activate_page_action(page_action.action, &mut multiplayer);
    }
}

fn sync_mouse_page_selection(
    mut multiplayer: ResMut<MultiplayerMenu>,
    buttons: Query<(&Interaction, &PageAction), With<Button>>,
) {
    if multiplayer.keyboard_active {
        return;
    }
    if let Some(action) = buttons.iter().find_map(|(interaction, action)| {
        (*interaction == Interaction::Hovered && action.page == multiplayer.page).then_some(*action)
    }) {
        multiplayer.selection = action.order;
    }
}

fn sync_menu_fields(
    multiplayer: Res<MultiplayerMenu>,
    mut fields: Query<
        (&MenuFieldText, &mut Text),
        (Without<MenuPageStatus>, Without<LobbyDetails>),
    >,
    mut statuses: Query<
        (&MenuPageStatus, &mut Text),
        (
            With<MenuPageStatus>,
            Without<MenuFieldText>,
            Without<LobbyDetails>,
        ),
    >,
    mut lobby: Query<
        &mut Text,
        (
            With<LobbyDetails>,
            Without<MenuPageStatus>,
            Without<MenuFieldText>,
        ),
    >,
) {
    for (field, mut text) in &mut fields {
        let value = match field.0 {
            MenuField::JoinAddress => &multiplayer.join_address,
            MenuField::ServerName => &multiplayer.server_name,
            MenuField::HostAddress => &multiplayer.host_address,
        };
        text.0 = if value.is_empty() {
            match field.0 {
                MenuField::JoinAddress => "ENTER SERVER IP".to_string(),
                MenuField::ServerName => "ENTER SERVER NAME".to_string(),
                MenuField::HostAddress => String::new(),
            }
        } else {
            value.clone()
        };
    }

    for (page_status, mut text) in &mut statuses {
        if page_status.0 == multiplayer.page {
            text.0 = multiplayer.status.clone();
        }
    }
    if multiplayer.page == MenuPage::Lobby
        && let Ok(mut text) = lobby.single_mut()
    {
        text.0 = format!(
            "{}  //  {}",
            multiplayer.server_name, multiplayer.host_address
        );
    }
}

fn sync_menu_pages(multiplayer: Res<MultiplayerMenu>, mut pages: Query<(&MenuPage, &mut Node)>) {
    for (page, mut node) in &mut pages {
        let display = if *page == multiplayer.page {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn style_page_buttons(
    multiplayer: Res<MultiplayerMenu>,
    mut buttons: Query<
        (
            &Interaction,
            &PageAction,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Button>,
    >,
) {
    for (interaction, action, mut background, mut border) in &mut buttons {
        let is_current_page = action.page == multiplayer.page;
        let selected = is_current_page && action.order == multiplayer.selection;
        let hovered =
            is_current_page && *interaction == Interaction::Hovered && !multiplayer.keyboard_active;
        let pressed = is_current_page && *interaction == Interaction::Pressed;
        *background = BackgroundColor(if pressed {
            Color::srgba(0.35, 0.25, 0.08, 0.9)
        } else if selected || hovered {
            Color::srgba(0.2, 0.17, 0.08, 0.9)
        } else {
            Color::srgba(0.02, 0.03, 0.03, 0.72)
        });
        *border = BorderColor::all(if selected || hovered {
            Color::srgba(1.0, 0.82, 0.35, 0.95)
        } else {
            Color::srgba(0.55, 0.58, 0.52, 0.65)
        });
    }
}

fn style_menu_buttons(
    selection: Res<MenuSelection>,
    mut buttons: Query<
        (
            &Interaction,
            &MenuOption,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<Button>,
    >,
) {
    for (interaction, option, mut background, mut border) in &mut buttons {
        let selected = menu_option_index(*option) == selection.index;
        let hovered = *interaction == Interaction::Hovered && !selection.keyboard_active;
        let pressed = *interaction == Interaction::Pressed;
        *background = BackgroundColor(if pressed {
            Color::srgba(0.35, 0.25, 0.08, 0.9)
        } else if selected || hovered {
            Color::srgba(0.2, 0.17, 0.08, 0.9)
        } else {
            Color::srgba(0.02, 0.03, 0.03, 0.72)
        });
        *border = BorderColor::all(if selected || hovered {
            Color::srgba(1.0, 0.82, 0.35, 0.95)
        } else {
            Color::srgba(0.55, 0.58, 0.52, 0.65)
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/ui.rs"]
mod tests;
