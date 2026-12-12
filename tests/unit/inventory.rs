use super::{Inventory, SLOT_COUNT, WEAPON_SLOT_BASE};
use crate::items::{AmmoCaliber, ItemDefs, ItemId, ItemStack};
use crate::weapon::{Weapon, WeaponItem, WeaponKind, change_loadout};

fn stack(id: ItemId, count: u32) -> ItemStack {
    ItemStack::new(id, count)
}

#[test]
fn adding_fills_existing_stacks_before_using_empty_slots() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    inventory.slots[3] = Some(stack(ItemId::Battery, 2));

    assert_eq!(inventory.try_add(stack(ItemId::Battery, 2), &defs), None);

    assert_eq!(inventory.slots[3], Some(stack(ItemId::Battery, 4)));
    assert!(
        inventory.slots[0].is_none(),
        "nem nyithat új stacket, amíg van hely"
    );
}

#[test]
fn overflow_continues_into_the_next_empty_slot() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    inventory.slots[0] = Some(stack(ItemId::Medkit, 2));

    // Medkit max 3: az egyik befér a meglévőbe, a másik új slotba kerül.
    assert_eq!(inventory.try_add(stack(ItemId::Medkit, 2), &defs), None);

    assert_eq!(inventory.slots[0], Some(stack(ItemId::Medkit, 3)));
    assert_eq!(inventory.slots[1], Some(stack(ItemId::Medkit, 1)));
}

#[test]
fn a_large_stack_is_split_across_slots() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();

    assert_eq!(
        inventory.try_add(stack(ItemId::MetalScrap, 45), &defs),
        None
    );

    assert_eq!(inventory.slots[0], Some(stack(ItemId::MetalScrap, 20)));
    assert_eq!(inventory.slots[1], Some(stack(ItemId::MetalScrap, 20)));
    assert_eq!(inventory.slots[2], Some(stack(ItemId::MetalScrap, 5)));
}

#[test]
fn different_items_never_merge() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    inventory.try_add(stack(ItemId::Battery, 1), &defs);

    inventory.try_add(stack(ItemId::Medkit, 1), &defs);

    assert_eq!(inventory.slots[0], Some(stack(ItemId::Battery, 1)));
    assert_eq!(inventory.slots[1], Some(stack(ItemId::Medkit, 1)));
}

#[test]
fn a_full_inventory_returns_the_whole_stack() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    for slot in inventory.slots.iter_mut() {
        *slot = Some(stack(ItemId::MetalScrap, 20));
    }
    let before = inventory.clone();

    let rest = inventory.try_add(stack(ItemId::MetalScrap, 3), &defs);

    assert_eq!(rest, Some(stack(ItemId::MetalScrap, 3)));
    assert_eq!(inventory, before, "semmi nem változhat");
}

#[test]
fn a_nearly_full_inventory_returns_only_the_remainder() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    for slot in inventory.slots.iter_mut() {
        *slot = Some(stack(ItemId::Battery, 5));
    }
    inventory.slots[SLOT_COUNT - 1] = Some(stack(ItemId::MetalScrap, 18));

    let rest = inventory.try_add(stack(ItemId::MetalScrap, 5), &defs);

    assert_eq!(rest, Some(stack(ItemId::MetalScrap, 3)));
    assert_eq!(
        inventory.slots[SLOT_COUNT - 1],
        Some(stack(ItemId::MetalScrap, 20))
    );
}

#[test]
fn an_empty_stack_changes_nothing() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();

    assert_eq!(inventory.try_add(stack(ItemId::Battery, 0), &defs), None);
    assert_eq!(inventory, Inventory::default());
}

fn weapon(kind: WeaponKind, mag: u32) -> WeaponItem {
    WeaponItem { kind, mag }
}

#[test]
fn a_picked_up_weapon_fills_the_empty_slot_and_goes_in_hand() {
    let mut inventory =
        Inventory::with_weapons([Some(WeaponItem::full(WeaponKind::RifleAutoG36)), None]);

    let swapped = inventory.receive_weapon(weapon(WeaponKind::RifleAutoAa12, 9));

    assert_eq!(swapped, None);
    assert_eq!(inventory.active_weapon, 1);
    assert_eq!(
        inventory.active(),
        Some(weapon(WeaponKind::RifleAutoAa12, 9))
    );
}

