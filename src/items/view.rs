//! A földön heverő tárgyak megjelenítése: sprite, árnyék és kis lebegés.
//!
//! A gyökér entity csak a `GroundItem` + `Transform` (ezek replikálódnak), a látvány
//! gyerek entityken él. Így a lebegés nem generál hálózati forgalmat, és ugyanaz a
//! kód működik hoston és vendégen.

use bevy::prelude::*;

use super::{GroundItem, GroundWeapon, ItemIcons};
use crate::assets::GameAssets;
use crate::states::GameState;

/// A tárgyak a talaj fölött, de a szereplők alatt rajzolódnak (azok z-je 2 fölött van).
pub(crate) const ITEM_Z: f32 = 1.0;
pub(crate) const ITEM_SIZE: f32 = 16.0;
/// A sprite középpontja ennyivel van a földi pont (az árnyék közepe) fölött.
const HOVER_BASE: f32 = 7.0;
const BOB_AMPLITUDE: f32 = 1.5;
const BOB_SPEED: f32 = 2.5;

/// A tárgy gyökerén: a sprite-ot hordozó gyerek entity.
#[derive(Component)]
pub(crate) struct ItemViewRef(pub Entity);

#[derive(Component)]
pub(super) struct ItemBob {
    phase: f32,
    /// A sprite középpontjának nyugalmi magassága a földi pont fölött.
    base: f32,
}

/// Entity-nként eltérő fázis, hogy ne együtt lebegjen minden tárgy.
fn bob_for(entity: Entity, base: f32) -> ItemBob {
    ItemBob {
        phase: (entity.to_bits() % 64) as f32 * 0.4,
        base,
    }
}

/// Árnyék és a gyökér kiegészítése; a látvány a `view` gyerek entity.
fn finish_view(
    commands: &mut Commands,
    assets: &GameAssets,
    entity: Entity,
    view: Entity,
    shadow: Vec2,
) {
    commands.spawn((
        ChildOf(entity),
        Sprite {
            image: assets.shadow_small.clone(),
            custom_size: Some(shadow),
            color: Color::srgba(1.0, 1.0, 1.0, 0.65),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, -0.01),
    ));
    commands.entity(entity).insert((
        ItemViewRef(view),
        Visibility::default(),
        DespawnOnExit(GameState::Playing),
    ));
}

pub(super) fn attach_item_views(
    mut commands: Commands,
    assets: Res<GameAssets>,
    icons: Res<ItemIcons>,
    items: Query<(Entity, &GroundItem), Without<ItemViewRef>>,
) {
    for (entity, item) in &items {
        let Some(icon) = icons.get(item.stack.id) else {
            continue;
        };
        let view = commands
            .spawn((
                ChildOf(entity),
                Sprite {
                    image: icon,
                    custom_size: Some(Vec2::splat(ITEM_SIZE)),
                    ..default()
                },
                Transform::from_xyz(0.0, HOVER_BASE, 0.01),
                bob_for(entity, HOVER_BASE),
            ))
            .id();
        finish_view(&mut commands, &assets, entity, view, Vec2::new(14.0, 7.0));
    }
}

/// A fegyver a saját (natív) méretében fekszik a földön, hogy messziről felismerhető legyen.
pub(super) fn attach_weapon_views(
    mut commands: Commands,
    assets: Res<GameAssets>,
    weapons: Query<(Entity, &GroundWeapon), Without<ItemViewRef>>,
) {
    for (entity, ground) in &weapons {
        let kind = ground.weapon.kind;
        let size = kind.sprite_size();
        let base = (size.y * 0.5 - 1.0).round();
        let view = commands
            .spawn((
                ChildOf(entity),
                Sprite {
                    image: kind.image(&assets),
                    custom_size: Some(size),
                    ..default()
                },
                Transform::from_xyz(0.0, base, 0.01),
                bob_for(entity, base),
            ))
            .id();
        finish_view(&mut commands, &assets, entity, view, Vec2::new(22.0, 8.0));
    }
}

/// A lebegés egész world unitra kerekített, így a pixel art nem "csúszik" el pixel alatt.
pub(super) fn bob_items(time: Res<Time>, mut views: Query<(&mut Transform, &ItemBob)>) {
    let t = time.elapsed_secs();
    for (mut transform, bob) in &mut views {
        let offset = ((t * BOB_SPEED + bob.phase).sin() * BOB_AMPLITUDE).round();
        let y = bob.base + offset;
        if transform.translation.y != y {
            transform.translation.y = y;
        }
    }
}
