use bevy::asset::AssetPlugin;
use bevy::prelude::*;

use super::{GroundDecal, Tile, group_ground_sprites_by_texture, y_sort};

#[test]
fn lower_world_y_sorts_in_front() {
    assert!(y_sort(-10.0) > y_sort(10.0));
}

#[test]
fn ground_sprites_are_layered_per_texture_so_they_batch_together() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .add_systems(Update, group_ground_sprites_by_texture);
    let (grass, rock) = {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        (images.add(Image::default()), images.add(Image::default()))
    };
    let spawn = |app: &mut App, image: &Handle<Image>, z: f32, decal: bool| {
        let sprite = Sprite::from_image(image.clone());
        let transform = Transform::from_xyz(0.0, 0.0, z);
        if decal {
            app.world_mut().spawn((sprite, transform, GroundDecal)).id()
        } else {
            app.world_mut().spawn((sprite, transform, Tile)).id()
        }
    };
    // Interleaved, as they are when the map is laid out tile by tile.
    let tiles = [
        spawn(&mut app, &grass, 0.0, false),
        spawn(&mut app, &rock, 0.0, false),
        spawn(&mut app, &grass, 0.0, false),
        spawn(&mut app, &rock, 0.0, false),
    ];
    let decal = spawn(&mut app, &grass, 0.5, true);

    app.update();

    let z = |entity: Entity| app.world().get::<Transform>(entity).unwrap().translation.z;
    assert_eq!(z(tiles[0]), z(tiles[2]));
    assert_eq!(z(tiles[1]), z(tiles[3]));
    assert_ne!(z(tiles[0]), z(tiles[1]));
    assert!(
        z(tiles[0]) < 0.01 && z(tiles[1]) < 0.01,
        "stays far below decals"
    );
    assert!((z(decal) - 0.5).abs() < 0.01, "decals stay on their layer");
}
