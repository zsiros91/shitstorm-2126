use super::{HealthBar, HealthBarPlugin, should_show_health_bar, spawn_health_bar};
use crate::combat::Health;
use crate::player::Player;
use bevy::prelude::*;

#[test]
fn health_bar_plugin_initializes_without_query_conflicts() {
    let mut app = App::new();
    app.add_plugins(HealthBarPlugin)
        .init_resource::<Time>()
        .init_resource::<crate::session::SessionState>();
    app.world_mut()
        .spawn((Transform::default(), Player, Health::new(100.0)));

    app.update();
}

#[test]
fn health_bars_spawn_at_the_owner_position() {
    let mut app = App::new();
    let owner = app
        .world_mut()
        .spawn((Transform::default(), Health::new(100.0)))
        .id();
    let owner_position = Vec2::new(120.0, -70.0);

    app.add_systems(Startup, move |mut commands: Commands| {
        spawn_health_bar(&mut commands, owner, owner_position, 26.0, 25.0, true);
    });
    app.update();

    let world = app.world_mut();
    let mut query = world.query::<(&HealthBar, &Transform)>();
    let positions: Vec<_> = query
        .iter(world)
        .map(|(_, transform)| transform.translation.xy())
        .collect();

    assert_eq!(positions.len(), 2);
    assert!(
        positions
            .iter()
            .all(|position| *position == Vec2::new(120.0, -45.0))
    );
}

#[test]
fn hostile_health_bar_shows_when_damaged_or_nearby() {
    assert!(!should_show_health_bar(
        true,
        &Health::new(100.0),
        Some(250.0)
    ));
    assert!(should_show_health_bar(
        true,
        &Health {
            current: 99.0,
            max: 100.0,
        },
        Some(250.0)
    ));
    assert!(should_show_health_bar(
        true,
        &Health::new(100.0),
        Some(220.0)
    ));
}

#[test]
fn friendly_health_bars_remain_visible() {
    assert!(should_show_health_bar(
        false,
        &Health::new(100.0),
        Some(500.0)
    ));
}

#[test]
fn a_bar_flashes_when_it_grows_and_not_when_it_shrinks() {
    let original = Color::srgb(0.25, 0.9, 0.4);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_systems(Update, super::flash_growing_bars);
    let bar = app
        .world_mut()
        .spawn((
            Sprite::from_color(original, Vec2::new(10.0, 3.0)),
            super::BarFlash::default(),
        ))
        .id();
    app.update();

    app.world_mut().get_mut::<Sprite>(bar).unwrap().custom_size = Some(Vec2::new(8.0, 3.0));
    app.update();
    assert_eq!(app.world().get::<Sprite>(bar).unwrap().color, original);

    app.world_mut().get_mut::<Sprite>(bar).unwrap().custom_size = Some(Vec2::new(20.0, 3.0));
    app.update();
    assert_ne!(app.world().get::<Sprite>(bar).unwrap().color, original);
}
