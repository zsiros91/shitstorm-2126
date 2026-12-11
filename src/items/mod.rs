//! Tárgyak: definíciók, a földön heverő tárgyak és a pályára szórásuk.

mod defs;
mod drop;
mod icons;
mod scatter;
mod stacks;
mod view;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::collision::rebuild_static_colliders;
use crate::session::authority_active;
use crate::states::GameState;
use crate::weapon::WeaponItem;

pub(crate) use defs::{ItemDefs, ItemId, ItemStack};
pub(crate) use drop::{MAX_DROPPED_ITEMS, drop_position, merge_target, oldest_dropped_to_evict};
pub(crate) use icons::ItemIcons;
pub(crate) use scatter::{ItemSeed, blocked_by_statics};
pub(crate) use stacks::{add_to_slots, count_in, has_room_for, remove_one, transfer};
pub(crate) use view::{ITEM_SIZE, ITEM_Z, ItemViewRef};

/// A földön heverő tárgy. Replikált, a felvétel módosítja vagy despawnolja.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GroundItem {
    pub stack: ItemStack,
}

/// Egy tárgy a világban. Szóráskor és eldobáskor is ez hozza létre; a host replikálja.
pub(crate) fn spawn_ground_item(
    commands: &mut Commands,
    stack: ItemStack,
    position: Vec2,
) -> Entity {
    commands
        .spawn((
            GroundItem { stack },
            Transform::from_xyz(position.x, position.y, ITEM_Z),
            DespawnOnExit(GameState::Playing),
        ))
        .id()
}

/// Játékos által eldobott tárgy (csak a hoston él, nem replikált). A host a
/// legrégebbit törli, ha túl sok gyűlne össze.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Dropped {
    /// Az eldobás ideje (játékidő, másodperc).
    pub at: f32,
}

pub(crate) fn spawn_dropped_item(
    commands: &mut Commands,
    stack: ItemStack,
    position: Vec2,
    now: f32,
) {
    let entity = spawn_ground_item(commands, stack, position);
    commands.entity(entity).insert(Dropped { at: now });
}

/// A földön heverő fegyver, a tárában maradt lőszerrel. Replikált; Q-val felvehető.
/// Nem vonódik össze és nem törlődik: a pályán lévő fegyverek száma eleve korlátos.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GroundWeapon {
    pub weapon: WeaponItem,
}

pub(crate) fn spawn_ground_weapon(
    commands: &mut Commands,
    weapon: WeaponItem,
    position: Vec2,
) -> Entity {
    commands
        .spawn((
            GroundWeapon { weapon },
            Transform::from_xyz(position.x, position.y, ITEM_Z),
            DespawnOnExit(GameState::Playing),
        ))
        .id()
}

pub struct ItemsPlugin;

impl Plugin for ItemsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ItemDefs>()
            .insert_resource(ItemSeed::from_env())
            .init_resource::<scatter::ScatterState>()
            .add_systems(Startup, icons::load_item_icons)
            .add_systems(OnEnter(GameState::Playing), scatter::reset_scatter)
            .add_systems(
                Update,
                (
                    // A fal-rács ugyanebben a frame-ben épül újra, azt kell megvárni.
                    scatter::scatter_items
                        .after(rebuild_static_colliders)
                        .run_if(scatter::scatter_due),
                    view::attach_item_views,
                    view::attach_weapon_views,
                    view::bob_items,
                )
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                scatter::resupply_items
                    .run_if(authority_active)
                    .run_if(not(scatter::scatter_due)),
            );
    }
}

#[cfg(test)]
#[path = "../../tests/unit/items.rs"]
mod tests;
