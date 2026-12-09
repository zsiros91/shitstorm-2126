//! Grey bar above a player's head that fills while they hold an interaction.
//!
//! The bar is a child of the player, so it follows them for free. The host computes
//! the progress and replicates it, so both screens see the same bar on either player.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::InteractProgress;
use crate::arena::Z_BRIGHT;
use crate::player::Player;
use crate::states::GameState;

const WIDTH: f32 = 26.0;
const HEIGHT: f32 = 3.0;
const OFFSET_Y: f32 = 33.0;
const BACKDROP_COLOR: Color = Color::srgba(0.03, 0.04, 0.05, 0.85);
const FILL_COLOR: Color = Color::srgb(0.78, 0.8, 0.84);

#[derive(Component)]
struct ProgressBarBackdrop;

#[derive(Component)]
struct ProgressBarFill;

pub(super) struct ProgressBarPlugin;

impl Plugin for ProgressBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (attach_progress_bars, update_progress_bars)
                .chain()
                .run_if(in_state(GameState::Playing)),
        );
    }
}

fn attach_progress_bars(mut commands: Commands, players: Query<Entity, Added<Player>>) {
    for player in &players {
        commands.entity(player).with_children(|parent| {
            parent
                .spawn((
                    Sprite::from_color(BACKDROP_COLOR, Vec2::new(WIDTH + 4.0, HEIGHT + 3.0)),
                    Transform::from_xyz(0.0, OFFSET_Y, Z_BRIGHT + 5.0),
                    Visibility::Hidden,
                    ProgressBarBackdrop,
                ))
                .with_child((
                    Sprite::from_color(FILL_COLOR, Vec2::new(0.0, HEIGHT)),
                    Anchor::CENTER_LEFT,
                    Transform::from_xyz(-WIDTH * 0.5, 0.0, 0.5),
                    ProgressBarFill,
                ));
        });
    }
}

fn update_progress_bars(
    players: Query<(&InteractProgress, &Children), Changed<InteractProgress>>,
    mut backdrops: Query<(&mut Visibility, &Children), With<ProgressBarBackdrop>>,
    mut fills: Query<&mut Sprite, With<ProgressBarFill>>,
) {
    for (progress, children) in &players {
        for child in children {
            let Ok((mut visibility, bar_children)) = backdrops.get_mut(*child) else {
                continue;
            };
            visibility.set_if_neq(if progress.0 == 0 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
            for bar_child in bar_children {
                if let Ok(mut sprite) = fills.get_mut(*bar_child) {
                    sprite.custom_size = Some(Vec2::new(
                        WIDTH * f32::from(progress.0.min(100)) / 100.0,
                        HEIGHT,
                    ));
                }
            }
        }
    }
}
