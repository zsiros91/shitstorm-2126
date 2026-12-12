use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::apply::apply_interactions;
use super::channel::{Channel, Job};
use super::focus::{closest_in_reach, needs_help};
use super::prompt::{partner_prompt, turret_prompt};
use super::{INTERACT_RADIUS, InteractIntent, InteractKind, InteractProgress};
use crate::combat::{Dead, Health};
use crate::inventory::Inventory;
use crate::items::{ItemDefs, ItemId, ItemStack};
use crate::player::{MoveIntent, Player};
use crate::turret::{Battery, TURRET_AMMO_MAX, TURRET_ROUNDS_PER_BOX, Turret, TurretState};

fn app_with_quarter_second_frames() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ItemDefs>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )))
        .add_systems(Update, apply_interactions);
    app
}

fn spawn_player(app: &mut App, kind: Option<InteractKind>, health: f32, x: f32) -> Entity {
    app.world_mut()
        .spawn((
            Player,
            InteractIntent(kind),
            Transform::from_xyz(x, 0.0, 0.0),
            Health {
                current: health,
                max: 100.0,
            },
            MoveIntent::default(),
        ))
        .id()
}

fn spawn_turret(app: &mut App, x: f32) -> Entity {
    app.world_mut()
        .spawn((
            Turret::basic(),
            TurretState {
                ammo: 0,
                head_angle: 0.0,
            },
            Transform::from_xyz(x, 0.0, 0.0),
            Health {
                current: 50.0,
                max: 180.0,
            },
            Battery {
                charge: 10.0,
                max: 100.0,
            },
        ))
        .id()
}

fn give(app: &mut App, player: Entity, id: ItemId, count: u32) {
    let rest = app
        .world_mut()
        .get_mut::<Inventory>(player)
        .unwrap()
        .try_add(ItemStack::new(id, count), &ItemDefs::default());
    assert_eq!(rest, None, "a teszt inventoryba elfér");
}

fn carried(app: &App, player: Entity, id: ItemId) -> u32 {
    app.world().get::<Inventory>(player).unwrap().count(id)
}

fn frames(app: &mut App, count: usize) {
    for _ in 0..count {
        app.update();
    }
}

fn hold(app: &mut App, kind: InteractKind) {
    let mut intents = app.world_mut().query::<&mut InteractIntent>();
    for mut intent in intents.iter_mut(app.world_mut()) {
        intent.0 = Some(kind);
    }
}

#[test]
fn the_closest_candidate_inside_the_radius_wins() {
    let mut world = World::new();
    let near = world.spawn_empty().id();
    let far = world.spawn_empty().id();
    let outside = world.spawn_empty().id();

    let pick = closest_in_reach(
        Vec2::ZERO,
        [
            (far, Vec2::new(INTERACT_RADIUS - 1.0, 0.0)),
            (near, Vec2::new(10.0, 0.0)),
            (outside, Vec2::new(INTERACT_RADIUS + 1.0, 0.0)),
        ]
        .into_iter(),
    );
    assert_eq!(pick, Some(near));

    let none = closest_in_reach(
        Vec2::ZERO,
        [(outside, Vec2::new(INTERACT_RADIUS + 1.0, 0.0))].into_iter(),
    );
    assert_eq!(none, None);
}

#[test]
fn partners_need_help_when_hurt_or_down_but_not_after_leaving() {
    let hurt = Health {
        current: 10.0,
        max: 100.0,
    };

    assert!(needs_help(&hurt, false, false));
    assert!(needs_help(
        &Health {
            current: 0.0,
            ..hurt
        },
        true,
        false
    ));
    assert!(!needs_help(&Health::new(100.0), false, false));
    assert!(!needs_help(&hurt, true, true));
}

#[test]
fn a_heal_step_restores_thirty_percent_only_when_its_time_is_up() {
    let job = Job::SelfHeal;
    let mut channel = Channel::default();

    assert_eq!(channel.advance(job, job.rule(), 0.5, 1.2), 0.0);
    assert_eq!(channel.advance(job, job.rule(), 0.5, 0.2), 0.0);
    assert_eq!(channel.advance(job, job.rule(), 0.5, 0.1), 0.30);
}

