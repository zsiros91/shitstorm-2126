use std::net::SocketAddr;
use std::{fmt, fmt::Formatter};

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::gameplay::{ActiveGameMode, GameMode};
use crate::states::{GameState, Paused};

pub const DEFAULT_PORT: u16 = 7777;
pub const MAX_CLIENTS: usize = 1;
pub const PROTOCOL_ID: u64 = 0x5348_4954_5354_4f52;

#[derive(Clone, PartialEq, Eq)]
pub struct InviteKey(pub String);

impl InviteKey {
    pub fn derive_netcode_key(&self) -> [u8; 32] {
        blake3::derive_key("shitstorm-2126 netcode invite key", self.0.as_bytes())
    }
}

impl fmt::Debug for InviteKey {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("InviteKey([REDACTED])")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionRole {
    #[default]
    Offline,
    Host,
    Client,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerSlot {
    #[default]
    Host,
    Client,
}

impl PlayerSlot {
    pub fn label(self) -> &'static str {
        match self {
            Self::Host => "HOST",
            Self::Client => "SURVIVOR 2",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionPhase {
    #[default]
    Idle,
    Hosting,
    Connecting,
    Connected,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LobbyPlayer {
    pub slot: PlayerSlot,
    pub name: String,
}

impl LobbyPlayer {
    pub fn host() -> Self {
        Self {
            slot: PlayerSlot::Host,
            name: "HOST".to_string(),
        }
    }

    pub fn client() -> Self {
        Self {
            slot: PlayerSlot::Client,
            name: "SURVIVOR 2".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchResult {
    #[default]
    Defeat,
    Victory,
    Disconnected,
    Abandoned,
}

impl MatchResult {
    pub fn label(self) -> &'static str {
        match self {
            Self::Victory => "SURVIVED",
            Self::Defeat => "OVERRUN",
            Self::Disconnected => "CONNECTION LOST",
            Self::Abandoned => "SQUAD ABANDONED",
        }
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct SessionState {
    pub role: SessionRole,
    pub phase: SessionPhase,
    pub local_slot: PlayerSlot,
    pub server_name: String,
    pub endpoint: Option<SocketAddr>,
    pub invite_key: Option<InviteKey>,
    pub roster: Vec<LobbyPlayer>,
    pub mode: GameMode,
    pub notice: String,
    pub last_result: Option<MatchResult>,
}

impl SessionState {
    pub fn is_online(&self) -> bool {
        self.role != SessionRole::Offline
    }

    pub fn is_host(&self) -> bool {
        self.role == SessionRole::Host
    }

    pub fn is_client(&self) -> bool {
        self.role == SessionRole::Client
    }

    pub fn authority(&self) -> bool {
        self.role != SessionRole::Client
    }

    pub fn can_start(&self) -> bool {
        self.is_host()
            && self
                .roster
                .iter()
                .any(|player| player.slot == PlayerSlot::Host)
            && self
                .roster
                .iter()
                .any(|player| player.slot == PlayerSlot::Client)
    }

    pub fn begin_host(&mut self, server_name: String, endpoint: SocketAddr, invite_key: InviteKey) {
        self.role = SessionRole::Host;
        self.phase = SessionPhase::Hosting;
        self.local_slot = PlayerSlot::Host;
        self.server_name = server_name;
        self.endpoint = Some(endpoint);
        self.invite_key = Some(invite_key);
        self.roster = vec![LobbyPlayer::host()];
        self.mode = GameMode::Survival;
        self.notice.clear();
        self.last_result = None;
    }

    pub fn begin_join(&mut self, endpoint: SocketAddr, invite_key: InviteKey) {
        self.role = SessionRole::Client;
        self.phase = SessionPhase::Connecting;
        self.local_slot = PlayerSlot::Client;
        self.server_name = "CONNECTING".to_string();
        self.endpoint = Some(endpoint);
        self.invite_key = Some(invite_key);
        self.roster.clear();
        self.mode = GameMode::Survival;
        self.notice.clear();
        self.last_result = None;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn add_client(&mut self) {
        if !self
            .roster
            .iter()
            .any(|player| player.slot == PlayerSlot::Client)
        {
            self.roster.push(LobbyPlayer::client());
        }
        self.phase = SessionPhase::Connected;
        self.notice.clear();
    }

    pub fn remove_client(&mut self) {
        self.roster.retain(|player| player.slot == PlayerSlot::Host);
        if self.is_host() {
            self.phase = SessionPhase::Hosting;
        }
    }

    pub fn retry_join(&mut self) -> bool {
        if !self.is_client()
            || self.phase != SessionPhase::Failed
            || self.endpoint.is_none()
            || self.invite_key.is_none()
        {
            return false;
        }

        self.phase = SessionPhase::Connecting;
        self.notice.clear();
        true
    }
}

use crate::interaction::InteractKind;

/// Longest frame time a single client input may cover, so a hitch or a bad
/// packet cannot move a player further than a normal step would.
pub const MAX_INPUT_DT: f32 = 0.1;

/// One client frame of input. The host simulates exactly `dt` seconds for it,
/// which lets the client replay unacknowledged inputs identically.
#[derive(Message, Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct PlayerInput {
    pub seq: u32,
    pub dt: f32,
    pub movement: Vec2,
    pub sprint: bool,
    pub aim: f32,
    pub fire: bool,
    /// Maintenance / heal key currently held, applied by the host.
    pub interact: Option<InteractKind>,
}

/// Last client input simulated by the host and the motion state it left behind.
/// The client reconciles its prediction from this and replays newer inputs.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InputAck {
    pub seq: u32,
    pub velocity: Vec2,
    pub stamina: f32,
    pub stamina_delay: f32,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerAction {
    Reload,
    SwitchWeapon(u8),
    PlaceTurret,
    /// Tárgyfelvétel kérése (Q); a host dönti el, mit vesz fel.
    Pickup,
    /// Inventory: `amount` darab áthelyezése a `from` slotból a `to` slotba.
    MoveItem {
        from: u8,
        to: u8,
        amount: u8,
    },
    /// Inventory: `amount` darab eldobása a `slot` slotból a világba.
    DropItem {
        slot: u8,
        amount: u8,
    },
}

#[derive(Message, Clone, Copy, Debug)]
pub struct SlotAction {
    pub slot: PlayerSlot,
    pub action: PlayerAction,
}

#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum SessionCommand {
    Host {
        server_name: String,
        endpoint: SocketAddr,
        invite_key: InviteKey,
    },
    Join {
        endpoint: SocketAddr,
        invite_key: InviteKey,
    },
    RetryJoin,
    StartMatch,
    Leave,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct MatchFinished {
    pub result: MatchResult,
}

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SessionState>()
            .add_message::<SessionCommand>()
            .add_message::<MatchFinished>()
            .add_message::<SlotAction>()
            .add_systems(PreUpdate, handle_session_commands);
    }
}

fn handle_session_commands(
    mut commands: MessageReader<SessionCommand>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut session: ResMut<SessionState>,
    mut active_mode: ResMut<ActiveGameMode>,
) {
    for command in commands.read() {
        match command {
            SessionCommand::Host {
                server_name,
                endpoint,
                invite_key,
            } => {
                if *state.get() != GameState::Menu {
                    continue;
                }
                session.begin_host(server_name.clone(), *endpoint, invite_key.clone());
                next_state.set(GameState::Lobby);
            }
            SessionCommand::Join {
                endpoint,
                invite_key,
            } => {
                if *state.get() != GameState::Menu {
                    continue;
                }
                session.begin_join(*endpoint, invite_key.clone());
                next_state.set(GameState::Lobby);
            }
            SessionCommand::RetryJoin => {
                if *state.get() == GameState::Lobby {
                    session.retry_join();
                }
            }
            SessionCommand::StartMatch => {
                if *state.get() != GameState::Lobby || !session.can_start() {
                    continue;
                }
                active_mode.0 = session.mode;
                next_state.set(GameState::Playing);
            }
            SessionCommand::Leave => {
                if *state.get() == GameState::Menu {
                    continue;
                }
                session.reset();
                next_state.set(GameState::Menu);
            }
        }
    }
}

pub fn authority_active(
    session: Res<SessionState>,
    state: Res<State<GameState>>,
    paused: Res<Paused>,
) -> bool {
    *state.get() == GameState::Playing && !paused.0 && session.authority()
}

#[cfg(test)]
#[path = "../../tests/unit/session.rs"]
mod tests;
