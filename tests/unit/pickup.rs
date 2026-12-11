use bevy::prelude::*;
use bevy_replicon::prelude::ToClients;

use super::highlight::{pickup_label, weapon_pickup_label};
use super::notice::Toast;
use super::process::{Outcome, process_pickups, take_item};
use super::{PICKUP_RADIUS, nearest_within};
use crate::inventory::{Inventory, InventoryNotice};
use crate::items::{GroundItem, GroundWeapon, ItemDefs, ItemId, ItemStack};
use crate::player::{Player, PlayerOwner};
use crate::rate_limit::ActionLimits;
use crate::session::{PlayerAction, PlayerSlot, SlotAction};
use crate::weapon::{Weapon, WeaponItem, WeaponKind};

#[derive(Resource, Default)]
struct Seen {
    local: usize,
    guest: usize,
}

fn count_notices(
    mut local: MessageReader<InventoryNotice>,
    mut guest: MessageReader<ToClients<InventoryNotice>>,
    mut seen: ResMut<Seen>,
) {
    seen.local += local.read().count();
    seen.guest += guest.read().count();
}

fn pickup_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ItemDefs>()
        .init_resource::<Seen>()
        .init_resource::<ActionLimits>()
        .add_message::<SlotAction>()
        .add_message::<InventoryNotice>()
        .add_message::<ToClients<InventoryNotice>>()
        .add_systems(Update, (process_pickups, count_notices).chain());
    app
}

fn spawn_player(app: &mut App, slot: PlayerSlot, x: f32) -> Entity {
    let rifle = WeaponItem::full(WeaponKind::RifleAutoG36);
    app.world_mut()
        .spawn((
            Player,
            PlayerOwner(slot),
            Transform::from_xyz(x, 0.0, 0.0),
            Inventory::with_weapons([Some(rifle), None]),
            Weapon::equipped(rifle),
        ))
        .id()
}

fn spawn_weapon(app: &mut App, x: f32, weapon: WeaponItem) -> Entity {
    app.world_mut()
        .spawn((GroundWeapon { weapon }, Transform::from_xyz(x, 0.0, 1.0)))
        .id()
}

fn ground_weapons(app: &mut App) -> Vec<(f32, WeaponItem)> {
    let mut query = app.world_mut().query::<(&Transform, &GroundWeapon)>();
    query
        .iter(app.world())
        .map(|(transform, ground)| (transform.translation.x, ground.weapon))
        .collect()
}

fn spawn_item(app: &mut App, x: f32, id: ItemId, count: u32) -> Entity {
    app.world_mut()
        .spawn((
            GroundItem {
                stack: ItemStack::new(id, count),
            },
            Transform::from_xyz(x, 0.0, 1.0),
        ))
        .id()
}

fn request(app: &mut App, slot: PlayerSlot) {
    app.world_mut().write_message(SlotAction {
        slot,
        action: PlayerAction::Pickup,
    });
    app.update();
}

#[test]
fn the_nearest_candidate_inside_the_radius_wins() {
    let mut world = World::new();
    let (near, far, outside) = (
        world.spawn_empty().id(),
        world.spawn_empty().id(),
        world.spawn_empty().id(),
    );

    let pick = nearest_within(
        Vec2::ZERO,
        PICKUP_RADIUS,
        [
            (far, Vec2::new(PICKUP_RADIUS - 1.0, 0.0)),
            (near, Vec2::new(5.0, 0.0)),
            (outside, Vec2::new(PICKUP_RADIUS + 1.0, 0.0)),
        ]
        .into_iter(),
    );
    assert_eq!(pick, Some(near));

    let none = nearest_within(
        Vec2::ZERO,
        PICKUP_RADIUS,
        [(outside, Vec2::new(PICKUP_RADIUS + 1.0, 0.0))].into_iter(),
    );
    assert_eq!(none, None);
}

