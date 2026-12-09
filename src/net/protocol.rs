use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::gameplay::{GameMode, MatchStats};
use crate::session::{LobbyPlayer, MatchResult};

#[derive(Message, Clone, Debug, Serialize, Deserialize)]
pub struct LobbySnapshot {
    pub server_name: String,
    pub roster: Vec<LobbyPlayer>,
    pub can_start: bool,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct MatchStarted {
    pub mode: GameMode,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct MatchEnded {
    pub result: MatchResult,
}

#[derive(Message, Clone, Debug, Serialize, Deserialize)]
pub struct ObjectiveUpdate {
    pub text: String,
}

#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct MatchStatsUpdate {
    pub kills: u32,
}

impl From<&MatchStats> for MatchStatsUpdate {
    fn from(stats: &MatchStats) -> Self {
        Self { kills: stats.kills }
    }
}
