use std::collections::VecDeque;
use std::io::{Error as IoError, ErrorKind};

use bevy::asset::{AssetLoader, LoadContext, LoadState, io::Reader};
use bevy::prelude::*;
use serde::Deserialize;

use crate::arena::{Arena, random_edge_point};
use crate::assets::GameAssets;
use crate::combat::{Dead, EnemyKilled};
use crate::enemy::{Enemy, EnemyKind, spawn_enemy};
use crate::gameplay::{GameMode, ObjectiveStatus, mode_is};
use crate::player::Player;
use crate::session::{MatchFinished, MatchResult, SessionRole, SessionState, authority_active};
use crate::states::{GameSet, GameState};

#[derive(Asset, TypePath)]
struct WaveScheduleAsset(WaveScheduleConfig);

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct WaveScheduleConfig {
    schema_version: u32,
    initial_delay_seconds: f32,
    waves: Vec<WaveConfig>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct WaveConfig {
    number: usize,
    size: usize,
    max_alive: usize,
    rest_after_seconds: f32,
    subwaves: Vec<SubwaveConfig>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct SubwaveConfig {
    delay_seconds: f32,
    spawn_interval_seconds: f32,
    monsters: Vec<MonsterCount>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct MonsterCount {
    #[serde(rename = "type")]
    kind: ConfigEnemyKind,
    count: usize,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum ConfigEnemyKind {
    FloatingMonster,
    MonsterSoldier,
}

impl From<ConfigEnemyKind> for EnemyKind {
    fn from(kind: ConfigEnemyKind) -> Self {
        match kind {
            ConfigEnemyKind::FloatingMonster => Self::FloatingMonster,
            ConfigEnemyKind::MonsterSoldier => Self::MonsterSoldier,
        }
    }
}

impl WaveScheduleConfig {
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported wave schedule schema version {}",
                self.schema_version
            ));
        }
        if !self.initial_delay_seconds.is_finite() || self.initial_delay_seconds < 0.0 {
            return Err("initial_delay_seconds must be finite and non-negative".to_string());
        }
        if self.waves.len() != 20 {
            return Err(format!(
                "expected exactly 20 waves, found {}",
                self.waves.len()
            ));
        }

        for (index, wave) in self.waves.iter().enumerate() {
            if wave.number != index + 1 {
                return Err(format!(
                    "wave at position {} must have number {}",
                    index + 1,
                    index + 1
                ));
            }
            if wave.size == 0 || wave.max_alive == 0 || wave.size < wave.max_alive {
                return Err(format!(
                    "wave {} must have size >= max_alive > 0",
                    wave.number
                ));
            }
            if wave.rest_after_seconds != 60.0 {
                return Err(format!("wave {} must have a 60-second rest", wave.number));
            }
            if wave.subwaves.is_empty() {
                return Err(format!("wave {} must contain a subwave", wave.number));
            }

            let mut scheduled_size = 0usize;
            for subwave in &wave.subwaves {
                if !subwave.delay_seconds.is_finite() || subwave.delay_seconds < 0.0 {
                    return Err(format!(
                        "wave {} subwave delay must be finite and non-negative",
                        wave.number
                    ));
                }
                if !subwave.spawn_interval_seconds.is_finite()
                    || subwave.spawn_interval_seconds <= 0.0
                {
                    return Err(format!(
                        "wave {} subwave spawn interval must be finite and positive",
                        wave.number
                    ));
                }
                if subwave.monsters.is_empty() {
                    return Err(format!(
                        "wave {} subwaves must schedule at least one monster",
                        wave.number
                    ));
                }
                for monster in &subwave.monsters {
                    if monster.count == 0 {
                        return Err(format!(
                            "wave {} monster counts must be positive",
                            wave.number
                        ));
                    }
                    scheduled_size = scheduled_size
                        .checked_add(monster.count)
                        .ok_or_else(|| format!("wave {} size overflows", wave.number))?;
                }
            }
            if scheduled_size != wave.size {
                return Err(format!(
                    "wave {} size is {}, but subwaves schedule {} monsters",
                    wave.number, wave.size, scheduled_size
                ));
            }
        }
        Ok(())
    }
}

