use bevy::prelude::*;

use super::{
    AMMO_TARGET_BOXES, ROUNDS_PER_AMMO, TurretInventory, ammo_missing_fraction,
    battery_missing_fraction, move_item, spawn_loot, weapon_summary,
};
use crate::inventory::{
    Inventory, TURRET_GRID_SLOTS, TURRET_SLOT_BASE, TURRET_WEAPON_INDEX, WEAPON_SLOT_BASE,
};
use crate::items::{GroundItem, GroundWeapon, ItemDefs, ItemId, ItemStack};
use crate::turret::Battery;
use crate::weapon::{WeaponItem, WeaponKind};

fn stack(id: ItemId, count: u32) -> ItemStack {
    ItemStack::new(id, count)
}

fn empty_turret() -> TurretInventory {
    TurretInventory {
        slots: [None; TURRET_GRID_SLOTS],
        ..TurretInventory::starting()
    }
}

fn player_with(items: &[(usize, ItemStack)]) -> Inventory {
    let mut inventory = Inventory::with_weapons([
        Some(WeaponItem::full(WeaponKind::RifleAutoG36)),
        Some(WeaponItem::full(WeaponKind::SmgKrissVector)),
    ]);
    for &(index, stack) in items {
        inventory.slots[index] = Some(stack);
    }
    inventory
}

#[test]
fn a_new_turret_holds_a_g36_and_enough_ammo_for_the_old_magazine() {
    let turret = TurretInventory::starting();

    assert_eq!(turret.weapon, WeaponItem::full(WeaponKind::RifleAutoG36));
    assert_eq!(turret.ammo_boxes(), 8);
    assert_eq!(turret.ammo_boxes() * ROUNDS_PER_AMMO, 240);
}

#[test]
fn only_ammo_and_batteries_fit_into_the_turret_grid() {
    let defs = ItemDefs::default();
    let mut turret = empty_turret();

    assert_eq!(
        turret.try_add(stack(ItemId::MetalScrap, 3), &defs),
        Some(stack(ItemId::MetalScrap, 3)),
        "az el nem fogadott tárgy visszajön"
    );
    assert_eq!(turret.try_add(stack(ItemId::Ammo, 10), &defs), None);
    assert_eq!(turret.slots[0], Some(stack(ItemId::Ammo, 8)), "max stack 8");
    assert_eq!(turret.slots[1], Some(stack(ItemId::Ammo, 2)));
    assert!(turret.has_room_for(ItemId::Battery, &defs));
    assert!(!turret.has_room_for(ItemId::Medkit, &defs));
}

#[test]
fn a_full_grid_has_no_room_left() {
    let defs = ItemDefs::default();
    let mut turret = empty_turret();
    turret.slots = [Some(stack(ItemId::Ammo, 8)); TURRET_GRID_SLOTS];

    assert!(!turret.has_room_for(ItemId::Ammo, &defs));
    assert!(!turret.has_room_for(ItemId::Battery, &defs));
}

#[test]
fn taking_from_a_cell_leaves_the_rest() {
    let mut turret = empty_turret();
    turret.slots[3] = Some(stack(ItemId::Ammo, 5));

    assert_eq!(turret.take(3, 2), Some(stack(ItemId::Ammo, 2)));
    assert_eq!(turret.slots[3], Some(stack(ItemId::Ammo, 3)));
    assert_eq!(turret.take(3, 99), Some(stack(ItemId::Ammo, 3)));
    assert_eq!(turret.slots[3], None);
    assert_eq!(turret.take(3, 1), None);
}

