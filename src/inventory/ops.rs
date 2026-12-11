//! Host-oldali inventory műveletek: a UI (és a vendég) `SlotAction`-ben kéri őket,
//! a host érvényesíti és végrehajtja, az eredmény replikációval jut vissza.
//!
//! Védelem a túl sok kérés ellen: sebességkorlát (`ActionLimits`), az eldobott tárgyak
//! összevonása a közeli azonos típusúval, és darabszám-korlát (a legrégebbi törlődik).

use bevy::prelude::*;
use bevy_replicon::prelude::ToClients;

use super::{Inventory, InventoryNotice, Slot, notify, slot_of, weapon_slot};
use crate::arena::Arena;
use crate::collision::{Collider, StaticColliders};
use crate::combat::Dead;
use crate::interaction::{INTERACT_RADIUS, nearest_within};
use crate::items::{
    Dropped, GroundItem, ItemDefs, ItemStack, MAX_DROPPED_ITEMS, blocked_by_statics, drop_position,
    merge_target, oldest_dropped_to_evict, spawn_dropped_item, spawn_ground_weapon,
};
use crate::player::{Aim, Player, PlayerOwner};
use crate::rate_limit::ActionLimits;
use crate::session::{PlayerAction, SlotAction};
use crate::turret::Turret;
use crate::turret_inventory::{TurretInventory, move_item};
use crate::weapon::{Weapon, change_loadout};

type TurretQuery<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static Transform, &'static mut TurretInventory),
    (With<Turret>, Without<Player>),
>;

/// A játékoshoz legközelebbi turret inventoryja, a szokásos elérésen belül. A kliens
/// panelje ugyanezt a turretet nyitja meg, így a host és a vendég mindig ugyanarról beszél.
fn nearest_turret<'a>(
    origin: Vec2,
    turrets: &'a mut TurretQuery,
) -> Option<Mut<'a, TurretInventory>> {
    let entity = nearest_within(
        origin,
        INTERACT_RADIUS,
        turrets
            .iter()
            .map(|(entity, transform, _)| (entity, transform.translation.xy())),
    )?;
    turrets
        .get_mut(entity)
        .ok()
        .map(|(_, _, inventory)| inventory)
}

/// Mennyi fér még a földi stackbe, és mennyi marad az eldobott darabokból.
fn merge_into(ground: &mut GroundItem, dropped: ItemStack, max_stack: u32) -> Option<ItemStack> {
    let moved = dropped
        .count
        .min(max_stack.saturating_sub(ground.stack.count));
    ground.stack.count += moved;
    (dropped.count > moved).then(|| ItemStack::new(dropped.id, dropped.count - moved))
}