#[derive(Default, TypePath)]
struct WaveScheduleLoader;

impl AssetLoader for WaveScheduleLoader {
    type Asset = WaveScheduleAsset;
    type Settings = ();
    type Error = IoError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let config: WaveScheduleConfig = serde_json::from_slice(&bytes)
            .map_err(|error| IoError::new(ErrorKind::InvalidData, error))?;
        config
            .validate()
            .map_err(|error| IoError::new(ErrorKind::InvalidData, error))?;
        Ok(WaveScheduleAsset(config))
    }

    fn extensions(&self) -> &[&str] {
        &["json"]
    }
}

#[derive(Resource)]
struct WaveScheduleHandle(Handle<WaveScheduleAsset>);

impl FromWorld for WaveScheduleHandle {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource::<AssetServer>();
        Self(asset_server.load("config/survival_waves.json"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum WavePhase {
    #[default]
    Loading,
    InitialDelay,
    Active,
    Intermission,
    Complete,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StatusKey {
    phase: WavePhase,
    wave_index: usize,
    total_waves: usize,
    displayed_seconds: u32,
    monsters_remaining: usize,
}

#[derive(Resource, Default)]
struct PublishedStatusKey(Option<StatusKey>);

struct SubwaveProgress {
    delay_seconds: f32,
    spawn_interval_seconds: f32,
    spawn_timer: f32,
    pending: VecDeque<EnemyKind>,
}

#[derive(Resource)]
struct WaveDirector {
    phase: WavePhase,
    wave_index: usize,
    total_waves: usize,
    seconds_remaining: f32,
    monsters_remaining: usize,
    wave_kills: usize,
    wave_size: usize,
    max_alive: usize,
    rest_after_seconds: f32,
    wave_elapsed: f32,
    subwaves: Vec<SubwaveProgress>,
}

impl Default for WaveDirector {
    fn default() -> Self {
        Self {
            phase: WavePhase::Loading,
            wave_index: 0,
            total_waves: 20,
            seconds_remaining: 0.0,
            monsters_remaining: 0,
            wave_kills: 0,
            wave_size: 0,
            max_alive: 0,
            rest_after_seconds: 60.0,
            wave_elapsed: 0.0,
            subwaves: Vec::new(),
        }
    }
}

impl WaveDirector {
    fn status_key(&self) -> StatusKey {
        let displayed_seconds = match self.phase {
            WavePhase::InitialDelay | WavePhase::Intermission => {
                displayed_seconds(self.seconds_remaining)
            }
            WavePhase::Loading | WavePhase::Active | WavePhase::Complete | WavePhase::Failed => 0,
        };

        StatusKey {
            phase: self.phase,
            wave_index: self.wave_index,
            total_waves: self.total_waves,
            displayed_seconds,
            monsters_remaining: self.monsters_remaining,
        }
    }

    fn status_text(&self) -> String {
        match self.phase {
            WavePhase::Loading => "LOADING SURVIVAL WAVES".to_string(),
            WavePhase::Failed => "WAVE DATA ERROR\nCHECK LOG".to_string(),
            WavePhase::InitialDelay => format!(
                "WAVE {:02}/{}\nSTARTS IN {}\nMONSTERS REMAINING {}",
                self.wave_index + 1,
                self.total_waves,
                format_wave_time(self.seconds_remaining),
                self.monsters_remaining
            ),
            WavePhase::Active => format!(
                "WAVE {:02}/{}\nMONSTERS REMAINING {}",
                self.wave_index + 1,
                self.total_waves,
                self.monsters_remaining
            ),
            WavePhase::Intermission if self.wave_index + 1 < self.total_waves => format!(
                "WAVE {:02} COMPLETED\nNEXT WAVE IN {}\nMONSTERS REMAINING 0",
                self.wave_index + 1,
                format_wave_time(self.seconds_remaining)
            ),
            WavePhase::Intermission => format!(
                "WAVE {:02} COMPLETED\nFINAL REST {}\nMONSTERS REMAINING 0",
                self.wave_index + 1,
                format_wave_time(self.seconds_remaining)
            ),
            WavePhase::Complete => format!(
                "WAVE {:02} COMPLETED\nALL {} WAVES COMPLETE",
                self.total_waves, self.total_waves
            ),
        }
    }
}

fn displayed_seconds(seconds: f32) -> u32 {
    seconds.ceil().max(0.0) as u32
}

fn format_wave_time(seconds: f32) -> String {
    let remaining = displayed_seconds(seconds);
    format!("{:02}:{:02}", remaining / 60, remaining % 60)
}

pub(super) struct SurvivalPlugin;

impl Plugin for SurvivalPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<WaveScheduleAsset>()
            .register_asset_loader(WaveScheduleLoader)
            .init_resource::<WaveScheduleHandle>()
            .init_resource::<WaveDirector>()
            .init_resource::<PublishedStatusKey>()
            .add_systems(
                OnEnter(GameState::Playing),
                reset_survival
                    .run_if(mode_is(GameMode::Survival))
                    .run_if(authority_active),
            )
            .add_systems(
                Update,
                (update_survival_waves, publish_survival_status)
                    .chain()
                    .in_set(GameSet::Director)
                    .run_if(authority_active)
                    .run_if(mode_is(GameMode::Survival)),
            );
    }
}

fn reset_survival(
    mut director: ResMut<WaveDirector>,
    mut objective: ResMut<ObjectiveStatus>,
    mut published_key: ResMut<PublishedStatusKey>,
) {
    *director = WaveDirector::default();
    objective.set(director.status_text());
    published_key.0 = None;
}

fn publish_survival_status(
    director: Res<WaveDirector>,
    mut objective: ResMut<ObjectiveStatus>,
    mut published_key: ResMut<PublishedStatusKey>,
) {
    let key = director.status_key();
    if published_key.0 == Some(key) {
        return;
    }

    objective.set(director.status_text());
    published_key.0 = Some(key);
}

fn update_survival_waves(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    arena: Res<Arena>,
    mut director: ResMut<WaveDirector>,
    schedule_handle: Res<WaveScheduleHandle>,
    schedules: Res<Assets<WaveScheduleAsset>>,
    asset_server: Res<AssetServer>,
    mut killed: MessageReader<EnemyKilled>,
    alive: Query<(), With<Enemy>>,
    players: Query<&Transform, (With<Player>, Without<Dead>)>,
    mut session: ResMut<SessionState>,
    mut finished: MessageWriter<MatchFinished>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    for _ in killed.read() {
        if director.phase == WavePhase::Active {
            director.wave_kills += 1;
            director.monsters_remaining = director.wave_size.saturating_sub(director.wave_kills);
        }
    }

    if matches!(director.phase, WavePhase::Complete | WavePhase::Failed) {
        return;
    }

    let Some(schedule) = schedules.get(&schedule_handle.0) else {
        if let Some(LoadState::Failed(error)) = asset_server.get_load_state(schedule_handle.0.id())
            && director.phase != WavePhase::Failed
        {
            error!("Failed to load survival wave schedule: {error}");
            director.phase = WavePhase::Failed;
        }
        return;
    };

    let dt = time.delta_secs();
    if director.phase == WavePhase::Loading {
        director.total_waves = schedule.0.waves.len();
        director.wave_index = 0;
        director.monsters_remaining = schedule.0.waves[0].size;
        director.seconds_remaining = schedule.0.initial_delay_seconds;
        director.phase = WavePhase::InitialDelay;
    }

    match director.phase {
        WavePhase::Loading | WavePhase::Failed | WavePhase::Complete => {}
        WavePhase::InitialDelay => {
            director.seconds_remaining = (director.seconds_remaining - dt).max(0.0);
            if director.seconds_remaining == 0.0 {
                start_wave(&mut director, &schedule.0.waves[0]);
            }
        }
        WavePhase::Active => {
            let player_positions: Vec<Vec2> = players
                .iter()
                .map(|transform| transform.translation.xy())
                .collect();
            if player_positions.is_empty() {
                return;
            }
            director.wave_elapsed += dt;
            let spawned = spawn_due_enemies(
                &mut commands,
                &assets,
                &arena,
                &mut director,
                &player_positions,
                alive.iter().count(),
                dt,
            );
            let all_subwaves_spawned = director
                .subwaves
                .iter()
                .all(|subwave| subwave.pending.is_empty());
            if all_subwaves_spawned
                && spawned == 0
                && alive.is_empty()
                && director.wave_kills >= director.wave_size
            {
                director.phase = WavePhase::Intermission;
                director.seconds_remaining = director.rest_after_seconds;
                director.monsters_remaining = 0;
            }
        }
        WavePhase::Intermission => {
            advance_intermission(&mut director, &schedule.0, dt);
        }
    }

    if director.phase == WavePhase::Complete && session.role == SessionRole::Host {
        socket_survival_victory(&mut session, &mut finished, &mut next_state);
    }
}

fn socket_survival_victory(
    session: &mut SessionState,
    finished: &mut MessageWriter<MatchFinished>,
    next_state: &mut NextState<GameState>,
) {
    let result = MatchResult::Victory;
    session.last_result = Some(result);
    finished.write(MatchFinished { result });
    next_state.set(GameState::Lobby);
}

fn advance_intermission(director: &mut WaveDirector, schedule: &WaveScheduleConfig, dt: f32) {
    director.seconds_remaining = (director.seconds_remaining - dt).max(0.0);
    if director.seconds_remaining != 0.0 {
        return;
    }

    if director.wave_index + 1 < schedule.waves.len() {
        let next_wave_index = director.wave_index + 1;
        start_wave(director, &schedule.waves[next_wave_index]);
    } else {
        director.phase = WavePhase::Complete;
    }
}

fn start_wave(director: &mut WaveDirector, wave: &WaveConfig) {
    director.phase = WavePhase::Active;
    director.wave_index = wave.number - 1;
    director.wave_size = wave.size;
    director.max_alive = wave.max_alive;
    director.rest_after_seconds = wave.rest_after_seconds;
    director.wave_elapsed = 0.0;
    director.wave_kills = 0;
    director.monsters_remaining = wave.size;
    director.seconds_remaining = 0.0;
    director.subwaves = wave
        .subwaves
        .iter()
        .map(|subwave| {
            let mut pending = VecDeque::new();
            for monster in &subwave.monsters {
                for _ in 0..monster.count {
                    pending.push_back(monster.kind.into());
                }
            }
            SubwaveProgress {
                delay_seconds: subwave.delay_seconds,
                spawn_interval_seconds: subwave.spawn_interval_seconds,
                spawn_timer: 0.0,
                pending,
            }
        })
        .collect();
}

fn spawn_due_enemies(
    commands: &mut Commands,
    assets: &GameAssets,
    arena: &Arena,
    director: &mut WaveDirector,
    player_positions: &[Vec2],
    alive_count: usize,
    dt: f32,
) -> usize {
    let mut spawned = 0;
    for subwave in &mut director.subwaves {
        if director.wave_elapsed < subwave.delay_seconds || subwave.pending.is_empty() {
            continue;
        }
        subwave.spawn_timer = (subwave.spawn_timer - dt).max(0.0);
        if subwave.spawn_timer > 0.0 {
            continue;
        }
        if alive_count + spawned >= director.max_alive {
            subwave.spawn_timer = 0.0;
            continue;
        }

        let Some(kind) = subwave.pending.pop_front() else {
            continue;
        };
        let clearance = 340.0_f32.min(arena.half.x.max(arena.half.y));
        let mut position = random_edge_point(arena, 40.0);
        for _ in 0..6 {
            if player_positions
                .iter()
                .all(|player| position.distance(*player) > clearance)
            {
                break;
            }
            position = random_edge_point(arena, 40.0);
        }
        spawn_enemy(commands, assets, kind, position);
        subwave.spawn_timer = subwave.spawn_interval_seconds;
        spawned += 1;
    }
    spawned
}

#[cfg(test)]
#[path = "../../tests/unit/survival.rs"]
mod tests;
