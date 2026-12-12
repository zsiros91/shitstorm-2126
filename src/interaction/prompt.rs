//! Key prompt next to the focused target, listing only the actions that would help.

use bevy::prelude::*;

use super::InteractionFocus;
use crate::assets::GameAssets;
use crate::camera::OffscreenRenderCamera;
use crate::combat::{Dead, Health};
use crate::inventory::Inventory;
use crate::items::ItemId;
use crate::player::{Player, PlayerOwner};
use crate::session::SessionState;
use crate::states::{GameSet, GameState};
use crate::turret::{Battery, TURRET_AMMO_CALIBER, TURRET_AMMO_MAX, TurretState};
use crate::ui_theme::{place_world_prompt, world_prompt_root, world_prompt_text};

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
        .spawn((world_prompt_root(), Prompt))
        .with_child((world_prompt_text(&assets), PromptText));
}

/// Prompt for a turret: the keys that would do something now and what is missing from
/// the player's inventory for the others.
pub(super) fn turret_prompt(
    health: &Health,
    battery: &Battery,
    state: &TurretState,
    carried: &Inventory,
) -> String {
    let mut available = Vec::new();
    let mut lacking = Vec::new();
    let mut check = |needed: bool, item: ItemId, key: &'static str, name: &'static str| {
        if !needed {
            return;
        }
        if carried.count(item) > 0 {
            available.push(key);
        } else {
            lacking.push(name);
        }
    };
    check(!health.is_full(), ItemId::MetalScrap, "[E] REPAIR", "SCRAP");
    check(
        battery.charge < battery.max,
        ItemId::Battery,
        "[B] BATTERY",
        "BATTERY",
    );
    check(
        state.ammo < TURRET_AMMO_MAX,
        TURRET_AMMO_CALIBER.item_id(),
        "[C] 5.56",
        "5.56 AMMO",
    );

    let mut lines = Vec::new();
    if !available.is_empty() {
        lines.push(format!("HOLD {}", available.join("   ")));
    }
    if !lacking.is_empty() {
        lines.push(format!("NEED {}", lacking.join(" / ")));
    }
    lines.join("\n")
}

pub(super) fn partner_prompt(down: bool, has_medkit: bool) -> String {
    if !has_medkit {
        return "NEED MEDKIT".to_string();
    }
    if down {
        "HOLD [H] REVIVE"
    } else {
        "HOLD [H] HEAL"
    }
    .to_string()
}

fn update_prompt(
    focus: Res<InteractionFocus>,
    session: Res<SessionState>,
    camera: Single<(&Camera, &GlobalTransform), Without<OffscreenRenderCamera>>,
    positions: Query<&GlobalTransform>,
    turrets: Query<(&Health, &Battery, &TurretState)>,
    partners: Query<(&Health, Has<Dead>), With<Player>>,
    carriers: Query<(&PlayerOwner, &Inventory), With<Player>>,
    mut prompt: Single<(&mut Node, &mut Visibility), With<Prompt>>,
    mut text: Single<&mut Text, With<PromptText>>,
) {
    let (camera, camera_transform) = *camera;
    let carried = carriers
        .iter()
        .find(|(owner, _)| owner.0 == session.local_slot)
        .map(|(_, inventory)| inventory);
    let target = focus.0.and_then(|entity| {
        let world = positions.get(entity).ok()?.translation();
        let label = if let Ok((health, battery, state)) = turrets.get(entity) {
            turret_prompt(health, battery, state, carried?)
        } else {
            let (_, down) = partners.get(entity).ok()?;
            let has_medkit = carried.is_some_and(|inventory| inventory.count(ItemId::Medkit) > 0);
            partner_prompt(down, has_medkit)
        };
        let screen = camera
            .world_to_viewport(camera_transform, world - Vec3::Y * OFFSET_BELOW)
            .ok()?;
        (!label.is_empty()).then_some((screen, label))
    });

    let (node, visibility) = &mut *prompt;
    place_world_prompt(node, visibility, &mut text, target);
}
