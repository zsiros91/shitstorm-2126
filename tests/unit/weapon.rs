use super::{
    AA12_MAG_SIZE, G36_MAG_SIZE, KRISS_VECTOR_MAG_SIZE, Weapon, WeaponKind, shot_spread,
    triangular_spread,
};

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
fn switching_weapons_preserves_each_magazine() {
    let mut weapon = Weapon::rifle_auto_g36();
    assert_eq!(weapon.mag_size, G36_MAG_SIZE);
    assert_eq!(weapon.mag, G36_MAG_SIZE);
    assert_eq!(weapon.penetration, 2);
    assert_eq!(weapon.knockback, 180.0);

    weapon.mag = 11;
    weapon.switch_to(WeaponKind::RifleAutoAa12);
    assert_eq!(weapon.mag_size, AA12_MAG_SIZE);
    assert_eq!(weapon.mag, AA12_MAG_SIZE);
    assert_eq!(weapon.pellet_count, 10);
    assert_eq!(weapon.range, 360.0);
    assert_eq!(weapon.penetration, 0);
    assert_eq!(weapon.knockback, 28.0);

    weapon.mag = 3;
    weapon.switch_to(WeaponKind::RifleAutoG36);
    assert_eq!(weapon.mag, 11);

    weapon.switch_to(WeaponKind::RifleAutoAa12);
    assert_eq!(weapon.mag, 3);

    weapon.switch_to(WeaponKind::SmgKrissVector);
    assert_eq!(weapon.mag_size, KRISS_VECTOR_MAG_SIZE);
    assert_eq!(weapon.mag, KRISS_VECTOR_MAG_SIZE);
    assert_eq!(weapon.fire_interval, 0.055);
    assert_eq!(weapon.spread, 0.18);
    assert_eq!(weapon.penetration, 1);
    assert_eq!(weapon.knockback, 100.0);
    weapon.mag = 9;
    weapon.switch_to(WeaponKind::RifleAutoG36);
    weapon.switch_to(WeaponKind::SmgKrissVector);
    assert_eq!(weapon.mag, 9);
}