#[test]
fn a_fitting_item_is_picked_up_and_despawned() {
    let mut app = pickup_app();
    let player = spawn_player(&mut app, PlayerSlot::Host, 0.0);
    let item = spawn_item(&mut app, 10.0, ItemId::Battery, 2);

    request(&mut app, PlayerSlot::Host);

    assert!(app.world().get_entity(item).is_err(), "a tárgy eltűnik");
    assert_eq!(
        app.world().get::<Inventory>(player).unwrap().slots[0],
        Some(ItemStack::new(ItemId::Battery, 2))
    );
}

#[test]
fn a_partial_fit_leaves_the_remainder_on_the_ground() {
    let mut app = pickup_app();
    let player = spawn_player(&mut app, PlayerSlot::Host, 0.0);
    {
        let mut inventory = app.world_mut().get_mut::<Inventory>(player).unwrap();
        for slot in inventory.slots.iter_mut() {
            *slot = Some(ItemStack::new(ItemId::Battery, 5));
        }
        inventory.slots[29] = Some(ItemStack::new(ItemId::MetalScrap, 18));
    }
    let item = spawn_item(&mut app, 10.0, ItemId::MetalScrap, 5);

    request(&mut app, PlayerSlot::Host);

    assert_eq!(
        app.world().get::<GroundItem>(item).unwrap().stack,
        ItemStack::new(ItemId::MetalScrap, 3)
    );
    assert_eq!(
        app.world().resource::<Seen>().local,
        0,
        "részleges felvételnél nincs hibaüzenet"
    );
}

#[test]
fn a_full_inventory_keeps_the_item_and_notifies_the_host_player() {
    let mut app = pickup_app();
    let player = spawn_player(&mut app, PlayerSlot::Host, 0.0);
    for slot in app
        .world_mut()
        .get_mut::<Inventory>(player)
        .unwrap()
        .slots
        .iter_mut()
    {
        *slot = Some(ItemStack::new(ItemId::Battery, 5));
    }
    let item = spawn_item(&mut app, 10.0, ItemId::Medkit, 1);

    request(&mut app, PlayerSlot::Host);

    assert!(app.world().get_entity(item).is_ok());
    let seen = app.world().resource::<Seen>();
    assert_eq!((seen.local, seen.guest), (1, 0));
}

#[test]
fn a_guest_request_uses_the_guests_position_and_notifies_the_guest() {
    let mut app = pickup_app();
    spawn_player(&mut app, PlayerSlot::Host, -400.0);
    let guest = spawn_player(&mut app, PlayerSlot::Client, 100.0);
    for slot in app
        .world_mut()
        .get_mut::<Inventory>(guest)
        .unwrap()
        .slots
        .iter_mut()
    {
        *slot = Some(ItemStack::new(ItemId::Battery, 5));
    }
    let item = spawn_item(&mut app, 110.0, ItemId::Medkit, 1);

    request(&mut app, PlayerSlot::Client);

    assert!(app.world().get_entity(item).is_ok());
    let seen = app.world().resource::<Seen>();
    assert_eq!(
        (seen.local, seen.guest),
        (0, 1),
        "a hostnak nincs értesítés"
    );
}

#[test]
fn requests_far_from_any_item_do_nothing() {
    let mut app = pickup_app();
    let player = spawn_player(&mut app, PlayerSlot::Host, 0.0);
    spawn_item(&mut app, PICKUP_RADIUS + 20.0, ItemId::Battery, 1);

    request(&mut app, PlayerSlot::Host);

    assert!(
        app.world()
            .get::<Inventory>(player)
            .unwrap()
            .slots
            .iter()
            .all(Option::is_none),
        "semmi nem került be"
    );
}

#[test]
fn a_weapon_goes_into_the_free_slot_and_in_hand() {
    let mut app = pickup_app();
    let player = spawn_player(&mut app, PlayerSlot::Host, 0.0);
    let shotgun = WeaponItem {
        kind: WeaponKind::RifleAutoAa12,
        mag: 6,
    };
    let ground = spawn_weapon(&mut app, 10.0, shotgun);

    request(&mut app, PlayerSlot::Host);

    assert!(app.world().get_entity(ground).is_err());
    let inventory = app.world().get::<Inventory>(player).unwrap();
    assert_eq!(inventory.weapons[1], Some(shotgun));
    assert_eq!(inventory.active_weapon, 1);
    let weapon = app.world().get::<Weapon>(player).unwrap();
    assert_eq!((weapon.kind, weapon.mag), (WeaponKind::RifleAutoAa12, 6));
}

