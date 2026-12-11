use bevy::prelude::*;
use bevy_replicon::prelude::ToClients;

use super::drag::{Release, drag_amount, resolve_release, wire};
use super::ops::process_inventory_ops;
use super::ui::{Layout, layout_for};
use super::{
    Inventory, InventoryNotice, SLOT_COUNT, Slot, SlotContent, TURRET_SLOT_BASE,
    TURRET_WEAPON_INDEX, WEAPON_SLOT_BASE, content_at, slot_of,
};
use crate::arena::Arena;
use crate::collision::StaticColliders;
use crate::items::{
    Dropped, GroundItem, GroundWeapon, ItemDefs, ItemId, ItemStack, MAX_DROPPED_ITEMS,
};
use crate::player::{Aim, Player, PlayerOwner};
use crate::rate_limit::ActionLimits;
use crate::session::{PlayerAction, PlayerSlot, SlotAction};
use crate::turret::Turret;
use crate::turret_inventory::TurretInventory;
use crate::weapon::{Weapon, WeaponItem, WeaponKind};

fn stack(id: ItemId, count: u32) -> ItemStack {
    ItemStack::new(id, count)
}

fn inventory_with(slots: &[(usize, ItemStack)]) -> Inventory {
    let mut inventory = Inventory::default();
    for &(index, stack) in slots {
        inventory.slots[index] = Some(stack);
    }
    inventory
}

#[test]
fn moving_onto_an_empty_slot_moves_the_whole_stack() {
    let defs = ItemDefs::default();
    let mut inventory = inventory_with(&[(0, stack(ItemId::Battery, 4))]);

    assert!(inventory.move_stack(0, 7, 4, &defs));

    assert_eq!(inventory.slots[0], None);
    assert_eq!(inventory.slots[7], Some(stack(ItemId::Battery, 4)));
}

#[test]
fn moving_part_of_a_stack_splits_it() {
    let defs = ItemDefs::default();
    let mut inventory = inventory_with(&[(0, stack(ItemId::MetalScrap, 9))]);

    assert!(inventory.move_stack(0, 1, 5, &defs));

    assert_eq!(inventory.slots[0], Some(stack(ItemId::MetalScrap, 4)));
    assert_eq!(inventory.slots[1], Some(stack(ItemId::MetalScrap, 5)));
}

#[test]
fn same_type_stacks_merge_up_to_the_stack_limit() {
    let defs = ItemDefs::default();
    let mut inventory = inventory_with(&[
        (0, stack(ItemId::Battery, 4)),
        (1, stack(ItemId::Battery, 3)),
    ]);

    // Battery max 5: csak 2 fér el, 2 marad a forrásban.
    assert!(inventory.move_stack(0, 1, 4, &defs));

    assert_eq!(inventory.slots[1], Some(stack(ItemId::Battery, 5)));
    assert_eq!(inventory.slots[0], Some(stack(ItemId::Battery, 2)));
}

#[test]
fn a_full_target_stack_of_the_same_type_refuses_the_move() {
    let defs = ItemDefs::default();
    let mut inventory = inventory_with(&[
        (0, stack(ItemId::Battery, 2)),
        (1, stack(ItemId::Battery, 5)),
    ]);
    let before = inventory.clone();

    assert!(!inventory.move_stack(0, 1, 2, &defs));
    assert_eq!(inventory, before);
}

#[test]
fn different_types_swap_only_when_the_whole_stack_is_moved() {
    let defs = ItemDefs::default();
    let mut inventory = inventory_with(&[
        (0, stack(ItemId::Battery, 3)),
        (1, stack(ItemId::Medkit, 2)),
    ]);

    assert!(
        !inventory.move_stack(0, 1, 1, &defs),
        "félstack nem cserélhető"
    );
    assert_eq!(inventory.slots[0], Some(stack(ItemId::Battery, 3)));

    assert!(inventory.move_stack(0, 1, 3, &defs));
    assert_eq!(inventory.slots[0], Some(stack(ItemId::Medkit, 2)));
    assert_eq!(inventory.slots[1], Some(stack(ItemId::Battery, 3)));
}

