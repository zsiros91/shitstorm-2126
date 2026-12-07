use bevy::prelude::*;

use crate::assets::GameAssets;
use crate::states::GameState;
use crate::ui_theme::{
    BUTTON_BACKGROUND, BUTTON_BORDER, DIVIDER, MENU_BACKDROP, PANEL_BACKGROUND, PANEL_BORDER,
    TEXT_INFO, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECTION, TEXT_TITLE, framed_image, ui_font,
};

use super::{
    MAIN_ACTIONS, MULTIPLAYER_ACTIONS, MenuAction, MenuField, MenuPage, MenuText, PageAction,
};

pub(super) fn spawn_menu(mut commands: Commands, assets: Res<GameAssets>) {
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
            BackgroundColor(MENU_BACKDROP),
            DespawnOnExit(GameState::Menu),
        ))
        .id();

    commands.entity(root).with_children(|root| {
        spawn_main_page(root, &assets);
        spawn_multiplayer_page(root, &assets);
        spawn_join_page(root, &assets);
        spawn_host_page(root, &assets);
        spawn_lobby_page(root, &assets);
    });
}

fn spawn_main_page(root: &mut ChildSpawnerCommands, assets: &GameAssets) {
    root.spawn(page_panel(assets, MenuPage::Main))
        .with_children(|panel| {
            spawn_title(panel, assets, "SHITSTORM 2126", 48.0);
            spawn_divider(panel, 440.0);
            for (order, action) in MAIN_ACTIONS.iter().copied().enumerate() {
                spawn_action_button(panel, assets, MenuPage::Main, order, action);
            }
            spawn_status(panel, assets, MenuPage::Main);
            spawn_hint(panel, assets, "UP / DOWN  SELECT      ENTER  CONFIRM");
        });
}

fn spawn_multiplayer_page(root: &mut ChildSpawnerCommands, assets: &GameAssets) {
    root.spawn(page_panel(assets, MenuPage::Multiplayer))
        .with_children(|panel| {
            spawn_title(panel, assets, "MULTIPLAYER", 36.0);
            spawn_divider(panel, 440.0);
            for (order, action) in MULTIPLAYER_ACTIONS.iter().copied().enumerate() {
                spawn_action_button(panel, assets, MenuPage::Multiplayer, order, action);
            }
            spawn_status(panel, assets, MenuPage::Multiplayer);
            spawn_hint(panel, assets, "UP / DOWN  SELECT      ENTER  CONFIRM");
        });
}

fn spawn_join_page(root: &mut ChildSpawnerCommands, assets: &GameAssets) {
    root.spawn(page_panel(assets, MenuPage::Join))
        .with_children(|panel| {
            spawn_title(panel, assets, "JOIN GAME", 36.0);
            spawn_section_label(panel, assets, "SERVER IP ADDRESS");
            spawn_field_button(panel, assets, MenuPage::Join, 0, MenuField::JoinAddress);
            spawn_action_button(panel, assets, MenuPage::Join, 1, MenuAction::SubmitJoin);
            spawn_action_button(
                panel,
                assets,
                MenuPage::Join,
                2,
                MenuAction::BackToMultiplayer,
            );
            spawn_status(panel, assets, MenuPage::Join);
            spawn_hint(
                panel,
                assets,
                "PORT DEFAULTS TO 7777      TAB  FIELD      ENTER  JOIN      ESC  BACK",
            );
        });
}

fn spawn_host_page(root: &mut ChildSpawnerCommands, assets: &GameAssets) {
    root.spawn(page_panel(assets, MenuPage::Host))
        .with_children(|panel| {
            spawn_title(panel, assets, "HOST GAME", 36.0);
            spawn_section_label(panel, assets, "SERVER NAME");
            spawn_field_button(panel, assets, MenuPage::Host, 0, MenuField::ServerName);
            spawn_section_label(panel, assets, "SERVER IP ADDRESS");
            spawn_field_button(panel, assets, MenuPage::Host, 1, MenuField::HostAddress);
            spawn_section_label(panel, assets, "SERVER PORT");
            spawn_field_button(panel, assets, MenuPage::Host, 2, MenuField::HostPort);
            spawn_action_button(panel, assets, MenuPage::Host, 3, MenuAction::SubmitHost);
            spawn_action_button(
                panel,
                assets,
                MenuPage::Host,
                4,
                MenuAction::BackToMultiplayer,
            );
            spawn_status(panel, assets, MenuPage::Host);
            spawn_hint(panel, assets, "TAB  FIELD      ENTER  HOST      ESC  BACK");
        });
}