#[test]
fn the_last_step_is_partial_and_proportionally_shorter() {
    let job = Job::SelfHeal;
    let mut channel = Channel::default();

    // A full 30% step takes 1.5s, so the remaining 5% takes a sixth of that.
    assert_eq!(channel.advance(job, job.rule(), 0.05, 0.2), 0.0);
    let restored = channel.advance(job, job.rule(), 0.05, 0.1);
    assert!((restored - 0.05).abs() < 1e-6);
}

#[test]
fn progress_covers_the_whole_hold_and_resets_when_it_is_interrupted() {
    let job = Job::SelfHeal;
    let mut channel = Channel::default();
    let mut missing = 0.30;

    channel.advance(job, job.rule(), missing, 0.375);
    assert_eq!(channel.percent(), 25);

    let restored = channel.advance(job, job.rule(), missing, 0.375);
    missing -= restored;
    assert_eq!(channel.percent(), 50);

    let restored = channel.advance(job, job.rule(), missing, 0.75);
    missing -= restored;
    assert_eq!(channel.percent(), 100);
    assert!(missing < 1e-6);

    channel.advance(job, job.rule(), 0.0, 0.1);
    assert_eq!(channel.percent(), 0, "a finished hold clears the bar");

    channel.advance(job, job.rule(), 0.5, 0.3);
    channel.cancel();
    assert_eq!(channel.percent(), 0);
}

#[test]
fn switching_target_discards_the_unfinished_step() {
    let mut world = World::new();
    let (first, second) = (world.spawn_empty().id(), world.spawn_empty().id());
    let mut channel = Channel::default();

    channel.advance(Job::HealPartner(first), Job::SelfHeal.rule(), 0.5, 0.7);
    let restored = channel.advance(Job::HealPartner(second), Job::SelfHeal.rule(), 0.5, 0.1);

    assert_eq!(restored, 0.0);
}

#[test]
fn holding_a_key_next_to_a_turret_services_it_in_steps_using_the_players_items() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Repair), 100.0, 0.0);
    let turret = spawn_turret(&mut app, 20.0);
    give(&mut app, player, ItemId::MetalScrap, 5);
    give(&mut app, player, ItemId::Battery, 3);
    give(&mut app, player, ItemId::Ammo556, 4);

    frames(&mut app, 5);
    let repaired = app.world().get::<Health>(turret).unwrap().current;
    assert!(
        (repaired - (50.0 + 0.15 * 180.0)).abs() < 1e-3,
        "one 15% step, got {repaired}"
    );
    assert_eq!(
        carried(&app, player, ItemId::MetalScrap),
        4,
        "a lépés egy hulladékba kerül"
    );

    hold(&mut app, InteractKind::Recharge);
    frames(&mut app, 5);
    let battery = app.world().get::<Battery>(turret).unwrap();
    assert_eq!(battery.charge, 85.0, "három elem tölti az akkut");
    assert_eq!(carried(&app, player, ItemId::Battery), 0);

    hold(&mut app, InteractKind::Reload);
    frames(&mut app, 5);
    let state = app.world().get::<TurretState>(turret).unwrap();
    assert_eq!(
        state.ammo,
        4 * TURRET_ROUNDS_PER_BOX,
        "négy doboz a turretbe kerül"
    );
    assert_eq!(carried(&app, player, ItemId::Ammo556), 0);
}

#[test]
fn upkeep_needs_the_item_in_the_players_inventory() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Repair), 100.0, 0.0);
    let turret = spawn_turret(&mut app, 20.0);

    for kind in [
        InteractKind::Repair,
        InteractKind::Recharge,
        InteractKind::Reload,
    ] {
        hold(&mut app, kind);
        frames(&mut app, 8);
        assert_eq!(app.world().get::<InteractProgress>(player).unwrap().0, 0);
    }

    assert_eq!(app.world().get::<Health>(turret).unwrap().current, 50.0);
    let state = app.world().get::<TurretState>(turret).unwrap();
    let battery = app.world().get::<Battery>(turret).unwrap();
    assert_eq!((battery.charge, state.ammo), (10.0, 0));
}

#[test]
fn reload_consumes_ammo_boxes_from_the_player_and_stops_at_the_cap() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Reload), 100.0, 0.0);
    let turret = spawn_turret(&mut app, 20.0);
    give(&mut app, player, ItemId::Ammo556, 8);

    frames(&mut app, 20);

    let state = app.world().get::<TurretState>(turret).unwrap();
    assert_eq!(state.ammo, TURRET_AMMO_MAX);
    assert_eq!(carried(&app, player, ItemId::Ammo556), 0);
}