#[test]
fn invalid_moves_change_nothing() {
    let defs = ItemDefs::default();
    let mut inventory = inventory_with(&[(0, stack(ItemId::Medkit, 1))]);
    let before = inventory.clone();

    assert!(!inventory.move_stack(0, 0, 1, &defs), "ugyanaz a slot");
    assert!(
        !inventory.move_stack(0, SLOT_COUNT, 1, &defs),
        "tartományon kívül"
    );
    assert!(!inventory.move_stack(5, 6, 1, &defs), "üres forrás");
    assert!(!inventory.move_stack(0, 1, 0, &defs), "nulla darab");
    assert_eq!(inventory, before);
}

#[test]
fn taking_removes_up_to_the_requested_amount() {
    let mut inventory = inventory_with(&[(2, stack(ItemId::MetalScrap, 6))]);

    assert_eq!(inventory.take(2, 2), Some(stack(ItemId::MetalScrap, 2)));
    assert_eq!(inventory.slots[2], Some(stack(ItemId::MetalScrap, 4)));

    assert_eq!(inventory.take(2, 99), Some(stack(ItemId::MetalScrap, 4)));
    assert_eq!(inventory.slots[2], None, "az üres stack eltűnik");
    assert_eq!(inventory.take(2, 1), None);
    assert_eq!(inventory.take(SLOT_COUNT, 1), None);
}

#[test]
fn drag_amount_is_the_whole_stack_or_half_rounded_up() {
    let scrap = |count| SlotContent::Stack(stack(ItemId::MetalScrap, count));
    assert_eq!(drag_amount(MouseButton::Left, scrap(7)), 7);
    assert_eq!(drag_amount(MouseButton::Right, scrap(7)), 4);
    assert_eq!(drag_amount(MouseButton::Right, scrap(1)), 1);
    let rifle = SlotContent::Weapon(WeaponItem::full(WeaponKind::RifleAutoG36));
    assert_eq!(
        drag_amount(MouseButton::Right, rifle),
        1,
        "a fegyver egy darab"
    );
}

#[test]
fn releasing_a_drag_moves_drops_or_cancels() {
    assert_eq!(resolve_release(3, Some(5), true), Release::Move { to: 5 });
    assert_eq!(
        resolve_release(3, Some(3), true),
        Release::Cancel,
        "ugyanaz a slot"
    );
    assert_eq!(
        resolve_release(3, None, false),
        Release::Drop,
        "a panelen kívül"
    );
    assert_eq!(
        resolve_release(3, None, true),
        Release::Cancel,
        "a panel üres része"
    );
}

#[test]
fn weapons_only_move_between_the_two_weapon_slots() {
    let first = WEAPON_SLOT_BASE;
    let second = WEAPON_SLOT_BASE + 1;
    assert_eq!(
        resolve_release(first, Some(second), true),
        Release::Move { to: second }
    );
    assert_eq!(resolve_release(first, Some(4), true), Release::Cancel);
    assert_eq!(resolve_release(4, Some(second), true), Release::Cancel);
    assert_eq!(resolve_release(first, None, false), Release::Drop);
}

#[test]
fn wire_values_saturate_instead_of_wrapping() {
    assert_eq!(wire(7usize), 7);
    assert_eq!(wire(20u32), 20);
    assert_eq!(wire(1000u32), u8::MAX);
}

#[test]
fn the_panel_takes_a_third_of_the_screen_at_the_largest_scale_that_fits() {
    let full_hd = layout_for(Vec2::new(1920.0, 1080.0));
    assert_eq!(
        full_hd.width,
        640.0 - 14.0,
        "a szélesség harmada, a margó nélkül"
    );
    assert_eq!(full_hd.scale, 3.0);
    assert!(Layout::content_height(full_hd.scale) <= 1080.0 - full_hd.top - full_hd.bottom);
    assert!(
        Layout::content_height(full_hd.scale + 1.0) > 1080.0 - full_hd.top - full_hd.bottom,
        "a következő szorzó már nem férne el"
    );

    let qhd = layout_for(Vec2::new(2560.0, 1440.0));
    assert!(
        qhd.scale > full_hd.scale,
        "nagyobb képernyőn nagyobb slotok"
    );
    assert!(Layout::content_width(qhd.scale) <= qhd.width);
}

