//! A turret saját inventoryja: 4x3-as rács lőszernek és elemnek, plusz a fegyver, amelyet
//! a turret használ. A fegyver tulajdonságait a turret örökli (`turret::Turret`).
//!
//! A lőszerkészlet nem külön szám: annyi, amennyi a rácsban van. A turret a rácsból tölt
//! (lásd `turret::update_turrets`), a játékos pedig vagy húzással, vagy az E / B / C
//! gombbal (`interaction::apply`) tesz bele tárgyat.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::inventory::{Inventory, Slot, TURRET_GRID_SLOTS, slot_of};
use crate::items::{
    ItemDefs, ItemId, ItemStack, add_to_slots, count_in, has_room_for, remove_one,
    spawn_ground_item, spawn_ground_weapon, transfer,
};
use crate::turret::{Battery, Turret};
use crate::weapon::{Weapon, WeaponItem, WeaponKind};

/// Egy lőszerdoboz ennyi lövést ad.
pub(crate) const ROUNDS_PER_AMMO: u32 = 30;
/// Egy elem ennyit tölt a turret akkumulátorán (a max. töltés 100).
pub(crate) const BATTERY_ITEM_CHARGE: f32 = 25.0;
/// Az E / B / C gomb eddig tölti fel a turretet: ennyi lőszerdobozig (a húzással ennél
/// több is betehető, a rács mérete a határ).
pub(crate) const AMMO_TARGET_BOXES: u32 = 8;

const STARTING_AMMO_BOXES: u32 = 8;
const STARTING_WEAPON: WeaponKind = WeaponKind::RifleAutoG36;
/// Megsemmisüléskor a tartalom mellé ennyi hulladék is a földre kerül (db / tárgy).
const LOOT_SCRAP: [u32; 3] = [2, 2, 2];
const LOOT_RING_RADIUS: f32 = 20.0;

/// A turret rácsa és fegyvere. Replikált, hogy a vendég is lássa.
#[derive(Component, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TurretInventory {
    pub slots: [Option<ItemStack>; TURRET_GRID_SLOTS],
    pub weapon: WeaponItem,
}

impl TurretInventory {
    /// Új turret: G36 és egy rakás lőszer.
    pub(crate) fn starting() -> Self {
        let mut slots = [None; TURRET_GRID_SLOTS];
        slots[0] = Some(ItemStack::new(ItemId::Ammo, STARTING_AMMO_BOXES));
        Self {
            slots,
            weapon: WeaponItem::full(STARTING_WEAPON),
        }
    }

    /// A turret csak lőszert és elemet fogad el.
    pub(crate) fn accepts(id: ItemId) -> bool {
        matches!(id, ItemId::Ammo | ItemId::Battery)
    }

    pub(crate) fn ammo_boxes(&self) -> u32 {
        count_in(&self.slots, ItemId::Ammo)
    }

    pub(crate) fn batteries(&self) -> u32 {
        count_in(&self.slots, ItemId::Battery)
    }

    /// Betesz egy stacket; a maradékot adja vissza (`None`: minden elfért). Az el nem
    /// fogadott tárgy teljes egészében visszajön.
    pub(crate) fn try_add(&mut self, stack: ItemStack, defs: &ItemDefs) -> Option<ItemStack> {
        if !Self::accepts(stack.id) {
            return Some(stack);
        }
        add_to_slots(&mut self.slots, stack, defs)
    }

    pub(crate) fn has_room_for(&self, id: ItemId, defs: &ItemDefs) -> bool {
        Self::accepts(id) && has_room_for(&self.slots, id, defs)
    }

    /// Felhasznál egyet az adott tárgyból. `false`, ha nincs belőle.
    pub(crate) fn take_one(&mut self, id: ItemId) -> bool {
        remove_one(&mut self.slots, id)
    }

    /// Kivesz legfeljebb `amount` darabot egy rácsmezőből (pl. eldobáshoz).
    pub(crate) fn take(&mut self, cell: usize, amount: u32) -> Option<ItemStack> {
        let stack = (*self.slots.get(cell)?)?;
        let taken = amount.min(stack.count);
        if taken == 0 {
            return None;
        }
        let left = stack.count - taken;
        self.slots[cell] = (left > 0).then_some(ItemStack::new(stack.id, left));
        Some(ItemStack::new(stack.id, taken))
    }
}

/// Mekkora része hiányzik az akkumulátornak, a rácsban tárolt elemeket is beleszámítva
/// (0 és 1 között). A turret a tárolt elemeket automatikusan felhasználja.
pub(crate) fn battery_missing_fraction(battery: &Battery, inventory: &TurretInventory) -> f32 {
    if battery.max <= 0.0 {
        return 0.0;
    }
    let stored = inventory.batteries() as f32 * BATTERY_ITEM_CHARGE;
    (1.0 - (battery.charge + stored) / battery.max).clamp(0.0, 1.0)
}