#[test]
fn moving_between_the_players_grid_and_the_turret_grid() {
    let defs = ItemDefs::default();
    let mut player = player_with(&[(0, stack(ItemId::Ammo, 5))]);
    let mut turret = empty_turret();

    assert!(move_item(
        &mut player,
        &mut turret,
        0,
        TURRET_SLOT_BASE + 2,
        3,
        &defs
    ));
    assert_eq!(player.slots[0], Some(stack(ItemId::Ammo, 2)));
    assert_eq!(turret.slots[2], Some(stack(ItemId::Ammo, 3)));

    // Vissza a játékoshoz, másik slotba.
    assert!(move_item(
        &mut player,
        &mut turret,
        TURRET_SLOT_BASE + 2,
        7,
        3,
        &defs
    ));
    assert_eq!(player.slots[7], Some(stack(ItemId::Ammo, 3)));
    assert_eq!(turret.slots[2], None);

    // A turreten belül is mozog és összevon.
    turret.slots[0] = Some(stack(ItemId::Ammo, 4));
    turret.slots[1] = Some(stack(ItemId::Ammo, 3));
    assert!(move_item(
        &mut player,
        &mut turret,
        TURRET_SLOT_BASE,
        TURRET_SLOT_BASE + 1,
        4,
        &defs
    ));
    assert_eq!(turret.slots[1], Some(stack(ItemId::Ammo, 7)));
    assert_eq!(turret.slots[0], None);
}

#[test]
fn the_turret_grid_refuses_other_items_and_never_swaps_them_in() {
    let defs = ItemDefs::default();
    let mut player = player_with(&[
        (0, stack(ItemId::MetalScrap, 4)),
        (1, stack(ItemId::Medkit, 1)),
    ]);
    let mut turret = empty_turret();
    turret.slots[0] = Some(stack(ItemId::Battery, 2));

    // Hulladék nem mehet üres turret-slotba, és nem cserélhető be elem helyére sem.
    assert!(!move_item(
        &mut player,
        &mut turret,
        0,
        TURRET_SLOT_BASE + 5,
        4,
        &defs
    ));
    assert!(!move_item(
        &mut player,
        &mut turret,
        0,
        TURRET_SLOT_BASE,
        4,
        &defs
    ));
    // A turret elemét sem lehet hulladék helyére cserélni (a hulladék a turretbe kerülne).
    assert!(!move_item(
        &mut player,
        &mut turret,
        TURRET_SLOT_BASE,
        0,
        2,
        &defs
    ));
    assert_eq!(player.slots[0], Some(stack(ItemId::MetalScrap, 4)));
    assert_eq!(turret.slots[0], Some(stack(ItemId::Battery, 2)));

    // Két elfogadott tárgy viszont cserélhető.
    turret.slots[1] = Some(stack(ItemId::Ammo, 3));
    player.slots[2] = Some(stack(ItemId::Battery, 1));
    assert!(move_item(
        &mut player,
        &mut turret,
        2,
        TURRET_SLOT_BASE + 1,
        1,
        &defs
    ));
    assert_eq!(player.slots[2], Some(stack(ItemId::Ammo, 3)));
    assert_eq!(turret.slots[1], Some(stack(ItemId::Battery, 1)));
}

#[test]
fn weapons_swap_between_the_player_and_the_turret_keeping_their_magazines() {
    let defs = ItemDefs::default();
    let mut player = player_with(&[]);
    player.weapons[1] = Some(WeaponItem {
        kind: WeaponKind::RifleAutoAa12,
        mag: 6,
    });
    let mut turret = empty_turret();

    assert!(move_item(
        &mut player,
        &mut turret,
        WEAPON_SLOT_BASE + 1,
        TURRET_WEAPON_INDEX,
        1,
        &defs
    ));
    assert_eq!(turret.weapon.kind, WeaponKind::RifleAutoAa12);
    assert_eq!(turret.weapon.mag, 6);
    assert_eq!(
        player.weapons[1],
        Some(WeaponItem::full(WeaponKind::RifleAutoG36)),
        "a turret G36-ja a játékosnál köt ki"
    );

    // Visszafelé is megy, és a játékosnak továbbra is két fegyvere van.
    assert!(move_item(
        &mut player,
        &mut turret,
        TURRET_WEAPON_INDEX,
        WEAPON_SLOT_BASE,
        1,
        &defs
    ));
    assert_eq!(player.weapon_count(), 2);
}