#[test]
fn a_small_window_uses_the_smallest_scale_and_the_full_height() {
    let small = layout_for(Vec2::new(1280.0, 720.0));
    assert_eq!(small.scale, 2.0);
    assert!(
        small.top < 100.0 && small.bottom < 100.0,
        "a HUD elemek közé nem fér"
    );
    assert!(Layout::content_height(small.scale) <= 720.0 - small.top - small.bottom);
}

fn ops_app() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ItemDefs>()
        .init_resource::<Arena>()
        .init_resource::<StaticColliders>()
        .init_resource::<ActionLimits>()
        .add_message::<SlotAction>()
        .add_message::<InventoryNotice>()
        .add_message::<ToClients<InventoryNotice>>()
        .add_systems(Update, process_inventory_ops);
    let rifle = WeaponItem::full(WeaponKind::RifleAutoG36);
    let player = app
        .world_mut()
        .spawn((
            Player,
            PlayerOwner(PlayerSlot::Host),
            Transform::from_xyz(100.0, 50.0, 0.0),
            Aim::default(),
            Inventory::with_weapons([
                Some(rifle),
                Some(WeaponItem::full(WeaponKind::SmgKrissVector)),
            ]),
            Weapon::equipped(rifle),
        ))
        .id();
    (app, player)
}

fn send(app: &mut App, slot: PlayerSlot, action: PlayerAction) {
    app.world_mut().write_message(SlotAction { slot, action });
    app.update();
}

fn ground_items(app: &mut App) -> Vec<(Vec3, ItemStack)> {
    let mut query = app.world_mut().query::<(&Transform, &GroundItem)>();
    query
        .iter(app.world())
        .map(|(transform, item)| (transform.translation, item.stack))
        .collect()
}

#[test]
fn the_host_applies_move_requests_for_the_requesting_slot() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[0] = Some(stack(ItemId::Medkit, 2));

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::MoveItem {
            from: 0,
            to: 4,
            amount: 2,
        },
    );

    let inventory = app.world().get::<Inventory>(player).unwrap();
    assert_eq!(inventory.slots[0], None);
    assert_eq!(inventory.slots[4], Some(stack(ItemId::Medkit, 2)));
}

#[test]
fn requests_from_another_slot_do_not_touch_this_players_inventory() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[0] = Some(stack(ItemId::Medkit, 2));

    send(
        &mut app,
        PlayerSlot::Client,
        PlayerAction::DropItem { slot: 0, amount: 2 },
    );

    assert_eq!(
        app.world().get::<Inventory>(player).unwrap().slots[0],
        Some(stack(ItemId::Medkit, 2))
    );
    assert!(ground_items(&mut app).is_empty());
}

#[test]
fn dropping_puts_the_stack_on_the_ground_in_front_of_the_player() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[3] =
        Some(stack(ItemId::MetalScrap, 9));
    app.world_mut().get_mut::<Aim>(player).unwrap().angle = 0.0;

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem { slot: 3, amount: 4 },
    );

    let inventory = app.world().get::<Inventory>(player).unwrap();
    assert_eq!(inventory.slots[3], Some(stack(ItemId::MetalScrap, 5)));
    let items = ground_items(&mut app);
    assert_eq!(items.len(), 1);
    let (position, dropped) = items[0];
    assert_eq!(dropped, stack(ItemId::MetalScrap, 4));
    assert!((position.x - 134.0).abs() < 0.01 && (position.y - 50.0).abs() < 0.01);
}

#[test]
fn dropping_an_empty_slot_or_a_bad_index_does_nothing() {
    let (mut app, _) = ops_app();

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem { slot: 0, amount: 1 },
    );
    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem {
            slot: 200,
            amount: 1,
        },
    );

    assert!(ground_items(&mut app).is_empty());
}

