use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameMode {
    #[default]
    Survival,
}

impl GameMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Survival => "SURVIVAL",
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveGameMode(pub GameMode);

#[derive(Resource, Default)]
pub struct ObjectiveStatus {
    pub text: String,
}

impl ObjectiveStatus {
    pub fn set(&mut self, text: impl Into<String>) {
        self.text = text.into();
    }
}

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct MatchStats {
    pub kills: u32,
}

pub struct GameplayPlugin;

impl Plugin for GameplayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveGameMode>()
            .init_resource::<ObjectiveStatus>()
            .init_resource::<MatchStats>();
    }
}

pub fn mode_is(mode: GameMode) -> impl Fn(Res<ActiveGameMode>) -> bool {
    move |active| active.0 == mode
}
