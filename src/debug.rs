use bevy::log::info;
use bevy::math::Isometry2d;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowPosition};

use crate::assets::GameAssets;
use crate::collision::{Collider, StaticCollider};
use crate::combat::Hurtbox;
use crate::enemy::Enemy;
use crate::player::Player;
use crate::session::{InviteKey, SessionCommand, SessionState};
use crate::states::{GameSet, GameState};
use std::net::SocketAddr;

#[derive(Resource, Default)]
pub struct DebugFlags {
    pub show_colliders: bool,
    pub god_mode: bool,
    pub slow_mo: bool,
    pub auto_start: bool,
    /// `SHITSTORM_HOST=ip:port` / `SHITSTORM_JOIN=ip:port` host or join a session
    /// on startup (the host also starts the match once the guest is in), so two
    /// local processes can be launched for network captures and profiling.
    pub auto_session: Option<AutoSession>,
    /// Scripted walk + fire sequence (`SHITSTORM_DEMO_INPUT`), used to
    /// capture gameplay screenshots without a real mouse or keyboard.
    pub demo_input: bool,
    pub screenshot: Option<(String, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoSession {
    Host(SocketAddr),
    Join(SocketAddr),
}

const AUTO_SESSION_KEY: &str = "debug-session";

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebugFlags>()
            .add_systems(Startup, read_env_flags)
            .add_systems(Update, toggle_window_mode)
            .add_systems(Update, auto_start.run_if(in_state(GameState::Menu)))
            .add_systems(Update, auto_session)
            .add_systems(Update, auto_screenshot)
            .add_systems(
                Update,
                demo_input
                    .before(GameSet::Input)
                    .run_if(demo_enabled)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                (debug_keys, debug_draw, debug_status).run_if(in_state(GameState::Playing)),
            );
    }
}

fn toggle_window_mode(
    keys: Res<ButtonInput<KeyCode>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if !keys.just_pressed(KeyCode::F10) {
        return;
    }

    if matches!(window.mode, WindowMode::Windowed) {
        window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Primary);
    } else {
        window.mode = WindowMode::Windowed;
        window.resolution.set(1280.0, 720.0);
        window.position = WindowPosition::Centered(MonitorSelection::Primary);
    }
}

fn demo_enabled(flags: Res<DebugFlags>) -> bool {
    flags.demo_input
}

fn read_env_flags(mut flags: ResMut<DebugFlags>) {
    flags.auto_start = std::env::var("SHITSTORM_AUTOSTART").is_ok();
    flags.auto_session = ["SHITSTORM_HOST", "SHITSTORM_JOIN"]
        .into_iter()
        .find_map(|name| {
            let endpoint = std::env::var(name).ok()?.parse::<SocketAddr>().ok()?;
            Some(if name == "SHITSTORM_HOST" {
                AutoSession::Host(endpoint)
            } else {
                AutoSession::Join(endpoint)
            })
        });
    flags.demo_input = std::env::var("SHITSTORM_DEMO_INPUT").is_ok();
    if flags.demo_input {
        // keep the scripted run alive long enough to capture the shot
        flags.god_mode = true;
    }
    if let Ok(path) = std::env::var("SHITSTORM_SCREENSHOT") {
        let delay = std::env::var("SHITSTORM_SCREENSHOT_DELAY")
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap_or(5.0);
        flags.screenshot = Some((path, delay));
    }
}

fn debug_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut flags: ResMut<DebugFlags>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut commands: Commands,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if keys.just_pressed(KeyCode::F1) {
        flags.show_colliders = !flags.show_colliders;
        info!(
            "collision overlay={} (cyan=player body, magenta=player hurtbox, green=enemies, amber=obstacles)",
            flags.show_colliders
        );
    }

    if keys.just_pressed(KeyCode::F4) {
        flags.slow_mo = !flags.slow_mo;
        virtual_time.set_relative_speed(if flags.slow_mo { 0.25 } else { 1.0 });
    }

    if keys.just_pressed(KeyCode::F5) {
        flags.god_mode = !flags.god_mode;
        info!("god_mode={}", flags.god_mode);
    }

    if keys.just_pressed(KeyCode::F7) {
        next_state.set(GameState::GameOver);
    }

    if keys.just_pressed(KeyCode::F12) {
        let path = std::env::var("SHITSTORM_SCREENSHOT").unwrap_or_else(|_| {
            std::env::temp_dir()
                .join("shitstorm_shot.png")
                .to_string_lossy()
                .into_owned()
        });
        info!("saving screenshot to {path}");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
}

/// Scripted input for `SHITSTORM_DEMO_INPUT`, used for gameplay screenshots.
fn demo_input(
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    *elapsed += time.delta_secs();
    let t = *elapsed;
    let size = window.size();
    window.set_cursor_position(Some(Vec2::new(size.x * 0.6, size.y * 0.4)));

    // walk north, cut east, then stand and shoot
    let step = if t < 2.0 {
        Some(KeyCode::KeyW)
    } else if t < 3.6 {
        Some(KeyCode::KeyD)
    } else {
        None
    };
    for key in [KeyCode::KeyW, KeyCode::KeyD] {
        if step == Some(key) {
            keys.press(key);
        } else {
            keys.release(key);
        }
    }

    // flash the collider overlay for one frame so screenshots can show it
    if (1.0..1.15).contains(&t) {
        keys.press(KeyCode::F1);
    } else {
        keys.release(KeyCode::F1);
    }

    // one long burst: the magazine runs dry and the reload strip shows
    let firing = (4.2..7.4).contains(&t);
    if firing {
        mouse.press(MouseButton::Left);
    } else {
        mouse.release(MouseButton::Left);
    }
}