fn ground_total(app: &mut App) -> u32 {
    ground_items(app).iter().map(|(_, stack)| stack.count).sum()
}

#[test]
fn a_flood_of_drop_requests_is_rate_limited() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[0] =
        Some(stack(ItemId::MetalScrap, 20));

    for _ in 0..12 {
        app.world_mut().write_message(SlotAction {
            slot: PlayerSlot::Host,
            action: PlayerAction::DropItem { slot: 0, amount: 1 },
        });
    }
    app.update();

    let burst = ground_total(&mut app);
    assert!(
        burst > 0 && burst < 12,
        "a burst után a kérések elvesznek: {burst}"
    );
    let left = app.world().get::<Inventory>(player).unwrap().slots[0].unwrap();
    assert_eq!(
        left.count + burst,
        20,
        "semmi nem vész el a leejtett tárgyakból"
    );
}

#[test]
fn dropping_next_to_a_same_type_stack_merges_instead_of_spawning() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[0] =
        Some(stack(ItemId::MetalScrap, 9));

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem { slot: 0, amount: 2 },
    );
    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem { slot: 0, amount: 3 },
    );

    let items = ground_items(&mut app);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1, stack(ItemId::MetalScrap, 5));
}

#[test]
fn the_oldest_dropped_item_makes_room_at_the_cap() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[0] =
        Some(stack(ItemId::Battery, 1));
    for index in 0..MAX_DROPPED_ITEMS {
        app.world_mut().spawn((
            GroundItem {
                stack: stack(ItemId::Medkit, 1),
            },
            Transform::from_xyz(-400.0 + index as f32 * 20.0, 300.0, 0.0),
            Dropped {
                at: 10.0 + index as f32,
            },
        ));
    }

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem { slot: 0, amount: 1 },
    );

    let mut query = app.world_mut().query::<(&GroundItem, &Dropped)>();
    let dropped: Vec<_> = query.iter(app.world()).collect();
    assert_eq!(dropped.len(), MAX_DROPPED_ITEMS);
    assert!(dropped.iter().all(|(_, dropped)| dropped.at != 10.0));
    assert!(
        dropped
            .iter()
            .any(|(item, _)| item.stack.id == ItemId::Battery)
    );
}

#[derive(Resource, Default)]
struct Notices(Vec<InventoryNotice>);

fn collect_notices(mut notices: MessageReader<InventoryNotice>, mut seen: ResMut<Notices>) {
    seen.0.extend(notices.read().copied());
}

fn ground_weapons(app: &mut App) -> Vec<WeaponItem> {
    let mut query = app.world_mut().query::<&GroundWeapon>();
    query
        .iter(app.world())
        .map(|ground| ground.weapon)
        .collect()
}

#[test]
fn dropping_the_weapon_in_hand_leaves_its_magazine_and_equips_the_other() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Weapon>(player).unwrap().mag = 7;

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem {
            slot: WEAPON_SLOT_BASE as u8,
            amount: 1,
        },
    );

    assert_eq!(
        ground_weapons(&mut app),
        [WeaponItem {
            kind: WeaponKind::RifleAutoG36,
            mag: 7
        }]
    );
    let inventory = app.world().get::<Inventory>(player).unwrap();
    assert_eq!(inventory.weapons[0], None);
    assert_eq!(inventory.active_weapon, 1);
    assert_eq!(
        app.world().get::<Weapon>(player).unwrap().kind,
        WeaponKind::SmgKrissVector,
        "a megmaradt fegyver kerül kézbe"
    );
}

#[test]
fn the_last_weapon_cannot_be_dropped() {
    let (mut app, player) = ops_app();
    app.init_resource::<Notices>()
        .add_systems(Update, collect_notices.after(process_inventory_ops));
    app.world_mut()
        .get_mut::<Inventory>(player)
        .unwrap()
        .weapons[1] = None;

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem {
            slot: WEAPON_SLOT_BASE as u8,
            amount: 1,
        },
    );

    assert!(ground_weapons(&mut app).is_empty());
    assert!(app.world().get::<Inventory>(player).unwrap().weapons[0].is_some());
    assert_eq!(
        app.world().resource::<Notices>().0,
        [InventoryNotice::LastWeapon]
    );
}

