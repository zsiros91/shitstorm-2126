use super::{BlastAnimation, ScreenShake, apply_blast_detonations};
use crate::combat::BlastDetonated;
use bevy::prelude::*;

#[test]
fn screen_shake_contributions_combine_without_linear_spikes() {
    let mut shake = ScreenShake::default();
    shake.add(0.3);
    shake.add(0.4);
    assert!((shake.trauma - 0.5).abs() < f32::EPSILON);

    shake.add(2.0);
    assert_eq!(shake.trauma, 1.0);
}

#[test]
fn blast_animation_uses_manifest_flight_and_explosion_rows() {
    let mut animation = BlastAnimation::default();
    assert_eq!(animation.atlas_index(), 0);

    assert!(!animation.advance(BlastAnimation::FRAME_STEP));
    assert_eq!(animation.atlas_index(), 1);
    assert!(!animation.advance(BlastAnimation::FRAME_STEP));
    assert_eq!(animation.atlas_index(), 4);

    animation.explode();
    assert_eq!(animation.atlas_index(), 8);
    for expected_frame in 9..=11 {
        assert!(!animation.advance(BlastAnimation::FRAME_STEP));
        assert_eq!(animation.atlas_index(), expected_frame);
    }
    assert!(animation.advance(BlastAnimation::FRAME_STEP));
}

#[test]
fn blast_detonation_message_starts_animation_at_impact_position() {
    let mut app = App::new();
    app.add_message::<BlastDetonated>()
        .add_systems(Update, apply_blast_detonations);

    let entity = app
        .world_mut()
        .spawn((BlastAnimation::default(), Transform::default()))
        .id();
    let position = Vec2::new(12.0, -4.0);
    app.world_mut()
        .write_message(BlastDetonated { entity, position });
    app.update();

    let animation = app.world().get::<BlastAnimation>(entity).unwrap();
    assert_eq!(animation.atlas_index(), 8);
    assert_eq!(
        app.world()
            .get::<Transform>(entity)
            .unwrap()
            .translation
            .xy(),
        position
    );
}
