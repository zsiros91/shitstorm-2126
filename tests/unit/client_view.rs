use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::{fly_projectiles, launch_projectiles};
use crate::combat::{ProjectileLaunch, Velocity};

#[test]
fn replicated_projectiles_are_launched_and_then_fly_on_their_own() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .add_systems(Update, (launch_projectiles, fly_projectiles).chain());
    let launch = ProjectileLaunch {
        position: Vec3::new(5.0, 6.0, 150.0),
        angle: 0.25,
        velocity: Vec2::new(200.0, -100.0),
    };
    let projectile = app.world_mut().spawn(launch).id();

    app.update();
    let start = app
        .world()
        .get::<Transform>(projectile)
        .unwrap()
        .translation;
    assert_eq!(
        start, launch.position,
        "starts exactly where the host spawned it"
    );
    assert_eq!(
        app.world().get::<Velocity>(projectile).unwrap().0,
        launch.velocity
    );

    app.update();
    app.update();
    let moved = app
        .world()
        .get::<Transform>(projectile)
        .unwrap()
        .translation;
    assert!(
        moved.x > start.x && moved.y < start.y,
        "keeps flying along its velocity"
    );
    assert_eq!(moved.z, start.z);
}