#[test]
fn with_both_slots_full_the_weapon_in_hand_is_left_where_the_new_one_was() {
    let mut app = pickup_app();
    let player = spawn_player(&mut app, PlayerSlot::Host, 0.0);
    app.world_mut()
        .get_mut::<Inventory>(player)
        .unwrap()
        .weapons[1] = Some(WeaponItem::full(WeaponKind::SmgKrissVector));
    app.world_mut().get_mut::<Weapon>(player).unwrap().mag = 3;
    spawn_weapon(&mut app, 10.0, WeaponItem::full(WeaponKind::RifleAutoAa12));

    request(&mut app, PlayerSlot::Host);

    assert_eq!(
        ground_weapons(&mut app),
        [(
            10.0,
            WeaponItem {
                kind: WeaponKind::RifleAutoG36,
                mag: 3
            }
        )],
        "a kézben lévő G36 a saját tárával kerül a földre"
    );
    let inventory = app.world().get::<Inventory>(player).unwrap();
    assert_eq!(
        inventory.weapons,
        [
            Some(WeaponItem::full(WeaponKind::RifleAutoAa12)),
            Some(WeaponItem::full(WeaponKind::SmgKrissVector))
        ]
    );
    assert_eq!(
        app.world().get::<Weapon>(player).unwrap().kind,
        WeaponKind::RifleAutoAa12
    );
}

#[test]
fn the_weapon_prompt_says_when_it_will_swap() {
    assert_eq!(
        weapon_pickup_label(WeaponKind::RifleAutoAa12, None),
        "PRESS [Q] PICK UP AA-12"
    );
    assert_eq!(
        weapon_pickup_label(WeaponKind::RifleAutoAa12, Some(WeaponKind::RifleAutoG36)),
        "PRESS [Q] SWAP G36 FOR AA-12"
    );
}

#[test]
fn take_item_reports_taken_partial_and_full() {
    let defs = ItemDefs::default();
    let mut inventory = Inventory::default();

    let (outcome, rest) = take_item(&mut inventory, ItemStack::new(ItemId::Medkit, 1), &defs);
    assert_eq!((outcome, rest), (Outcome::Taken, None));

    for slot in inventory.slots.iter_mut() {
        *slot = Some(ItemStack::new(ItemId::Battery, 5));
    }
    inventory.slots[0] = Some(ItemStack::new(ItemId::Medkit, 2));
    let (outcome, rest) = take_item(&mut inventory, ItemStack::new(ItemId::Medkit, 3), &defs);
    assert_eq!(outcome, Outcome::Partial);
    assert_eq!(rest, Some(ItemStack::new(ItemId::Medkit, 2)));

    let (outcome, _) = take_item(&mut inventory, ItemStack::new(ItemId::Medkit, 2), &defs);
    assert_eq!(outcome, Outcome::Full);
}

#[test]
fn the_pickup_label_names_the_item_and_only_shows_counts_above_one() {
    assert_eq!(pickup_label("Medkit", 1), "PRESS [Q] PICK UP MEDKIT");
    assert_eq!(
        pickup_label("Metal scrap", 3),
        "PRESS [Q] PICK UP METAL SCRAP x3"
    );
}

#[test]
fn the_toast_has_a_cooldown_and_expires() {
    let mut toast = Toast::default();

    assert!(toast.trigger());
    assert!(toast.visible());
    toast.tick(0.5);
    assert!(!toast.trigger(), "cooldown alatt nem indul újra");

    toast.tick(1.0);
    assert!(!toast.visible(), "az üzenet eltűnik");
    assert!(!toast.trigger(), "a cooldown még tart");

    toast.tick(1.0);
    assert!(toast.trigger());
}
