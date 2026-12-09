use std::net::{IpAddr, SocketAddr, UdpSocket};

use bevy::prelude::*;

use crate::gameplay::GameMode;
use crate::session::InviteKey;
use crate::states::GameState;

mod input;
mod pages;
mod style;

pub const DEFAULT_PORT: u16 = 7777;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MenuPage {
    #[default]
    Main,
    Multiplayer,
    Join,
    Host,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuField {
    JoinAddress,
    JoinInviteKey,
    ServerName,
    HostInviteKey,
    HostAddress,
    HostPort,
}

impl MenuField {
    pub(super) fn placeholder(self) -> &'static str {
        match self {
            Self::JoinAddress => "ENTER SERVER IP",
            Self::JoinInviteKey => "ENTER INVITE KEY",
            Self::ServerName => "ENTER SERVER NAME",
            Self::HostInviteKey => "ENTER INVITE KEY",
            Self::HostAddress => "LOCAL IP",
            Self::HostPort => "7777",
        }
    }

    fn max_len(self) -> Option<usize> {
        match self {
            Self::JoinInviteKey | Self::HostInviteKey => None,
            Self::ServerName => Some(32),
            Self::HostPort => Some(5),
            Self::JoinAddress | Self::HostAddress => Some(64),
        }
    }

    fn accepts(self, character: char) -> bool {
        match self {
            Self::JoinInviteKey | Self::HostInviteKey => true,
            Self::JoinAddress | Self::HostAddress => {
                character.is_ascii_hexdigit() || matches!(character, '.' | ':' | '[' | ']')
            }
            Self::ServerName => {
                character.is_ascii_alphanumeric() || matches!(character, ' ' | '_' | '-')
            }
            Self::HostPort => character.is_ascii_digit(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuAction {
    StartGame(GameMode),
    OpenMultiplayer,
    OpenSettings,
    Exit,
    OpenJoin,
    OpenHost,
    BackToMain,
    BackToMultiplayer,
    FocusField(MenuField),
    SubmitJoin,
    SubmitHost,
}

impl MenuAction {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::StartGame(mode) => mode.label(),
            Self::OpenMultiplayer => "MULTIPLAYER",
            Self::OpenSettings => "SETTINGS",
            Self::Exit => "EXIT",
            Self::OpenJoin => "JOIN GAME",
            Self::OpenHost => "HOST GAME",
            Self::BackToMain | Self::BackToMultiplayer => "BACK",
            Self::FocusField(field) => field.placeholder(),
            Self::SubmitJoin => "JOIN",
            Self::SubmitHost => "HOST",
        }
    }
}

pub(super) const MAIN_ACTIONS: [MenuAction; 4] = [
    MenuAction::StartGame(GameMode::Survival),
    MenuAction::OpenMultiplayer,
    MenuAction::OpenSettings,
    MenuAction::Exit,
];

pub(super) const MULTIPLAYER_ACTIONS: [MenuAction; 3] = [
    MenuAction::OpenJoin,
    MenuAction::OpenHost,
    MenuAction::BackToMain,
];

const JOIN_FIELDS: [MenuField; 2] = [MenuField::JoinAddress, MenuField::JoinInviteKey];
const HOST_FIELDS: [MenuField; 4] = [
    MenuField::ServerName,
    MenuField::HostInviteKey,
    MenuField::HostAddress,
    MenuField::HostPort,
];

#[derive(Resource)]
pub(super) struct MenuState {
    pub(super) page: MenuPage,
    pub(super) selection: usize,
    pub(super) keyboard_active: bool,
    pub(super) focused: Option<MenuField>,
    pub(super) join_address: String,
    pub(super) join_invite_key: String,
    pub(super) server_name: String,
    pub(super) host_invite_key: String,
    pub(super) host_address: String,
    pub(super) host_port: String,
    pub(super) status: String,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            page: MenuPage::Main,
            selection: 0,
            keyboard_active: false,
            focused: None,
            join_address: String::new(),
            join_invite_key: String::new(),
            server_name: String::new(),
            host_invite_key: String::new(),
            host_address: String::new(),
            host_port: DEFAULT_PORT.to_string(),
            status: String::new(),
        }
    }
}

