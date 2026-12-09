use bevy::prelude::*;

use crate::assets::GameAssets;
use crate::session::{
    MatchResult, PlayerSlot, SessionCommand, SessionPhase, SessionRole, SessionState,
};
use crate::states::GameState;
use crate::ui_theme::{
    DIVIDER, MENU_BACKDROP, PANEL_BACKGROUND, PANEL_BORDER, TEXT_ERROR, TEXT_INFO, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECTION, TEXT_SUCCESS, TEXT_TITLE, framed_image, style_button, ui_font,
};

#[derive(Component, Clone, Copy)]
enum LobbyButton {
    Start,
    Retry,
    Leave,
}

#[derive(Component, Clone, Copy)]
enum LobbyText {
    ServerName,
    Address,
    InviteKey,
    Mode,
    Roster,
    Status,
}

pub struct LobbyPlugin;

impl Plugin for LobbyPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Lobby), spawn_lobby)
            .add_systems(
                Update,
                (lobby_input, sync_lobby_text, style_lobby_buttons)
                    .run_if(in_state(GameState::Lobby)),
            );
    }
}

fn spawn_lobby(mut commands: Commands, assets: Res<GameAssets>) {
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(MENU_BACKDROP),
            DespawnOnExit(GameState::Lobby),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(720.0),
                    height: Val::Px(560.0),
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
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("LOBBY"),
                    ui_font(&assets, 40.0, true),
                    TextColor(TEXT_TITLE),
                    TextShadow {
                        offset: Vec2::new(3.0, 4.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                    },
                ));
                panel.spawn((
                    Node {
                        width: Val::Px(520.0),
                        height: Val::Px(2.0),
                        margin: UiRect::vertical(Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(DIVIDER),
                ));
                panel.spawn((
                    Text::new(""),
                    ui_font(&assets, 22.0, true),
                    TextColor(TEXT_PRIMARY),
                    LobbyText::ServerName,
                ));
                panel.spawn((
                    Text::new(""),
                    ui_font(&assets, 14.0, false),
                    TextColor(TEXT_MUTED),
                    LobbyText::Address,
                ));
                panel.spawn((
                    Text::new(""),
                    ui_font(&assets, 12.0, false),
                    TextColor(TEXT_INFO),
                    LobbyText::InviteKey,
                ));
                panel.spawn((
                    Text::new(""),
                    ui_font(&assets, 15.0, false),
                    TextColor(TEXT_SECTION),
                    LobbyText::Mode,
                ));
                panel.spawn((
                    Node {
                        width: Val::Px(520.0),
                        height: Val::Px(150.0),
                        margin: UiRect::vertical(Val::Px(8.0)),
                        padding: UiRect::all(Val::Px(14.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.01, 0.02, 0.02, 0.7)),
                    BorderColor::all(PANEL_BORDER),
                    Text::new(""),
                    ui_font(&assets, 17.0, false),
                    TextColor(TEXT_PRIMARY),
                    LobbyText::Roster,
                ));
                panel.spawn((
                    Text::new(""),
                    ui_font(&assets, 15.0, false),
                    TextColor(TEXT_INFO),
                    LobbyText::Status,
                ));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|buttons| {
                        spawn_button(buttons, &assets, LobbyButton::Start, "START MATCH");
                        spawn_button(buttons, &assets, LobbyButton::Retry, "RETRY CONNECTION");
                        spawn_button(buttons, &assets, LobbyButton::Leave, "LEAVE");
                    });
            });
        });
}

fn spawn_button(
    parent: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    action: LobbyButton,
    label: &str,
) {
    parent
        .spawn((
            Button,
            action,
            Node {
                width: Val::Px(360.0),
                height: Val::Px(46.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.78)),
            BorderColor::all(Color::srgba(0.55, 0.58, 0.52, 0.65)),
        ))
        .with_children(|button| {
            button.spawn((
                Text::new(label),
                ui_font(assets, 19.0, true),
                TextColor(TEXT_PRIMARY),
            ));
        });
}

fn lobby_input(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Interaction, &LobbyButton), Changed<Interaction>>,
    session: Res<SessionState>,
    mut commands: MessageWriter<SessionCommand>,
) {
    let mut start = false;
    let mut retry = false;
    let mut leave = false;

    if keys.just_pressed(KeyCode::Escape) {
        leave = true;
    }
    if (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter))
        && session.is_client()
        && session.phase == SessionPhase::Failed
    {
        retry = true;
    }
    if (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter))
        && session.can_start()
    {
        start = true;
    }
    for (interaction, button) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match button {
            LobbyButton::Start if session.can_start() => start = true,
            LobbyButton::Retry if session.is_client() && session.phase == SessionPhase::Failed => {
                retry = true;
            }
            LobbyButton::Leave => leave = true,
            LobbyButton::Start | LobbyButton::Retry => {}
        }
    }

    if retry {
        commands.write(SessionCommand::RetryJoin);
    }
    if start {
        commands.write(SessionCommand::StartMatch);
    }
    if leave {
        commands.write(SessionCommand::Leave);
    }
}

