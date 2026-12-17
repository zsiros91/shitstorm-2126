#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Bevy systems take their dependencies as parameters and queries, so long argument
// lists and nested query types are the norm, not a smell (same as Bevy's own templates).
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

mod arena;
mod assets;
mod blood;
mod camera;
mod client_view;
mod collision;
mod combat;
mod debug;
mod enemy;
mod fx;
mod gameplay;
mod healthbar;
mod interaction;
mod inventory;
mod items;
mod lobby;
mod logfile;
mod menu;
mod minimap;
mod modes;
mod net;
mod perf;
mod pickup;
mod player;
mod rate_limit;
mod session;
mod spatial;
mod states;
mod turret;
mod ui;
mod ui_theme;
mod weapon;

use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{Backends, WgpuSettings};
use bevy::window::{MonitorSelection, WindowMode, WindowResolution};
use vleue_navigator::VleueNavigatorPlugin;
use vleue_navigator::prelude::{NavmeshUpdaterPlugin, PrimitiveObstacle};

use crate::arena::NavigationObstacle;
use crate::states::{GameSet, GameState, Paused};

/// Resolve the asset directory. A plain `cargo run` puts the binary in `target/debug`,
/// which makes Bevy look for `target/debug/assets`. Prefer the project assets directory
/// that was baked in at compile time (development), then an `assets` folder next to the
/// executable (packaged builds, any platform), and finally a relative `assets` folder.
pub(crate) fn asset_path() -> String {
    if let Ok(root) = std::env::var("BEVY_ASSET_ROOT") {
        return format!("{root}/assets");
    }
    let manifest_assets = format!("{}/assets", env!("CARGO_MANIFEST_DIR"));
    if std::path::Path::new(&manifest_assets).is_dir() {
        return manifest_assets;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let beside_exe = dir.join("assets");
        if beside_exe.is_dir() {
            return beside_exe.to_string_lossy().into_owned();
        }
    }
    "assets".to_string()
}

fn main() {
    // Release builds on Windows have no console, so make sure diagnostics land
    // in a file. See `logfile::log_path` for the location.
    logfile::install_panic_hook();

    App::new()
        .insert_resource(ClearColor(Color::srgb(0.012, 0.02, 0.03)))
        .add_plugins(
            DefaultPlugins
                .set(ImagePlugin::default_nearest())
                .set(RenderPlugin {
                    render_creation: WgpuSettings {
                        backends: Some(Backends::DX12),
                        ..default()
                    }
                    .into(),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: asset_path(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "SHITSTORM 2126".into(),
                        resolution: WindowResolution::new(1280, 720),
                        mode: WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
                        ..default()
                    }),
                    ..default()
                })
                .set(LogPlugin {
                    custom_layer: logfile::file_layer,
                    ..default()
                }),
        )
        .init_state::<GameState>()
        .init_resource::<Paused>()
        .add_plugins((
            VleueNavigatorPlugin,
            NavmeshUpdaterPlugin::<PrimitiveObstacle, NavigationObstacle>::default(),
        ))
        .configure_sets(
            Update,
            (
                GameSet::Input,
                GameSet::Director,
                GameSet::Ai,
                GameSet::Movement,
                GameSet::Combat,
                GameSet::Effects,
                GameSet::Ui,
            )
                .chain(),
        )
        .add_plugins((
            gameplay::GameplayPlugin,
            collision::CollisionPlugin,
            session::SessionPlugin,
            assets::GameAssetsPlugin,
            fx::FxPlugin,
            camera::CameraPlugin,
            arena::ArenaPlugin,
            blood::BloodPlugin,
            healthbar::HealthBarPlugin,
            interaction::InteractionPlugin,
            items::ItemsPlugin,
            inventory::InventoryPlugin,
            pickup::PickupPlugin,
            rate_limit::RateLimitPlugin,
        ))
        .add_plugins((
            player::PlayerPlugin,
            weapon::WeaponPlugin,
            enemy::EnemyPlugin,
            modes::ModesPlugin,
            combat::CombatPlugin,
            turret::TurretPlugin,
            menu::MenuPlugin,
            lobby::LobbyPlugin,
            client_view::ClientViewPlugin,
            minimap::MinimapPlugin,
            ui::UiPlugin,
            debug::DebugPlugin,
            net::NetPlugin,
            perf::PerfPlugin,
        ))
        .run();
}
