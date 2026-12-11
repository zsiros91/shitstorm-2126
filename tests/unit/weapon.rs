use super::{
    AA12_MAG_SIZE, G36_MAG_SIZE, KRISS_VECTOR_MAG_SIZE, Weapon, WeaponItem, WeaponKind,
    shot_spread, triangular_spread,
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
fn equipping_sets_each_weapons_stats_and_keeps_its_magazine() {
    let rifle = Weapon::equipped(WeaponItem {
        kind: WeaponKind::RifleAutoG36,
        mag: 11,
    });
    assert_eq!((rifle.mag, rifle.mag_size), (11, G36_MAG_SIZE));
    assert_eq!(rifle.penetration, 2);
    assert_eq!(rifle.knockback, 180.0);
    assert_eq!(rifle.item().mag, 11);

    let shotgun = Weapon::equipped(WeaponItem::full(WeaponKind::RifleAutoAa12));
    assert_eq!(
        (shotgun.mag, shotgun.mag_size),
        (AA12_MAG_SIZE, AA12_MAG_SIZE)
    );
    assert_eq!(shotgun.pellet_count, 10);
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
}