impl MenuState {
    pub(super) fn field_value(&self, field: MenuField) -> &str {
        match field {
            MenuField::JoinAddress => &self.join_address,
            MenuField::JoinInviteKey => &self.join_invite_key,
            MenuField::ServerName => &self.server_name,
            MenuField::HostInviteKey => &self.host_invite_key,
            MenuField::HostAddress => &self.host_address,
            MenuField::HostPort => &self.host_port,
        }
    }

    fn field_value_mut(&mut self, field: MenuField) -> &mut String {
        match field {
            MenuField::JoinAddress => &mut self.join_address,
            MenuField::JoinInviteKey => &mut self.join_invite_key,
            MenuField::ServerName => &mut self.server_name,
            MenuField::HostInviteKey => &mut self.host_invite_key,
            MenuField::HostAddress => &mut self.host_address,
            MenuField::HostPort => &mut self.host_port,
        }
    }

    fn open(&mut self, page: MenuPage) {
        self.page = page;
        self.selection = 0;
        self.focused = None;
        self.status.clear();
    }
}

#[derive(Component, Clone, Copy)]
pub(super) enum MenuText {
    Field(MenuField),
    Status(MenuPage),
}

#[derive(Component, Clone, Copy)]
pub(super) struct PageAction {
    pub(super) page: MenuPage,
    pub(super) order: usize,
    pub(super) action: MenuAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MenuCommand {
    StartGame(GameMode),
    Host {
        server_name: String,
        endpoint: SocketAddr,
        invite_key: InviteKey,
    },
    Join {
        endpoint: SocketAddr,
        invite_key: InviteKey,
    },
    Exit,
}

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuState>()
            .add_systems(
                OnEnter(GameState::Menu),
                (reset_menu_state, pages::spawn_menu).chain(),
            )
            .add_systems(
                Update,
                (
                    input::menu_keyboard_input,
                    input::menu_mouse_input,
                    style::sync_menu_pages,
                    style::sync_menu_text,
                    style::style_menu_buttons,
                )
                    .chain()
                    .run_if(in_state(GameState::Menu)),
            );
    }
}

fn reset_menu_state(mut state: ResMut<MenuState>) {
    *state = MenuState {
        host_address: detected_local_ip(),
        ..default()
    };
}

fn detected_local_ip() -> String {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("8.8.8.8:80")?;
            socket.local_addr()
        })
        .map(|address| address.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string())
}

pub(super) fn page_fields(page: MenuPage) -> &'static [MenuField] {
    match page {
        MenuPage::Join => &JOIN_FIELDS,
        MenuPage::Host => &HOST_FIELDS,
        MenuPage::Main | MenuPage::Multiplayer => &[],
    }
}

pub(super) fn cycle_focus(state: &mut MenuState, backward: bool) {
    let fields = page_fields(state.page);
    if fields.is_empty() {
        state.focused = None;
        return;
    }

    let current = state
        .focused
        .and_then(|field| fields.iter().position(|candidate| *candidate == field));
    let next = match (current, backward) {
        (Some(index), true) => (index + fields.len() - 1) % fields.len(),
        (Some(index), false) => (index + 1) % fields.len(),
        (None, true) => fields.len() - 1,
        (None, false) => 0,
    };
    state.focused = Some(fields[next]);
}

pub(super) fn push_field_char(state: &mut MenuState, field: MenuField, character: char) -> bool {
    if !field.accepts(character) {
        return false;
    }

    let value = state.field_value_mut(field);
    if field
        .max_len()
        .is_some_and(|max_len| value.len() >= max_len)
    {
        return false;
    }

    value.push(character);
    true
}

pub(super) fn pop_field_char(state: &mut MenuState, field: MenuField) -> bool {
    state.field_value_mut(field).pop().is_some()
}

