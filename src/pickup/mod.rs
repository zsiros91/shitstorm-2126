//! Gombnyomásos tárgyfelvétel.
//!
//! Folyamat:
//! 1. `update_nearest_pickup` kiszámolja a helyi játékoshoz legközelebbi tárgyat
//!    (`NearestPickup`); az outline és a prompt is ebből dolgozik.
//! 2. `input` a Q lenyomásakor kérést küld (`SlotAction` + `PlayerAction::Pickup`;
//!    a vendég kérése a meglévő hálózati úton a hosthoz kerül).
//! 3. `process` (host / offline) a kérő játékos pozíciójából ugyanazzal a keresővel
//!    választ tárgyat, és `try_add`-dal felveszi. Ha nem fér el, értesítést küld.
//!    Fegyvert az üres fegyverslotba vesz fel, ha nincs ilyen, a kézben lévőre cseréli.

mod highlight;
mod input;
mod notice;
mod process;

use bevy::prelude::*;

use crate::combat::Dead;
use crate::interaction::{PICKUP_RADIUS, nearest_within};
use crate::items::{GroundItem, GroundWeapon};
use crate::player::{Player, PlayerOwner};
use crate::session::{SessionState, authority_active};
use crate::states::{GameSet, GameState, gameplay_active};

// Az integrációs tesztek (net) a host-oldali rendszert közvetlenül futtatják.
#[cfg(test)]
pub(crate) use process::process_pickups;

/// A helyi játékoshoz legközelebbi felvehető tárgy.
#[derive(Resource, Default, PartialEq, Eq)]
pub(crate) struct NearestPickup(pub Option<Entity>);

fn update_nearest_pickup(
    session: Res<SessionState>,
    players: Query<(&Transform, &PlayerOwner), (With<Player>, Without<Dead>)>,
    items: Query<(Entity, &Transform), Or<(With<GroundItem>, With<GroundWeapon>)>>,
    mut nearest: ResMut<NearestPickup>,
) {
    let next = players
        .iter()
        .find(|(_, owner)| owner.0 == session.local_slot)
        .and_then(|(transform, _)| {
            nearest_within(
                transform.translation.xy(),
                PICKUP_RADIUS,
                items
                    .iter()
                    .map(|(entity, transform)| (entity, transform.translation.xy())),
            )
        });
    nearest.set_if_neq(NearestPickup(next));
}

fn clear_nearest(mut nearest: ResMut<NearestPickup>) {
    nearest.set_if_neq(NearestPickup(None));
}

pub struct PickupPlugin;

impl Plugin for PickupPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NearestPickup>()
            .add_plugins((highlight::HighlightPlugin, notice::NoticePlugin))
            .add_systems(
                Update,
                update_nearest_pickup
                    .in_set(GameSet::Effects)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                input::read_pickup_key
                    .after(crate::player::capture_player_input)
                    .in_set(GameSet::Input)
                    .run_if(gameplay_active),
            )
            .add_systems(
                Update,
                process::process_pickups
                    .after(input::read_pickup_key)
                    .in_set(GameSet::Input)
                    .run_if(authority_active),
            )
            .add_systems(OnExit(GameState::Playing), clear_nearest);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/pickup.rs"]
mod tests;