fn sync_lobby_text(
    session: Res<SessionState>,
    mut texts: Query<(&LobbyText, &mut Text, &mut TextColor)>,
) {
    for (kind, mut text, mut color) in &mut texts {
        match kind {
            LobbyText::ServerName => {
                text.0 = if session.server_name.is_empty() {
                    "CONNECTING".to_string()
                } else {
                    session.server_name.clone()
                };
            }
            LobbyText::Address => {
                text.0 = session
                    .endpoint
                    .map(|endpoint| format!("ENDPOINT  {endpoint}"))
                    .unwrap_or_default();
            }
            LobbyText::InviteKey => {
                text.0 = if session.is_host() {
                    session
                        .invite_key
                        .as_ref()
                        .map(|key| format!("INVITE KEY  {}", key.0))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
            }
            LobbyText::Mode => {
                text.0 = format!("{}  //  {}", phase_label(&session), session.mode.label());
            }
            LobbyText::Roster => {
                text.0 = roster_text(&session);
            }
            LobbyText::Status => {
                let (message, tint) = status_text(&session);
                text.0 = message;
                color.0 = tint;
            }
        }
    }
}

fn phase_label(session: &SessionState) -> &'static str {
    match session.role {
        SessionRole::Host => "HOSTING",
        SessionRole::Client => match session.phase {
            SessionPhase::Connecting => "CONNECTING",
            SessionPhase::Connected => "SURVIVOR 2",
            SessionPhase::Failed => "DISCONNECTED",
            SessionPhase::Idle | SessionPhase::Hosting => "JOINING",
        },
        SessionRole::Offline => "OFFLINE",
    }
}

fn roster_text(session: &SessionState) -> String {
    let host = session
        .roster
        .iter()
        .find(|player| player.slot == PlayerSlot::Host);
    let client = session
        .roster
        .iter()
        .find(|player| player.slot == PlayerSlot::Client);

    let host_name = host.map(|player| player.name.as_str()).unwrap_or("EMPTY");
    let client_name = client
        .map(|player| player.name.as_str())
        .unwrap_or("WAITING");
    format!(
        "SQUAD\n\n[HOST]     {host_name}\n[SURVIVOR] {client_name}\n\n{}",
        if session.can_start() {
            "SQUAD READY"
        } else {
            "WAITING FOR SURVIVOR 2"
        }
    )
}

fn status_text(session: &SessionState) -> (String, Color) {
    if session.role == SessionRole::Host && session.phase == SessionPhase::Failed {
        return ("SERVER ERROR - RETURN TO MENU".to_string(), TEXT_ERROR);
    }
    if session.role == SessionRole::Client && session.phase == SessionPhase::Failed {
        return (
            if session.notice.is_empty() {
                "DISCONNECTED - RETURN TO MENU".to_string()
            } else {
                session.notice.clone()
            },
            TEXT_ERROR,
        );
    }
    if session.role == SessionRole::Client && session.phase == SessionPhase::Connecting {
        return ("CONNECTING TO HOST".to_string(), TEXT_INFO);
    }
    if let Some(result) = session.last_result {
        let success = result == MatchResult::Victory;
        return (
            format!("LAST MATCH: {}", result.label()),
            if success { TEXT_SUCCESS } else { TEXT_ERROR },
        );
    }
    if session.role == SessionRole::Host {
        if session.can_start() {
            ("PRESS ENTER OR START MATCH".to_string(), TEXT_INFO)
        } else {
            ("WAITING FOR SURVIVOR 2 TO JOIN".to_string(), TEXT_MUTED)
        }
    } else {
        ("WAITING FOR HOST TO START".to_string(), TEXT_INFO)
    }
}

fn style_lobby_buttons(
    session: Res<SessionState>,
    keys: Res<ButtonInput<KeyCode>>,
    mut buttons: Query<(
        &Interaction,
        &LobbyButton,
        &mut BackgroundColor,
        &mut BorderColor,
        &mut Node,
        &Children,
    )>,
    mut labels: Query<&mut Text>,
) {
    let keyboard_start = (keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::NumpadEnter))
        && session.can_start();
    for (interaction, button, mut background, mut border, mut node, children) in &mut buttons {
        let is_start = matches!(button, LobbyButton::Start);
        let is_retry = matches!(button, LobbyButton::Retry);
        let retry_enabled = session.is_client() && session.phase == SessionPhase::Failed;
        node.display = match button {
            LobbyButton::Start if !session.is_host() => Display::None,
            LobbyButton::Retry if !retry_enabled => Display::None,
            _ => Display::Flex,
        };
        let enabled = match button {
            LobbyButton::Start => session.can_start(),
            LobbyButton::Retry => retry_enabled,
            LobbyButton::Leave => true,
        };
        let highlighted = *interaction == Interaction::Hovered
            || (is_start && keyboard_start)
            || (is_retry
                && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter))
                && retry_enabled)
            || (matches!(button, LobbyButton::Leave) && keys.just_pressed(KeyCode::Escape));
        style_button(
            &mut background,
            &mut border,
            highlighted && enabled,
            *interaction == Interaction::Pressed && enabled,
            false,
        );
        if is_start {
            for child in children.iter() {
                if let Ok(mut text) = labels.get_mut(child) {
                    text.0 = if session.can_start() {
                        "START MATCH".to_string()
                    } else {
                        "WAITING FOR SURVIVOR 2".to_string()
                    };
                }
            }
        }
    }
}