#[test]
fn weapons_and_items_cannot_cross_between_weapon_slots_and_grids() {
    let defs = ItemDefs::default();
    let mut player = player_with(&[(0, stack(ItemId::Ammo, 2))]);
    let mut turret = empty_turret();
    turret.slots[0] = Some(stack(ItemId::Ammo, 2));
    let before = (player.clone(), turret.clone());

    for (from, to) in [
        (WEAPON_SLOT_BASE, TURRET_SLOT_BASE),
        (TURRET_WEAPON_INDEX, 3),
        (0, TURRET_WEAPON_INDEX),
        (TURRET_SLOT_BASE, TURRET_WEAPON_INDEX),
        (0, 99),
    ] {
        assert!(
            !move_item(&mut player, &mut turret, from, to, 1, &defs),
            "{from} -> {to}"
        );
    }
    assert_eq!((player, turret), before);
}

#[test]
fn missing_battery_charge_counts_the_stored_batteries() {
    let mut turret = empty_turret();
    let battery = Battery {
        charge: 10.0,
        max: 100.0,
    };

    assert!((battery_missing_fraction(&battery, &turret) - 0.9).abs() < 1e-6);
    turret.slots[0] = Some(stack(ItemId::Battery, 2));
    assert!((battery_missing_fraction(&battery, &turret) - 0.4).abs() < 1e-6);
    turret.slots[0] = Some(stack(ItemId::Battery, 5));
    assert_eq!(battery_missing_fraction(&battery, &turret), 0.0);
}

#[test]
fn the_ammo_target_is_a_fixed_number_of_boxes() {
    let mut turret = empty_turret();
    assert_eq!(ammo_missing_fraction(&turret), 1.0);

    turret.slots[0] = Some(stack(ItemId::Ammo, AMMO_TARGET_BOXES / 2));
    assert!((ammo_missing_fraction(&turret) - 0.5).abs() < 1e-6);

    turret.slots[1] = Some(stack(ItemId::Ammo, 8));
    assert_eq!(
        ammo_missing_fraction(&turret),
        0.0,
        "több is lehet a rácsban"
    );
}

#[test]
fn the_weapon_summary_shows_damage_pellets_rate_and_the_turret_range() {
    assert_eq!(
        weapon_summary(WeaponItem::full(WeaponKind::RifleAutoG36)),
        "DMG 22  RATE 9.1/S  RANGE 420"
    );
    assert_eq!(
        weapon_summary(WeaponItem::full(WeaponKind::RifleAutoAa12)),
        "DMG 4.5 x10  RATE 3.3/S  RANGE 360"
    );
}

#[test]
fn a_destroyed_turret_drops_its_gun_its_items_and_some_scrap() {
    let mut turret = empty_turret();
    turret.slots[0] = Some(stack(ItemId::Ammo, 8));
    turret.slots[5] = Some(stack(ItemId::Battery, 2));
    turret.weapon = WeaponItem {
        kind: WeaponKind::SmgKrissVector,
        mag: 4,
    };
    let mut world = World::new();

    spawn_loot(&mut world.commands(), Vec2::new(100.0, 50.0), &turret);
    world.flush();

    let weapons: Vec<_> = world
        .query::<&GroundWeapon>()
        .iter(&world)
        .map(|ground| ground.weapon)
        .collect();
    assert_eq!(weapons, [turret.weapon]);

    let mut items: Vec<_> = world
        .query::<(&GroundItem, &Transform)>()
        .iter(&world)
        .map(|(item, transform)| (item.stack, transform.translation.xy()))
        .collect();
    assert_eq!(items.len(), 2 + 3, "két stack és három hulladék");
    assert_eq!(
        items
            .iter()
            .filter(|(stack, _)| stack.id == ItemId::MetalScrap)
            .count(),
        3
    );
    items.sort_by(|left, right| left.1.x.total_cmp(&right.1.x));
    assert!(
        items
            .iter()
            .all(|(_, at)| at.distance(Vec2::new(100.0, 50.0)) < 60.0),
        "a turret körül szóródnak szét"
    );
}