#[test]
fn with_both_slots_full_the_weapon_in_hand_is_swapped_out() {
    let mut inventory = Inventory::with_weapons([
        Some(weapon(WeaponKind::RifleAutoG36, 4)),
        Some(WeaponItem::full(WeaponKind::SmgKrissVector)),
    ]);
    inventory.active_weapon = 1;

    let swapped = inventory.receive_weapon(WeaponItem::full(WeaponKind::RifleAutoAa12));

    assert_eq!(swapped, Some(WeaponItem::full(WeaponKind::SmgKrissVector)));
    assert_eq!(inventory.active_weapon, 1);
    assert_eq!(
        inventory.weapons[0],
        Some(weapon(WeaponKind::RifleAutoG36, 4)),
        "a másik slot érintetlen"
    );
}

#[test]
fn weapons_and_items_do_not_mix_between_the_grid_and_the_weapon_slots() {
    let defs = ItemDefs::default();
    let mut inventory =
        Inventory::with_weapons([Some(WeaponItem::full(WeaponKind::RifleAutoG36)), None]);
    inventory.slots[0] = Some(stack(ItemId::Battery, 1));

    assert!(!inventory.move_stack(0, WEAPON_SLOT_BASE + 1, 1, &defs));
    assert!(!inventory.move_stack(WEAPON_SLOT_BASE, 1, 1, &defs));
    assert!(inventory.move_stack(WEAPON_SLOT_BASE, WEAPON_SLOT_BASE + 1, 1, &defs));
    assert_eq!(inventory.weapons[0], None);
    assert_eq!(inventory.active_weapon, 1);
}

#[test]
fn switching_and_back_keeps_each_weapons_magazine() {
    let mut inventory = Inventory::with_weapons([
        Some(WeaponItem::full(WeaponKind::RifleAutoG36)),
        Some(WeaponItem::full(WeaponKind::SmgKrissVector)),
    ]);
    let mut gun = Weapon::equipped(WeaponItem::full(WeaponKind::RifleAutoG36));
    gun.mag = 11;

    change_loadout(&mut inventory, &mut gun, |inventory| {
        inventory.select_weapon(1)
    });
    assert_eq!((gun.kind, gun.mag), (WeaponKind::SmgKrissVector, 33));
    gun.mag = 5;

    change_loadout(&mut inventory, &mut gun, |inventory| {
        inventory.select_weapon(0)
    });
    assert_eq!((gun.kind, gun.mag), (WeaponKind::RifleAutoG36, 11));
    assert_eq!(
        inventory.weapons[1],
        Some(weapon(WeaponKind::SmgKrissVector, 5))
    );
}

#[test]
fn ammo_reserve_counts_boxes_and_loose_rounds_per_caliber() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();

    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Rifle556), 0);
    inventory.try_add(stack(ItemId::Ammo556, 2), &defs);
    inventory.try_add(stack(ItemId::Ammo45Acp, 1), &defs);
    inventory.loose_ammo[AmmoCaliber::Pistol45.index()] = 7;

    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Rifle556), 60);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Pistol45), 37);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Shotgun12), 0);
}

#[test]
fn taking_ammo_rounds_keeps_the_unused_part_of_a_box() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    let caliber = AmmoCaliber::Rifle556;
    inventory.try_add(stack(ItemId::Ammo556, 2), &defs);

    assert_eq!(inventory.take_ammo_rounds(caliber, 1), 1);
    assert_eq!(inventory.count(ItemId::Ammo556), 1);
    assert_eq!(inventory.loose_ammo[caliber.index()], 29);
    assert_eq!(inventory.ammo_reserve(caliber), 59);

    assert_eq!(inventory.take_ammo_rounds(caliber, 40), 40);
    assert_eq!(inventory.count(ItemId::Ammo556), 0);
    assert_eq!(inventory.loose_ammo[caliber.index()], 19);
    assert_eq!(inventory.ammo_reserve(caliber), 19);

    assert_eq!(inventory.take_ammo_rounds(caliber, 50), 19);
    assert_eq!(inventory.ammo_reserve(caliber), 0);
}

#[test]
fn a_shotgun_box_holds_twenty_shells() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    let caliber = AmmoCaliber::Shotgun12;
    inventory.try_add(stack(ItemId::Ammo12Gauge, 1), &defs);

    assert_eq!(inventory.ammo_reserve(caliber), 20);
    assert_eq!(inventory.take_ammo_rounds(caliber, 5), 5);
    assert_eq!(inventory.count(ItemId::Ammo12Gauge), 0);
    assert_eq!(inventory.loose_ammo[caliber.index()], 15);
    assert_eq!(inventory.ammo_reserve(caliber), 15);
}