fn debug_status(
    time: Res<Time>,
    mut timer: Local<f32>,
    player: Query<&Transform, With<Player>>,
    enemies: Query<&Enemy>,
    images: Res<Assets<Image>>,
    assets: Res<GameAssets>,
) {
    *timer += time.delta_secs();
    if *timer < 2.0 {
        return;
    }
    *timer = 0.0;

    let player_position = player
        .single()
        .map(|transform| transform.translation)
        .unwrap_or(Vec3::ZERO);
    info!(
        "player={:?} enemies={} sprites_ready={}",
        player_position,
        enemies.iter().count(),
        images.get(&assets.player_body_sheet).is_some()
    );
}

fn auto_start(
    mut flags: ResMut<DebugFlags>,
    time: Res<Time>,
    mut next_state: ResMut<NextState<GameState>>,
    mut timer: Local<f32>,
) {
    if !flags.auto_start {
        return;
    }
    *timer += time.delta_secs();
    if *timer >= 1.0 {
        *timer = 0.0;
        flags.auto_start = false;
        info!("auto_start: entering Playing");
        next_state.set(GameState::Playing);
    }
}

/// Drives `SHITSTORM_HOST` / `SHITSTORM_JOIN`: opens or joins the session from the
/// menu, and lets the host start the match once the guest has connected.
fn auto_session(
    flags: Res<DebugFlags>,
    state: Res<State<GameState>>,
    session: Res<SessionState>,
    time: Res<Time>,
    mut commands: MessageWriter<SessionCommand>,
    mut elapsed: Local<f32>,
    mut sent: Local<bool>,
    mut started: Local<bool>,
) {
    let Some(mode) = flags.auto_session else {
        return;
    };
    *elapsed += time.delta_secs();
    let invite_key = InviteKey(AUTO_SESSION_KEY.to_string());

    if !*sent && *state.get() == GameState::Menu && *elapsed > 1.0 {
        *sent = true;
        commands.write(match mode {
            AutoSession::Host(endpoint) => SessionCommand::Host {
                server_name: "DEBUG".to_string(),
                endpoint,
                invite_key,
            },
            AutoSession::Join(endpoint) => SessionCommand::Join {
                endpoint,
                invite_key,
            },
        });
    } else if matches!(mode, AutoSession::Host(_))
        && !*started
        && *state.get() == GameState::Lobby
        && session.can_start()
    {
        *started = true;
        commands.write(SessionCommand::StartMatch);
    }
}

fn auto_screenshot(
    time: Res<Time>,
    mut commands: Commands,
    mut flags: ResMut<DebugFlags>,
    mut timer: Local<f32>,
) {
    let Some((path, delay)) = flags.screenshot.clone() else {
        return;
    };
    *timer += time.delta_secs();
    if *timer < delay {
        return;
    }
    info!("auto_screenshot: saving {path}");
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
    flags.screenshot = None;
}

fn debug_draw(
    flags: Res<DebugFlags>,
    mut gizmos: Gizmos,
    player: Query<(&Transform, &Collider, &Hurtbox), With<Player>>,
    colliders: Query<(&Transform, &Collider), (Without<Player>, Without<StaticCollider>)>,
    statics: Query<(&Transform, &StaticCollider)>,
) {
    if !flags.show_colliders {
        return;
    }

    for (transform, body, hurtbox) in &player {
        let center = transform.translation.xy();
        draw_collider(
            &mut gizmos,
            center + crate::player::PLAYER_FOOT_OFFSET,
            *body,
            Color::srgb(0.2, 0.8, 1.0),
        );
        draw_collider(&mut gizmos, center, hurtbox.0, Color::srgb(1.0, 0.2, 0.7));
    }

    for (transform, collider) in &colliders {
        draw_collider(
            &mut gizmos,
            transform.translation.xy(),
            *collider,
            Color::srgb(0.2, 1.0, 0.3),
        );
    }

    for (transform, static_collider) in &statics {
        draw_collider(
            &mut gizmos,
            static_collider.center(transform.translation.xy()),
            static_collider.collider,
            Color::srgb(1.0, 0.65, 0.15),
        );
    }
}

fn draw_collider(gizmos: &mut Gizmos, center: Vec2, collider: Collider, color: Color) {
    match collider {
        Collider::Circle { radius } => {
            gizmos.circle_2d(Isometry2d::from_translation(center), radius, color);
        }
        Collider::Aabb { half } => {
            draw_aabb(gizmos, center, half, color);
        }
    }
}

fn draw_aabb(gizmos: &mut Gizmos, center: Vec2, half: Vec2, color: Color) {
    let bottom_left = center + Vec2::new(-half.x, -half.y);
    let bottom_right = center + Vec2::new(half.x, -half.y);
    let top_right = center + Vec2::new(half.x, half.y);
    let top_left = center + Vec2::new(-half.x, half.y);

    gizmos.line_2d(bottom_left, bottom_right, color);
    gizmos.line_2d(bottom_right, top_right, color);
    gizmos.line_2d(top_right, top_left, color);
    gizmos.line_2d(top_left, bottom_left, color);
}
