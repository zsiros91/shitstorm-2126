//! F3 performance overlay: frame times, entity counts and network throughput.
//!
//! For per-system timings use Tracy instead: `cargo run --release --features profiling`.

use bevy::prelude::*;
use bevy_replicon::prelude::{ClientStats, ConnectedClientStats};

use crate::assets::GameAssets;
use crate::combat::ProjectileVisual;
use crate::enemy::EnemyVisual;
use crate::session::{SessionRole, SessionState};
use crate::states::GameState;
use crate::turret::TurretState;
use crate::ui_theme::ui_font;

const REFRESH_SECONDS: f32 = 0.5;

#[derive(Component)]
struct PerfOverlay;

/// Frame timing gathered over the current refresh window.
#[derive(Resource, Default)]
struct FrameWindow {
    elapsed: f32,
    frames: u32,
    worst: f32,
}

pub(crate) struct FrameSample {
    pub average_ms: f32,
    pub worst_ms: f32,
}

pub(crate) struct Counts {
    pub entities: usize,
    pub enemies: usize,
    pub projectiles: usize,
    pub turrets: usize,
}

pub(crate) struct NetSample {
    pub rtt_ms: f64,
    pub up_bps: f64,
    pub down_bps: f64,
    pub loss_percent: f64,
}

impl FrameWindow {
    /// Returns the window's timing once it is long enough, and starts a new one.
    fn record(&mut self, delta: f32) -> Option<FrameSample> {
        self.elapsed += delta;
        self.frames += 1;
        self.worst = self.worst.max(delta);
        if self.elapsed < REFRESH_SECONDS {
            return None;
        }
        let sample = FrameSample {
            average_ms: self.elapsed / self.frames as f32 * 1000.0,
            worst_ms: self.worst * 1000.0,
        };
        *self = Self::default();
        Some(sample)
    }
}

pub(crate) fn format_overlay(
    frame: &FrameSample,
    counts: &Counts,
    net: Option<&NetSample>,
) -> String {
    let mut text = format!(
        "FRAME {:.1} MS AVG   {:.1} MS WORST   {:.0} FPS\nENTITIES {}   ENEMIES {}   PROJECTILES {}   TURRETS {}",
        frame.average_ms,
        frame.worst_ms,
        1000.0 / frame.average_ms.max(0.001),
        counts.entities,
        counts.enemies,
        counts.projectiles,
        counts.turrets,
    );
    match net {
        Some(net) => text.push_str(&format!(
            "\nNET RTT {:.0} MS   UP {:.1} KB/S   DOWN {:.1} KB/S   LOSS {:.1}%",
            net.rtt_ms,
            net.up_bps / 1024.0,
            net.down_bps / 1024.0,
            net.loss_percent,
        )),
        None => text.push_str("\nNET OFFLINE"),
    }
    text
}

pub struct PerfPlugin;

impl Plugin for PerfPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameWindow>()
            .add_systems(OnEnter(GameState::Playing), spawn_overlay)
            .add_systems(
                Update,
                (toggle_overlay, update_overlay).run_if(in_state(GameState::Playing)),
            );
    }
}

fn spawn_overlay(mut commands: Commands, assets: Res<GameAssets>) {
    // `SHITSTORM_PERF` starts the overlay visible, for unattended captures.
    let visibility = if std::env::var("SHITSTORM_PERF").is_ok() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(6.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            visibility,
            PerfOverlay,
            DespawnOnExit(GameState::Playing),
        ))
        .with_child((
            Text::new(""),
            ui_font(&assets, 12.0, false),
            TextColor(Color::srgb(0.72, 0.95, 0.78)),
            TextShadow {
                offset: Vec2::new(1.0, 1.0),
                color: Color::srgba(0.0, 0.0, 0.0, 0.9),
            },
            TextLayout::justify(Justify::Center),
        ));
}

fn toggle_overlay(
    keys: Res<ButtonInput<KeyCode>>,
    mut overlay: Single<&mut Visibility, With<PerfOverlay>>,
) {
    if keys.just_pressed(KeyCode::F3) {
        **overlay = match **overlay {
            Visibility::Hidden => Visibility::Inherited,
            _ => Visibility::Hidden,
        };
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_overlay(
    time: Res<Time<Real>>,
    session: Res<SessionState>,
    mut window: ResMut<FrameWindow>,
    overlay: Single<(&Visibility, &Children), With<PerfOverlay>>,
    mut texts: Query<&mut Text>,
    entities: Query<Entity>,
    enemies: Query<(), With<EnemyVisual>>,
    projectiles: Query<(), With<ProjectileVisual>>,
    turrets: Query<(), With<TurretState>>,
    client_stats: Option<Res<ClientStats>>,
    connected: Query<&ConnectedClientStats>,
) {
    let Some(frame) = window.record(time.delta_secs()) else {
        return;
    };
    let (visibility, children) = *overlay;
    if *visibility == Visibility::Hidden {
        return;
    }

    let counts = Counts {
        entities: entities.iter().count(),
        enemies: enemies.iter().count(),
        projectiles: projectiles.iter().count(),
        turrets: turrets.iter().count(),
    };
    let net = match session.role {
        SessionRole::Offline => None,
        SessionRole::Client => client_stats.map(|stats| NetSample {
            rtt_ms: stats.rtt * 1000.0,
            up_bps: stats.sent_bps,
            down_bps: stats.received_bps,
            loss_percent: stats.packet_loss,
        }),
        SessionRole::Host => Some(connected.iter().fold(
            NetSample {
                rtt_ms: 0.0,
                up_bps: 0.0,
                down_bps: 0.0,
                loss_percent: 0.0,
            },
            |total, stats| NetSample {
                rtt_ms: total.rtt_ms.max(stats.0.rtt * 1000.0),
                up_bps: total.up_bps + stats.0.sent_bps,
                down_bps: total.down_bps + stats.0.received_bps,
                loss_percent: total.loss_percent.max(stats.0.packet_loss),
            },
        )),
    };

    let label = format_overlay(&frame, &counts, net.as_ref());
    for child in children {
        if let Ok(mut text) = texts.get_mut(*child) {
            text.0 = label.clone();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/perf.rs"]
mod tests;