#[test]
fn swapping_the_weapon_slots_keeps_the_same_weapon_in_hand() {
    let (mut app, player) = ops_app();
    app.world_mut().get_mut::<Weapon>(player).unwrap().mag = 12;

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::MoveItem {
            from: WEAPON_SLOT_BASE as u8,
            to: WEAPON_SLOT_BASE as u8 + 1,
            amount: 1,
        },
    );

    let inventory = app.world().get::<Inventory>(player).unwrap();
    assert_eq!(
        inventory.weapons[1].map(|item| item.kind),
        Some(WeaponKind::RifleAutoG36)
    );
    assert_eq!(
        inventory.active_weapon, 1,
        "a kézben lévő jelölő a fegyverrel megy"
    );
    let weapon = app.world().get::<Weapon>(player).unwrap();
    assert_eq!(
        (weapon.kind, weapon.mag),
        (WeaponKind::RifleAutoG36, 12),
        "nincs fegyverváltás"
    );
}

#[test]
fn slot_indices_decode_into_the_players_and_the_turrets_slots() {
    assert_eq!(slot_of(0), Some(Slot::Cell(0)));
    assert_eq!(slot_of(29), Some(Slot::Cell(29)));
    assert_eq!(slot_of(30), Some(Slot::Weapon(0)));
    assert_eq!(slot_of(31), Some(Slot::Weapon(1)));
    assert_eq!(slot_of(TURRET_SLOT_BASE), Some(Slot::TurretCell(0)));
    assert_eq!(slot_of(TURRET_SLOT_BASE + 11), Some(Slot::TurretCell(11)));
    assert_eq!(slot_of(TURRET_WEAPON_INDEX), Some(Slot::TurretWeapon));
    assert_eq!(slot_of(TURRET_WEAPON_INDEX + 1), None);
    assert!(Slot::TurretCell(3).is_turret() && !Slot::Cell(3).is_turret());
    assert!(Slot::Weapon(0).is_weapon() && Slot::TurretWeapon.is_weapon());
}

#[test]
fn a_slot_index_reads_the_open_turret_only_when_there_is_one() {
    let player = inventory_with(&[(0, stack(ItemId::Medkit, 1))]);
    let turret = TurretInventory::starting();

    assert_eq!(
        content_at(&player, Some(&turret), TURRET_SLOT_BASE),
        Some(SlotContent::Stack(stack(ItemId::Ammo, 8)))
    );
    assert_eq!(
        content_at(&player, Some(&turret), TURRET_WEAPON_INDEX),
        Some(SlotContent::Weapon(turret.weapon))
    );
    assert_eq!(content_at(&player, None, TURRET_SLOT_BASE), None);
    assert_eq!(
        content_at(&player, None, 0),
        Some(SlotContent::Stack(stack(ItemId::Medkit, 1)))
    );
}

fn spawn_turret_at(app: &mut App, x: f32) -> Entity {
    app.world_mut()
        .spawn((
            Turret::basic(),
            TurretInventory::starting(),
            Transform::from_xyz(x, 50.0, 0.0),
        ))
        .id()
}

#[test]
fn the_host_moves_items_between_the_player_and_the_turret_in_reach() {
    let (mut app, player) = ops_app();
    let turret = spawn_turret_at(&mut app, 120.0);
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[0] =
        Some(stack(ItemId::Battery, 3));

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::MoveItem {
            from: 0,
            to: TURRET_SLOT_BASE as u8 + 4,
            amount: 3,
        },
    );

    let turret_inventory = app.world().get::<TurretInventory>(turret).unwrap();
    assert_eq!(turret_inventory.slots[4], Some(stack(ItemId::Battery, 3)));
    assert_eq!(app.world().get::<Inventory>(player).unwrap().slots[0], None);
}