#[test]
fn turret_reload_ignores_other_ammo_calibers() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Reload), 100.0, 0.0);
    let turret = spawn_turret(&mut app, 20.0);
    give(&mut app, player, ItemId::Ammo45Acp, 4);
    give(&mut app, player, ItemId::Ammo12Gauge, 4);

    frames(&mut app, 20);

    assert_eq!(app.world().get::<TurretState>(turret).unwrap().ammo, 0);
    assert_eq!(carried(&app, player, ItemId::Ammo45Acp), 4);
    assert_eq!(carried(&app, player, ItemId::Ammo12Gauge), 4);
}

#[test]
fn recharge_consumes_batteries_from_the_player_until_the_battery_is_full() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Recharge), 100.0, 0.0);
    let turret = spawn_turret(&mut app, 20.0);
    give(&mut app, player, ItemId::Battery, 5);

    frames(&mut app, 20);

    assert_eq!(app.world().get::<Battery>(turret).unwrap().charge, 100.0);
    assert_eq!(carried(&app, player, ItemId::Battery), 1);
}

#[test]
fn the_progress_bar_shows_while_working_and_clears_it_when_they_stop() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Repair), 100.0, 0.0);
    spawn_turret(&mut app, 20.0);
    give(&mut app, player, ItemId::MetalScrap, 5);

    frames(&mut app, 3);
    assert!(app.world().get::<InteractProgress>(player).unwrap().0 > 0);

    app.world_mut().get_mut::<InteractIntent>(player).unwrap().0 = None;
    frames(&mut app, 1);
    assert_eq!(app.world().get::<InteractProgress>(player).unwrap().0, 0);
}

#[test]
fn turrets_out_of_reach_are_left_alone() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Repair), 100.0, 0.0);
    give(&mut app, player, ItemId::MetalScrap, 5);
    let turret = spawn_turret(&mut app, INTERACT_RADIUS + 10.0);

    frames(&mut app, 6);

    assert_eq!(app.world().get::<Health>(turret).unwrap().current, 50.0);
    assert_eq!(carried(&app, player, ItemId::MetalScrap), 5);
}

#[test]
fn heal_prefers_an_injured_partner_over_self_healing() {
    let mut app = app_with_quarter_second_frames();
    let healer = spawn_player(&mut app, Some(InteractKind::Heal), 60.0, 0.0);
    let partner = spawn_player(&mut app, None, 30.0, 20.0);
    give(&mut app, healer, ItemId::Medkit, 2);

    frames(&mut app, 7);

    let healed = app.world().get::<Health>(partner).unwrap().current;
    assert!((healed - 60.0).abs() < 1e-3, "one 30% step, got {healed}");
    assert_eq!(app.world().get::<Health>(healer).unwrap().current, 60.0);
    assert_eq!(
        carried(&app, healer, ItemId::Medkit),
        1,
        "a heal step uses one medkit"
    );
}

#[test]
fn heal_without_a_partner_in_reach_heals_the_player_themselves() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Heal), 60.0, 0.0);
    spawn_player(&mut app, None, 30.0, INTERACT_RADIUS + 50.0);
    give(&mut app, player, ItemId::Medkit, 2);

    frames(&mut app, 7);

    let healed = app.world().get::<Health>(player).unwrap().current;
    assert!((healed - 90.0).abs() < 1e-3, "one 30% step, got {healed}");
    assert_eq!(carried(&app, player, ItemId::Medkit), 1);
}

