use std::net::{IpAddr, SocketAddr, UdpSocket};

use bevy::prelude::*;

use crate::gameplay::GameMode;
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
    Lobby,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuField {
    JoinAddress,
    ServerName,
    HostAddress,
    HostPort,
}

impl MenuField {
    pub(super) fn placeholder(self) -> &'static str {
        match self {
            Self::JoinAddress => "ENTER SERVER IP",
            Self::ServerName => "ENTER SERVER NAME",
            Self::HostAddress => "LOCAL IP",
            Self::HostPort => "7777",
        }
    }

    fn max_len(self) -> usize {
        match self {
            Self::ServerName => 32,
            Self::HostPort => 5,
            Self::JoinAddress | Self::HostAddress => 64,
        }
    }

    fn accepts(self, character: char) -> bool {
        match self {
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
    LeaveLobby,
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
            Self::LeaveLobby => "BACK TO MENU",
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

const JOIN_FIELDS: [MenuField; 1] = [MenuField::JoinAddress];
const HOST_FIELDS: [MenuField; 3] = [
    MenuField::ServerName,
    MenuField::HostAddress,
    MenuField::HostPort,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LobbyView {
    Hosting {
        server_name: String,
        endpoint: SocketAddr,
    },
    Joining {
        endpoint: SocketAddr,
    },
}

impl LobbyView {
    pub(super) fn mode(&self) -> &'static str {
        match self {
            Self::Hosting { .. } => "HOSTING",
            Self::Joining { .. } => "JOINING",
        }
    }

    pub(super) fn details(&self) -> String {
        match self {
            Self::Hosting {
                server_name,
                endpoint,
            } => format!("{server_name}  //  {endpoint}"),
            Self::Joining { endpoint } => format!("TARGET  {endpoint}"),
        }
    }
}

#[derive(Resource)]
pub(super) struct MenuState {
    pub(super) page: MenuPage,
    pub(super) selection: usize,
    pub(super) keyboard_active: bool,
    pub(super) focused: Option<MenuField>,
    pub(super) join_address: String,
    pub(super) server_name: String,
    pub(super) host_address: String,
    pub(super) host_port: String,
    pub(super) lobby: Option<LobbyView>,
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
            server_name: String::new(),
            host_address: String::new(),
            host_port: DEFAULT_PORT.to_string(),
            lobby: None,
            status: String::new(),
        }
    }
}

impl MenuState {
    pub(super) fn field_value(&self, field: MenuField) -> &str {
        match field {
            MenuField::JoinAddress => &self.join_address,
            MenuField::ServerName => &self.server_name,
            MenuField::HostAddress => &self.host_address,
            MenuField::HostPort => &self.host_port,
        }
    }

    fn field_value_mut(&mut self, field: MenuField) -> &mut String {
        match field {
            MenuField::JoinAddress => &mut self.join_address,
            MenuField::ServerName => &mut self.server_name,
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
    LobbyMode,
    LobbyDetails,
}

#[derive(Component, Clone, Copy)]
pub(super) struct PageAction {
    pub(super) page: MenuPage,
    pub(super) order: usize,
    pub(super) action: MenuAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuCommand {
    StartGame(GameMode),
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
        MenuPage::Main | MenuPage::Multiplayer | MenuPage::Lobby => &[],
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
    if value.len() >= field.max_len() {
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

fn validate_host(state: &MenuState) -> Result<(String, SocketAddr), &'static str> {
    let server_name = state.server_name.trim();
    if server_name.is_empty() {
        return Err("ENTER A SERVER NAME");
    }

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

    Ok((server_name.to_string(), SocketAddr::new(ip, port)))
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
            match parse_join_address(&state.join_address) {
                Ok(endpoint) => {
                    state.lobby = Some(LobbyView::Joining { endpoint });
                    state.open(MenuPage::Lobby);
                }
                Err(message) => state.status = message.to_string(),
            }
            None
        }
        MenuAction::SubmitHost => {
            match validate_host(state) {
                Ok((server_name, endpoint)) => {
                    state.lobby = Some(LobbyView::Hosting {
                        server_name,
                        endpoint,
                    });
                    state.open(MenuPage::Lobby);
                }
                Err(message) => state.status = message.to_string(),
            }
            None
        }
        MenuAction::LeaveLobby => {
            state.lobby = None;
            open_main_menu(state);
            None
        }
    }
}

pub(super) fn go_back(state: &mut MenuState) {
    match state.page {
        MenuPage::Main => {}
        MenuPage::Multiplayer => open_main_menu(state),
        MenuPage::Join | MenuPage::Host => state.open(MenuPage::Multiplayer),
        MenuPage::Lobby => {
            state.lobby = None;
            open_main_menu(state);
        }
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
            Self::Join | Self::Host | Self::Lobby => "",
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/menu.rs"]
mod tests;