#[test]
fn a_turret_out_of_reach_ignores_the_request() {
    let (mut app, player) = ops_app();
    let turret = spawn_turret_at(&mut app, 100.0 + crate::interaction::INTERACT_RADIUS + 10.0);
    app.world_mut().get_mut::<Inventory>(player).unwrap().slots[0] =
        Some(stack(ItemId::Battery, 3));

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::MoveItem {
            from: 0,
            to: TURRET_SLOT_BASE as u8 + 4,
            amount: 3,
        },
    );

    assert_eq!(
        app.world().get::<TurretInventory>(turret).unwrap(),
        &TurretInventory::starting()
    );
    assert!(app.world().get::<Inventory>(player).unwrap().slots[0].is_some());
}

#[test]
fn swapping_in_a_weapon_arms_the_player_with_the_turrets_gun() {
    let (mut app, player) = ops_app();
    let turret = spawn_turret_at(&mut app, 120.0);
    app.world_mut()
        .get_mut::<TurretInventory>(turret)
        .unwrap()
        .weapon = WeaponItem::full(WeaponKind::RifleAutoAa12);

    // A kézben lévő G36-ot a turret AA-12-esére cseréljük.
    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::MoveItem {
            from: WEAPON_SLOT_BASE as u8,
            to: TURRET_WEAPON_INDEX as u8,
            amount: 1,
        },
    );

    assert_eq!(
        app.world()
            .get::<TurretInventory>(turret)
            .unwrap()
            .weapon
            .kind,
        WeaponKind::RifleAutoG36
    );
    assert_eq!(
        app.world().get::<Inventory>(player).unwrap().weapons[0].map(|item| item.kind),
        Some(WeaponKind::RifleAutoAa12)
    );
    assert_eq!(
        app.world().get::<Weapon>(player).unwrap().kind,
        WeaponKind::RifleAutoAa12,
        "a kézben lévő fegyver azonnal az új"
    );
}

#[test]
fn items_dropped_from_the_turret_land_on_the_ground_but_its_gun_is_locked() {
    let (mut app, _) = ops_app();
    let turret = spawn_turret_at(&mut app, 120.0);

    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem {
            slot: TURRET_SLOT_BASE as u8,
            amount: 3,
        },
    );
    send(
        &mut app,
        PlayerSlot::Host,
        PlayerAction::DropItem {
            slot: TURRET_WEAPON_INDEX as u8,
            amount: 1,
        },
    );

    let turret_inventory = app.world().get::<TurretInventory>(turret).unwrap();
    assert_eq!(turret_inventory.slots[0], Some(stack(ItemId::Ammo, 5)));
    assert_eq!(turret_inventory.weapon, TurretInventory::starting().weapon);
    let items = ground_items(&mut app);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].1, stack(ItemId::Ammo, 3));
    assert!(ground_weapons(&mut app).is_empty());
}
#[test]
fn dragging_between_the_two_panels_follows_the_same_rules() {
    let turret_cell = TURRET_SLOT_BASE + 3;

    assert_eq!(
        resolve_release(4, Some(turret_cell), true),
        Release::Move { to: turret_cell }
    );
    assert_eq!(
        resolve_release(turret_cell, Some(4), true),
        Release::Move { to: 4 }
    );
    assert_eq!(
        resolve_release(WEAPON_SLOT_BASE, Some(TURRET_WEAPON_INDEX), true),
        Release::Move {
            to: TURRET_WEAPON_INDEX
        }
    );
    assert_eq!(
        resolve_release(WEAPON_SLOT_BASE, Some(turret_cell), true),
        Release::Cancel,
        "fegyver nem kerül rácsba"
    );
    assert_eq!(
        resolve_release(turret_cell, None, false),
        Release::Drop,
        "a turret tárgya a földre dobható"
    );
    assert_eq!(
        resolve_release(TURRET_WEAPON_INDEX, None, false),
        Release::Cancel,
        "a turret fegyvere zárolt"
    );
}