#[test]
fn holding_heal_next_to_a_downed_partner_revives_them() {
    let mut app = app_with_quarter_second_frames();
    let healer = spawn_player(&mut app, Some(InteractKind::Heal), 100.0, 0.0);
    let downed = spawn_player(&mut app, None, 0.0, 20.0);
    app.world_mut().entity_mut(downed).insert(Dead);
    give(&mut app, healer, ItemId::Medkit, 3);

    frames(&mut app, 1);
    assert!(app.world().get::<Dead>(downed).is_some(), "not yet");
    // Virtual time caps each frame at 0.25s, so the 2s hold takes several frames.
    frames(&mut app, 12);

    assert!(app.world().get::<Dead>(downed).is_none());
    assert!((app.world().get::<Health>(downed).unwrap().current - 40.0).abs() < 1e-3);
    assert_eq!(
        carried(&app, healer, ItemId::Medkit),
        2,
        "the revive uses one medkit"
    );

    // Holding the key on after the revive keeps healing them.
    frames(&mut app, 6);
    let healed = app.world().get::<Health>(downed).unwrap().current;
    assert!((healed - 70.0).abs() < 1e-3, "one 30% step, got {healed}");
    assert_eq!(
        carried(&app, healer, ItemId::Medkit),
        1,
        "the first heal step uses another medkit"
    );
}

#[test]
fn healing_and_reviving_need_a_medkit() {
    let mut app = app_with_quarter_second_frames();
    let healer = spawn_player(&mut app, Some(InteractKind::Heal), 100.0, 0.0);
    let partner = spawn_player(&mut app, None, 30.0, 20.0);

    frames(&mut app, 10);

    assert_eq!(app.world().get::<Health>(partner).unwrap().current, 30.0);
    assert_eq!(app.world().get::<InteractProgress>(healer).unwrap().0, 0);

    app.world_mut().entity_mut(partner).insert(Dead);
    frames(&mut app, 10);

    assert!(app.world().get::<Dead>(partner).is_some());
    assert_eq!(app.world().get::<Health>(partner).unwrap().current, 30.0);
    assert_eq!(app.world().get::<InteractProgress>(healer).unwrap().0, 0);
}

#[test]
fn a_partial_heal_step_also_spends_a_medkit() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Heal), 90.0, 0.0);
    give(&mut app, player, ItemId::Medkit, 2);

    frames(&mut app, 4);

    assert!((app.world().get::<Health>(player).unwrap().current - 100.0).abs() < 1e-3);
    assert_eq!(carried(&app, player, ItemId::Medkit), 1);
}

#[test]
fn cancelling_a_heal_before_its_step_finishes_keeps_the_medkit() {
    let mut app = app_with_quarter_second_frames();
    let player = spawn_player(&mut app, Some(InteractKind::Heal), 60.0, 0.0);
    give(&mut app, player, ItemId::Medkit, 1);

    frames(&mut app, 1);
    app.world_mut().get_mut::<InteractIntent>(player).unwrap().0 = None;
    frames(&mut app, 1);

    assert_eq!(app.world().get::<Health>(player).unwrap().current, 60.0);
    assert_eq!(carried(&app, player, ItemId::Medkit), 1);
    assert_eq!(app.world().get::<InteractProgress>(player).unwrap().0, 0);
}

#[test]
fn prompts_list_the_keys_that_work_and_what_is_missing() {
    let defs = ItemDefs::default();
    let hurt = Health {
        current: 1.0,
        max: 10.0,
    };
    let mut carried = Inventory::default();
    let full_battery = Battery::default();
    let full_state = TurretState {
        ammo: TURRET_AMMO_MAX,
        head_angle: 0.0,
    };
    let empty_state = TurretState {
        ammo: 0,
        head_angle: 0.0,
    };

    // Minden rendben: nincs mit felajánlani.
    assert_eq!(
        turret_prompt(&Health::new(10.0), &full_battery, &full_state, &carried),
        ""
    );
    // Sérült turret és üres lőszer, de a játékosnál nincs semmi: a hiányzó tárgyakat írja ki.
    assert_eq!(
        turret_prompt(&hurt, &full_battery, &empty_state, &carried),
        "NEED SCRAP / 5.56 AMMO"
    );

    carried.try_add(ItemStack::new(ItemId::MetalScrap, 2), &defs);
    carried.try_add(ItemStack::new(ItemId::Ammo556, 1), &defs);
    assert_eq!(
        turret_prompt(&hurt, &full_battery, &empty_state, &carried),
        "HOLD [E] REPAIR   [C] 5.56"
    );
    assert_eq!(partner_prompt(true, true), "HOLD [H] REVIVE");
    assert_eq!(partner_prompt(false, true), "HOLD [H] HEAL");
    assert_eq!(partner_prompt(true, false), "NEED MEDKIT");
    assert_eq!(partner_prompt(false, false), "NEED MEDKIT");
}
