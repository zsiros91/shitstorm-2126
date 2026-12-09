//! Key prompt next to the focused target, listing only the actions that would help.

use bevy::prelude::*;

use super::InteractionFocus;
use crate::assets::GameAssets;
use crate::camera::OffscreenRenderCamera;
use crate::combat::{Dead, Health};
use crate::player::Player;
use crate::states::{GameSet, GameState};
use crate::turret::{Battery, TurretState};
use crate::ui_theme::ui_font;

const WIDTH: f32 = 320.0;
/// How far below the target's centre the prompt sits, in world units.
const OFFSET_BELOW: f32 = 30.0;

#[derive(Component)]
struct Prompt;

#[derive(Component)]
struct PromptText;

pub(super) struct PromptPlugin;

impl Plugin for PromptPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), spawn_prompt)
            .add_systems(
                Update,
                update_prompt
                    .in_set(GameSet::Ui)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn spawn_prompt(mut commands: Commands, assets: Res<GameAssets>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(WIDTH),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Visibility::Hidden,
            Prompt,
            DespawnOnExit(GameState::Playing),
        ))
        .with_child((
            Text::new(""),
            ui_font(&assets, 12.0, false),
            TextColor(Color::srgb(0.88, 0.88, 0.88)),
            TextShadow {
                offset: Vec2::new(1.0, 1.0),
                color: Color::srgba(0.0, 0.0, 0.0, 0.9),
            },
            TextLayout::justify(Justify::Center),
            PromptText,
        ));
}

/// Prompt for a turret, naming only the keys that currently have something to do.
pub(super) fn turret_prompt(health: &Health, battery: &Battery, state: &TurretState) -> String {
    let mut actions = Vec::new();
    if !health.is_full() {
        actions.push("[E] REPAIR");
    }
    if !battery.is_full() {
        actions.push("[B] BATTERY");
    }
    if state.ammo < state.max_ammo {
        actions.push("[C] AMMO");
    }
    if actions.is_empty() {
        return String::new();
    }
    format!("HOLD {}", actions.join("   "))
}

pub(super) fn partner_prompt(down: bool) -> String {
    if down {
        "HOLD [H] REVIVE"
    } else {
        "HOLD [H] HEAL"
    }
    .to_string()
}

#[allow(clippy::type_complexity)]
fn update_prompt(
    focus: Res<InteractionFocus>,
    camera: Single<(&Camera, &GlobalTransform), Without<OffscreenRenderCamera>>,
    positions: Query<&GlobalTransform>,
    turrets: Query<(&Health, &Battery, &TurretState)>,
    partners: Query<(&Health, Has<Dead>), With<Player>>,
    mut prompt: Single<(&mut Node, &mut Visibility), With<Prompt>>,
    mut text: Single<&mut Text, With<PromptText>>,
) {
    let (camera, camera_transform) = *camera;
    let target = focus.0.and_then(|entity| {
        let world = positions.get(entity).ok()?.translation();
        let label = if let Ok((health, battery, state)) = turrets.get(entity) {
            turret_prompt(health, battery, state)
        } else {
            let (_, down) = partners.get(entity).ok()?;
            partner_prompt(down)
        };
        let screen = camera
            .world_to_viewport(camera_transform, world - Vec3::Y * OFFSET_BELOW)
            .ok()?;
        (!label.is_empty()).then_some((screen, label))
    });

    let (node, visibility) = &mut *prompt;
    match target {
        Some((screen, label)) => {
            node.left = Val::Px(screen.x - WIDTH * 0.5);
            node.top = Val::Px(screen.y);
            if text.0 != label {
                text.0 = label;
            }
            visibility.set_if_neq(Visibility::Inherited);
        }
        None => {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}