/// Mekkora része hiányzik a célnak megfelelő lőszerkészletnek (0 és 1 között).
pub(crate) fn ammo_missing_fraction(inventory: &TurretInventory) -> f32 {
    let boxes = inventory.ammo_boxes().min(AMMO_TARGET_BOXES);
    1.0 - boxes as f32 / AMMO_TARGET_BOXES as f32
}

/// Áthelyezés két slot között, a játékos és a turret inventoryja között is. A turret
/// rácsába csak lőszer és elem kerülhet, fegyver csak fegyverslotba; a két fegyverslot
/// (a játékosé és a turreté) egymással cserélhető. `false`, ha nem történt változás.
pub(crate) fn move_item(
    player: &mut Inventory,
    turret: &mut TurretInventory,
    from: usize,
    to: usize,
    amount: u32,
    defs: &ItemDefs,
) -> bool {
    let (Some(source), Some(target)) = (slot_of(from), slot_of(to)) else {
        return false;
    };
    match (source, target) {
        (Slot::Cell(_) | Slot::Weapon(_), Slot::Cell(_) | Slot::Weapon(_)) => {
            player.move_stack(from, to, amount, defs)
        }
        (Slot::TurretCell(from), Slot::TurretCell(to)) => {
            if from == to {
                return false;
            }
            let (mut a, mut b) = (turret.slots[from], turret.slots[to]);
            let moved = transfer(&mut a, &mut b, amount, defs, |_| true, |_| true);
            if moved {
                (turret.slots[from], turret.slots[to]) = (a, b);
            }
            moved
        }
        (Slot::Cell(from), Slot::TurretCell(to)) => {
            let (mut a, mut b) = (player.slots[from], turret.slots[to]);
            let moved = transfer(
                &mut a,
                &mut b,
                amount,
                defs,
                TurretInventory::accepts,
                |_| true,
            );
            if moved {
                (player.slots[from], turret.slots[to]) = (a, b);
            }
            moved
        }
        (Slot::TurretCell(from), Slot::Cell(to)) => {
            let (mut a, mut b) = (turret.slots[from], player.slots[to]);
            let moved = transfer(
                &mut a,
                &mut b,
                amount,
                defs,
                |_| true,
                TurretInventory::accepts,
            );
            if moved {
                (turret.slots[from], player.slots[to]) = (a, b);
            }
            moved
        }
        (Slot::Weapon(slot), Slot::TurretWeapon) | (Slot::TurretWeapon, Slot::Weapon(slot)) => {
            let Some(carried) = player.weapons[slot] else {
                return false;
            };
            player.weapons[slot] = Some(turret.weapon);
            turret.weapon = carried;
            true
        }
        _ => false,
    }
}

/// A fegyver turretben érvényes tulajdonságai külön sorokban (a turret panelhez).
pub(crate) fn weapon_facts(item: WeaponItem) -> [String; 3] {
    let weapon = Weapon::equipped(item);
    let pellets = if weapon.pellet_count > 1 {
        format!(" x{}", weapon.pellet_count)
    } else {
        String::new()
    };
    [
        format!("DMG {}{pellets}", weapon.damage),
        format!("RATE {:.1}/S", 1.0 / weapon.fire_interval),
        format!("RANGE {:.0}", Turret::range_with(&weapon)),
    ]
}

/// Ugyanez egy sorban (a részletekhez).
pub(crate) fn weapon_summary(item: WeaponItem) -> String {
    weapon_facts(item).join("  ")
}

/// Megsemmisült turret zsákmánya: a fegyver, a rács tartalma és némi hulladék, szétszórva
/// a turret helye körül. Mind földi tárgy / fegyver, amit fel lehet venni.
pub(crate) fn spawn_loot(commands: &mut Commands, at: Vec2, turret: &TurretInventory) {
    let scrap = LOOT_SCRAP
        .iter()
        .map(|count| ItemStack::new(ItemId::MetalScrap, *count));
    let stacks = turret.slots.iter().flatten().copied().chain(scrap);

    spawn_ground_weapon(commands, turret.weapon, loot_position(at, 0));
    for (index, stack) in stacks.enumerate() {
        spawn_ground_item(commands, stack, loot_position(at, index + 1));
    }
}

/// A `at` körüli gyűrűkön, az aranymetszés szögével szétosztott pontok.
fn loot_position(at: Vec2, index: usize) -> Vec2 {
    let golden_angle = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    let ring = (index / 8) as f32;
    let radius = LOOT_RING_RADIUS + ring * 10.0;
    at + Vec2::from_angle(index as f32 * golden_angle) * radius
}

#[cfg(test)]
#[path = "../tests/unit/turret_inventory.rs"]
mod tests;