pub(super) fn parse_join_address(input: &str) -> Result<SocketAddr, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Err("ENTER A SERVER IP ADDRESS");
    }

    if let Ok(address) = input.parse::<SocketAddr>() {
        if address.port() == 0 {
            return Err("INVALID PORT (1-65535)");
        }
        return Ok(address);
    }

    match input.parse::<IpAddr>() {
        Ok(ip) => Ok(SocketAddr::new(ip, DEFAULT_PORT)),
        Err(_) => Err("INVALID ADDRESS (USE IP OR IP:PORT)"),
    }
}

pub(super) fn parse_invite_key(input: &str) -> Result<InviteKey, &'static str> {
    if input.is_empty() {
        return Err("INVITE KEY CANNOT BE EMPTY");
    }

    Ok(InviteKey(input.to_string()))
}

fn validate_host(state: &MenuState) -> Result<(String, SocketAddr, InviteKey), &'static str> {
    let server_name = state.server_name.trim();
    if server_name.is_empty() {
        return Err("ENTER A SERVER NAME");
    }

    let invite_key = parse_invite_key(&state.host_invite_key).map_err(|_| "ENTER AN INVITE KEY")?;
    let ip = state
        .host_address
        .trim()
        .parse::<IpAddr>()
        .map_err(|_| "INVALID SERVER IP ADDRESS")?;
    let port = state
        .host_port
        .trim()
        .parse::<u16>()
        .map_err(|_| "INVALID PORT (1-65535)")?;
    if port == 0 {
        return Err("INVALID PORT (1-65535)");
    }

    Ok((
        server_name.to_string(),
        SocketAddr::new(ip, port),
        invite_key,
    ))
}

pub(super) fn activate_menu(state: &mut MenuState, action: MenuAction) -> Option<MenuCommand> {
    match action {
        MenuAction::StartGame(mode) => {
            state.focused = None;
            Some(MenuCommand::StartGame(mode))
        }
        MenuAction::OpenMultiplayer => {
            state.open(MenuPage::Multiplayer);
            None
        }
        MenuAction::OpenSettings => {
            state.status = "SETTINGS ARE COMING SOON".to_string();
            None
        }
        MenuAction::Exit => Some(MenuCommand::Exit),
        MenuAction::OpenJoin => {
            state.open(MenuPage::Join);
            None
        }
        MenuAction::OpenHost => {
            state.open(MenuPage::Host);
            None
        }
        MenuAction::BackToMain => {
            open_main_menu(state);
            None
        }
        MenuAction::BackToMultiplayer => {
            state.open(MenuPage::Multiplayer);
            None
        }
        MenuAction::FocusField(field) => {
            state.status.clear();
            state.focused = Some(field);
            None
        }
        MenuAction::SubmitJoin => {
            let endpoint = match parse_join_address(&state.join_address) {
                Ok(endpoint) => endpoint,
                Err(message) => {
                    state.status = message.to_string();
                    return None;
                }
            };
            match parse_invite_key(&state.join_invite_key) {
                Ok(invite_key) => Some(MenuCommand::Join {
                    endpoint,
                    invite_key,
                }),
                Err(message) => {
                    state.status = message.to_string();
                    None
                }
            }
        }
        MenuAction::SubmitHost => match validate_host(state) {
            Ok((server_name, endpoint, invite_key)) => Some(MenuCommand::Host {
                server_name,
                endpoint,
                invite_key,
            }),
            Err(message) => {
                state.status = message.to_string();
                None
            }
        },
    }
}

pub(super) fn go_back(state: &mut MenuState) {
    match state.page {
        MenuPage::Main => {}
        MenuPage::Multiplayer => open_main_menu(state),
        MenuPage::Join | MenuPage::Host => state.open(MenuPage::Multiplayer),
    }
}

fn open_main_menu(state: &mut MenuState) {
    state.open(MenuPage::Main);
    state.selection = MAIN_ACTIONS
        .iter()
        .position(|action| *action == MenuAction::OpenMultiplayer)
        .expect("multiplayer action must exist");
}

impl MenuPage {
    pub(super) fn default_status(self) -> &'static str {
        match self {
            Self::Main => "SELECT A MODE",
            Self::Multiplayer => "CHOOSE HOW TO PLAY",
            Self::Join | Self::Host => "",
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/menu.rs"]
mod tests;