pub(crate) fn process_inventory_ops(
    mut commands: Commands,
    time: Res<Time>,
    defs: Res<ItemDefs>,
    arena: Res<Arena>,
    colliders: Res<StaticColliders>,
    mut limits: ResMut<ActionLimits>,
    mut requests: MessageReader<SlotAction>,
    mut players: Query<
        (&Transform, &PlayerOwner, &Aim, &mut Inventory, &mut Weapon),
        (With<Player>, Without<Dead>),
    >,
    mut turrets: TurretQuery,
    mut ground: Query<(Entity, &Transform, &mut GroundItem, Option<&Dropped>), Without<Player>>,
    mut local_notice: MessageWriter<InventoryNotice>,
    mut guest_notice: MessageWriter<ToClients<InventoryNotice>>,
    mut nearby: Local<Vec<(Vec2, Collider)>>,
) {
    for request in requests.read() {
        let is_inventory_action = matches!(
            request.action,
            PlayerAction::MoveItem { .. } | PlayerAction::DropItem { .. }
        );
        if !is_inventory_action || !limits.player(request.slot).inventory.try_take() {
            continue;
        }
        let Some((transform, _, aim, mut inventory, mut weapon)) = players
            .iter_mut()
            .find(|(_, owner, _, _, _)| owner.0 == request.slot)
        else {
            continue;
        };
        let origin = transform.translation.xy();
        match request.action {
            PlayerAction::MoveItem { from, to, amount } => {
                let (from, to, amount) = (usize::from(from), usize::from(to), u32::from(amount));
                let touches_turret = [from, to]
                    .into_iter()
                    .any(|index| slot_of(index).is_some_and(Slot::is_turret));
                // Ha nem változik semmi, ne jelöljük módosítottnak (felesleges replikáció).
                let mut next = inventory.clone();
                if !touches_turret {
                    if next.move_stack(from, to, amount, &defs) {
                        *inventory = next;
                    }
                    continue;
                }

                let Some(mut turret) = nearest_turret(origin, &mut turrets) else {
                    continue;
                };
                let mut next_turret = turret.clone();
                // A fegyvercsere a kézben lévő fegyvert is érintheti.
                let moved = change_loadout(&mut next, &mut weapon, |inventory| {
                    move_item(inventory, &mut next_turret, from, to, amount, &defs)
                });
                if moved {
                    *inventory = next;
                    *turret = next_turret;
                }
            }
            PlayerAction::DropItem { slot, .. } if weapon_slot(slot.into()).is_some() => {
                let Some(weapon_index) = weapon_slot(slot.into()) else {
                    continue;
                };
                if inventory.weapons[weapon_index].is_none() {
                    continue;
                }
                if !inventory.can_drop_weapon(weapon_index) {
                    notify(
                        request.slot,
                        InventoryNotice::LastWeapon,
                        &mut local_notice,
                        &mut guest_notice,
                    );
                    continue;
                }
                if !limits.player(request.slot).drops.try_take() {
                    continue;
                }
                let Some(dropped) = change_loadout(&mut inventory, &mut weapon, |inventory| {
                    inventory.take_weapon(weapon_index)
                }) else {
                    continue;
                };
                let position = drop_position(origin, aim.angle, arena.half, |point| {
                    blocked_by_statics(&colliders, &mut nearby, point)
                });
                spawn_ground_weapon(&mut commands, dropped, position);
            }
            PlayerAction::DropItem { slot, amount } => {
                // A turret fegyvere zárolt: csak cserélhető, a földre nem dobható.
                let stack = match slot_of(slot.into()) {
                    Some(Slot::Cell(cell)) => {
                        if inventory.slots[cell].is_none()
                            || !limits.player(request.slot).drops.try_take()
                        {
                            continue;
                        }
                        inventory.take(cell, amount.into())
                    }
                    Some(Slot::TurretCell(cell)) => {
                        let Some(mut turret) = nearest_turret(origin, &mut turrets) else {
                            continue;
                        };
                        if turret.slots[cell].is_none()
                            || !limits.player(request.slot).drops.try_take()
                        {
                            continue;
                        }
                        turret.take(cell, amount.into())
                    }
                    _ => None,
                };
                let Some(stack) = stack else {
                    continue;
                };
                let position = drop_position(origin, aim.angle, arena.half, |point| {
                    blocked_by_statics(&colliders, &mut nearby, point)
                });
                let max_stack = defs.get(stack.id).map_or(1, |def| def.max_stack.max(1));

                // Előbb a közeli azonos típusú földi stackbe olvasztjuk.
                let target = merge_target(
                    ground
                        .iter()
                        .map(|(entity, at, item, _)| (entity, at.translation.xy(), item.stack)),
                    position,
                    stack.id,
                    max_stack,
                );
                let rest = match target.and_then(|entity| ground.get_mut(entity).ok()) {
                    Some((_, _, mut item, _)) => merge_into(&mut item, stack, max_stack),
                    None => Some(stack),
                };

                if let Some(rest) = rest {
                    let oldest = oldest_dropped_to_evict(
                        ground
                            .iter()
                            .filter_map(|(entity, _, _, dropped)| Some((entity, dropped?.at))),
                        MAX_DROPPED_ITEMS,
                    );
                    if let Some(oldest) = oldest {
                        commands.entity(oldest).try_despawn();
                    }
                    spawn_dropped_item(&mut commands, rest, position, time.elapsed_secs());
                }
            }
            _ => {}
        }
    }
}
