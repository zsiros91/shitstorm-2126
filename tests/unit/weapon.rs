use super::{
    AA12_MAG_SIZE, G36_MAG_SIZE, KRISS_VECTOR_MAG_SIZE, Weapon, WeaponItem, WeaponKind,
    finish_reload, shot_spread, start_reload, triangular_spread,
};
use crate::inventory::Inventory;
use crate::items::{AmmoCaliber, ItemDefs, ItemId, ItemStack};

#[test]
fn shot_spread_is_center_weighted_and_bounded() {
    let spread = 0.05;
    assert_eq!(triangular_spread(spread, 0.5, 0.5), 0.0);
    assert_eq!(triangular_spread(spread, 0.0, 0.0), -spread);
    assert_eq!(triangular_spread(spread, 1.0, 1.0), spread);
}

#[test]
fn shotgun_spread_is_uniform_across_its_wider_cone() {
    let spread = 0.42;
    assert_eq!(
        shot_spread(WeaponKind::RifleAutoAa12, spread, 0.0, 0.5),
        -spread
    );
    assert_eq!(
        shot_spread(WeaponKind::RifleAutoAa12, spread, 0.5, 0.5),
        0.0
    );
    assert_eq!(
        shot_spread(WeaponKind::RifleAutoAa12, spread, 1.0, 0.5),
        spread
    );
    assert_eq!(
        shot_spread(WeaponKind::RifleAutoG36, spread, 0.0, 0.0),
        -spread
    );
}

#[test]
fn equipping_sets_each_weapons_stats_and_keeps_its_magazine() {
    let rifle = Weapon::equipped(WeaponItem {
        kind: WeaponKind::RifleAutoG36,
        mag: 11,
    });
    assert_eq!((rifle.mag, rifle.mag_size), (11, G36_MAG_SIZE));
    assert_eq!(rifle.penetration, 2);
    assert_eq!(rifle.knockback, 300.0);
    assert_eq!(rifle.item().mag, 11);

    let shotgun = Weapon::equipped(WeaponItem::full(WeaponKind::RifleAutoAa12));
    assert_eq!(
        (shotgun.mag, shotgun.mag_size),
        (AA12_MAG_SIZE, AA12_MAG_SIZE)
    );
    assert_eq!(shotgun.pellet_count, 10);
    assert_eq!(shotgun.knockback, 34.0);
    assert_eq!(shotgun.range, 360.0);
    assert_eq!(shotgun.penetration, 0);

    let smg = Weapon::equipped(WeaponItem {
        kind: WeaponKind::SmgKrissVector,
        mag: 999,
    });
    assert_eq!(
        smg.mag, KRISS_VECTOR_MAG_SIZE,
        "a tár nem lehet a méreténél nagyobb"
    );
    assert_eq!(smg.fire_interval, 0.055);
    assert_eq!(smg.spread, 0.18);
    assert_eq!(smg.knockback, 130.0);
}

#[test]
fn reloading_uses_only_the_missing_rounds_from_inventory() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    inventory.try_add(ItemStack::new(ItemId::Ammo556, 2), &defs);
    let mut weapon = Weapon::equipped(WeaponItem {
        kind: WeaponKind::RifleAutoG36,
        mag: 25,
    });

    finish_reload(&mut weapon, &mut inventory);

    assert_eq!(weapon.mag, G36_MAG_SIZE);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Rifle556), 55);
}

#[test]
fn a_reload_cannot_start_without_matching_inventory_ammo() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    inventory.try_add(ItemStack::new(ItemId::Ammo45Acp, 2), &defs);
    let mut weapon = Weapon::equipped(WeaponItem {
        kind: WeaponKind::RifleAutoG36,
        mag: 0,
    });

    start_reload(&mut weapon, &inventory);

    assert!(!weapon.reloading);
    assert_eq!(weapon.mag, 0);
    assert_eq!(inventory.count(ItemId::Ammo45Acp), 2);
}

#[test]
fn each_weapon_reloads_from_its_own_caliber() {
    assert_eq!(
        WeaponKind::RifleAutoG36.ammo_caliber(),
        AmmoCaliber::Rifle556
    );
    assert_eq!(
        WeaponKind::SmgKrissVector.ammo_caliber(),
        AmmoCaliber::Pistol45
    );
    assert_eq!(
        WeaponKind::RifleAutoAa12.ammo_caliber(),
        AmmoCaliber::Shotgun12
    );

    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();
    inventory.try_add(ItemStack::new(ItemId::Ammo45Acp, 2), &defs);
    inventory.try_add(ItemStack::new(ItemId::Ammo12Gauge, 1), &defs);

    let mut kriss = Weapon::equipped(WeaponItem {
        kind: WeaponKind::SmgKrissVector,
        mag: 0,
    });
    finish_reload(&mut kriss, &mut inventory);
    assert_eq!(kriss.mag, KRISS_VECTOR_MAG_SIZE);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Pistol45), 27);

    let mut aa12 = Weapon::equipped(WeaponItem {
        kind: WeaponKind::RifleAutoAa12,
        mag: 0,
    });
    finish_reload(&mut aa12, &mut inventory);
    assert_eq!(aa12.mag, AA12_MAG_SIZE);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Shotgun12), 0);
    assert_eq!(
        inventory.ammo_reserve(AmmoCaliber::Rifle556),
        0,
        "reloading one caliber does not touch another"
    );
}