fn spawn_lobby_page(root: &mut ChildSpawnerCommands, assets: &GameAssets) {
    root.spawn(page_panel(assets, MenuPage::Lobby))
        .with_children(|panel| {
            spawn_title(panel, assets, "LOBBY", 36.0);
            panel.spawn((
                Text::new(""),
                ui_font(assets, 22.0, true),
                TextColor(TEXT_INFO),
                MenuText::LobbyMode,
            ));
            panel.spawn((
                Text::new(""),
                ui_font(assets, 16.0, false),
                TextColor(TEXT_PRIMARY),
                MenuText::LobbyDetails,
            ));
            spawn_notice(
                panel,
                assets,
                "ONLINE SESSIONS ARE NOT AVAILABLE IN THIS BUILD",
            );
            spawn_action_button(panel, assets, MenuPage::Lobby, 0, MenuAction::LeaveLobby);
            spawn_hint(panel, assets, "ESC  BACK TO MENU");
        });
}

fn page_panel(assets: &GameAssets, page: MenuPage) -> impl Bundle {
    (
        Node {
            display: if page == MenuPage::Main {
                Display::Flex
            } else {
                Display::None
            },
            width: Val::Px(720.0),
            height: Val::Px(540.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            row_gap: Val::Px(12.0),
            border: UiRect::all(Val::Px(2.0)),
            ..default()
        },
        framed_image(assets.ui_panel.clone(), 5.0),
        BorderColor::all(PANEL_BORDER),
        BackgroundColor(PANEL_BACKGROUND),
        page,
    )
}

fn spawn_title(parent: &mut ChildSpawnerCommands, assets: &GameAssets, title: &str, size: f32) {
    parent.spawn((
        Text::new(title),
        ui_font(assets, size, true),
        TextColor(TEXT_TITLE),
        TextShadow {
            offset: Vec2::new(3.0, 4.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.85),
        },
    ));
}

fn spawn_divider(parent: &mut ChildSpawnerCommands, width: f32) {
    parent.spawn((
        Node {
            width: Val::Px(width),
            height: Val::Px(2.0),
            margin: UiRect::vertical(Val::Px(14.0)),
            ..default()
        },
        BackgroundColor(DIVIDER),
    ));
}

fn spawn_section_label(parent: &mut ChildSpawnerCommands, assets: &GameAssets, label: &str) {
    parent.spawn((
        Text::new(label),
        ui_font(assets, 16.0, false),
        TextColor(TEXT_SECTION),
    ));
}

fn spawn_hint(parent: &mut ChildSpawnerCommands, assets: &GameAssets, hint: &str) {
    parent.spawn((
        Node {
            width: Val::Px(640.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Text::new(hint),
        ui_font(assets, 13.0, false),
        TextColor(TEXT_MUTED),
        TextLayout::justify(Justify::Center),
    ));
}

fn spawn_notice(parent: &mut ChildSpawnerCommands, assets: &GameAssets, notice: &str) {
    parent.spawn((
        Text::new(notice),
        ui_font(assets, 14.0, false),
        TextColor(TEXT_INFO),
    ));
}

fn spawn_status(parent: &mut ChildSpawnerCommands, assets: &GameAssets, page: MenuPage) {
    parent.spawn((
        Node {
            width: Val::Px(640.0),
            height: Val::Px(20.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        Text::new(""),
        ui_font(assets, 14.0, false),
        TextColor(TEXT_INFO),
        TextLayout::justify(Justify::Center),
        MenuText::Status(page),
    ));
}

fn spawn_action_button(
    parent: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    page: MenuPage,
    order: usize,
    action: MenuAction,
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
            BackgroundColor(BUTTON_BACKGROUND),
            BorderColor::all(BUTTON_BORDER),
            PageAction {
                page,
                order,
                action,
            },
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(action.label()),
                ui_font(assets, 21.0, true),
                TextColor(TEXT_PRIMARY),
            ));
        });
}

fn spawn_field_button(
    parent: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    page: MenuPage,
    order: usize,
    field: MenuField,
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
            BackgroundColor(BUTTON_BACKGROUND),
            BorderColor::all(BUTTON_BORDER),
            PageAction {
                page,
                order,
                action: MenuAction::FocusField(field),
            },
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(field.placeholder()),
                ui_font(assets, 18.0, false),
                TextColor(TEXT_MUTED),
                MenuText::Field(field),
            ));
        });
}
