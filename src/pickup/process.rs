use bevy::prelude::*;
use bevy_replicon::prelude::ToClients;

use super::{PICKUP_RADIUS, nearest_within};
use crate::combat::Dead;
use crate::inventory::{Inventory, InventoryNotice, notify};
use crate::items::{GroundItem, GroundWeapon, ItemDefs, ItemStack, spawn_ground_weapon};
use crate::player::{Player, PlayerOwner};
use crate::rate_limit::ActionLimits;
use crate::session::{PlayerAction, SlotAction};
use crate::weapon::{Weapon, change_loadout};

/// Mi lett egy felvételi kérés eredménye.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// Minden elfért: a tárgy eltűnik.
    Taken,
    /// Részben fért el: a földön a maradék marad.
    Partial,
    /// Semmi nem fért el.
    Full,
}

pub(crate) fn process_pickups(
    mut commands: Commands,
    defs: Res<ItemDefs>,
    mut requests: MessageReader<SlotAction>,
    mut players: Query<
        (&Transform, &PlayerOwner, &mut Inventory, &mut Weapon),
        (With<Player>, Without<Dead>),
    >,
    mut items: Query<
        (
            Entity,
            &Transform,
            Option<&mut GroundItem>,
            Option<&GroundWeapon>,
        ),
        Or<(With<GroundItem>, With<GroundWeapon>)>,
    >,
    mut local_notice: MessageWriter<InventoryNotice>,
    mut guest_notice: MessageWriter<ToClients<InventoryNotice>>,
    mut limits: ResMut<ActionLimits>,
) {
    for request in requests.read() {
        if request.action != PlayerAction::Pickup {
            continue;
        }
        // A korlát felett érkező kérést eldobjuk (túl sokat küldő vendég ellen).
        if !limits.player(request.slot).pickups.try_take() {
            continue;
        }
        let Some((transform, _, mut inventory, mut weapon)) = players
            .iter_mut()
            .find(|(_, owner, _, _)| owner.0 == request.slot)
        else {
            continue;
        };

        // Ugyanaz a kereső, mint a prompté, de a kérő játékos pozíciójából.
        let Some(target) = nearest_within(
            transform.translation.xy(),
            PICKUP_RADIUS,
            items
                .iter()
                .map(|(entity, transform, _, _)| (entity, transform.translation.xy())),
        ) else {
            continue;
        };
        let Ok((_, at, item, ground_weapon)) = items.get_mut(target) else {
            continue;
        };

        if let Some(ground_weapon) = ground_weapon {
            let picked = ground_weapon.weapon;
            let position = at.translation.xy();
            let swapped = change_loadout(&mut inventory, &mut weapon, |inventory| {
                inventory.receive_weapon(picked)
            });
            info!("{:?} picked up {}", request.slot, picked.kind.name());
            // A cserélt fegyver a felvett helyére kerül; új entity, így a kiemelés is frissül.
            commands.entity(target).despawn();
            if let Some(old) = swapped {
                spawn_ground_weapon(&mut commands, old, position);
            }
            continue;
        }

        let Some(mut item) = item else {
            continue;
        };
        let stack = item.stack;
        let (outcome, remainder) = take_item(&mut inventory, stack, &defs);
        if outcome != Outcome::Full
            && let Some(def) = defs.get(stack.id)
        {
            let taken = stack.count - remainder.map_or(0, |rest| rest.count);
            info!("{:?} picked up {} x{}", request.slot, def.name, taken);
        }
        match outcome {
            Outcome::Taken => {
                commands.entity(target).despawn();
            }
            Outcome::Partial => {
                if let Some(rest) = remainder {
                    item.stack = rest;
                }
            }
            Outcome::Full => notify(
                request.slot,
                InventoryNotice::Full,
                &mut local_notice,
                &mut guest_notice,
            ),
        }
    }
}

/// A felvétel tiszta része: mit tegyünk a tárggyal és mi marad belőle.
pub(super) fn take_item(
    inventory: &mut Inventory,
    stack: ItemStack,
    defs: &ItemDefs,
) -> (Outcome, Option<ItemStack>) {
    match inventory.try_add(stack, defs) {
        None => (Outcome::Taken, None),
        Some(rest) if rest.count == stack.count => (Outcome::Full, Some(rest)),
        Some(rest) => (Outcome::Partial, Some(rest)),
    }
}
