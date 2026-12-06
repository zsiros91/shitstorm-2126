use bevy::prelude::*;

#[derive(Resource, Clone)]
pub struct GameAssets {
    // terrain ----------------------------------------------------------
    pub tiles_sand: [Handle<Image>; 3],
    pub tiles_dirt: [Handle<Image>; 3],
    pub tiles_gravel: [Handle<Image>; 2],
    pub tiles_drygrass: [Handle<Image>; 2],
    pub tiles_asphalt: [Handle<Image>; 3],
    pub road_double_h: Handle<Image>,
    pub road_double_v: Handle<Image>,
    pub road_cross_h: Handle<Image>,
    pub road_cross_v: Handle<Image>,
    pub tiles_sidewalk: [Handle<Image>; 2],
    pub tiles_checker: [Handle<Image>; 2],
    pub tiles_wood: [Handle<Image>; 2],
    pub tiles_concrete: [Handle<Image>; 2],

    // walls ------------------------------------------------------------
    pub walls_brick: [Handle<Image>; 2],
    pub walls_brick_broken: [Handle<Image>; 2],
    pub walls_concrete: [Handle<Image>; 2],
    pub wall_concrete_broken: Handle<Image>,
    pub walls_metal: [Handle<Image>; 2],

    // decals -----------------------------------------------------------
    pub decal_leaf: [Handle<Image>; 2],
    pub decal_grass: [Handle<Image>; 2],
    pub decal_oil: Handle<Image>,
    pub decal_blood: [Handle<Image>; 2],
    pub decal_rubble: [Handle<Image>; 2],

    // props ------------------------------------------------------------
    pub turret: Handle<Image>,
    pub turret_head: Handle<Image>,

    // characters -------------------------------------------------------
    pub player_body_sheet: Handle<Image>,
    pub player_body_atlas: Handle<TextureAtlasLayout>,
    pub rifle_auto_g36: Handle<Image>,
    pub rifle_auto_aa12: Handle<Image>,
    pub smg_kriss_vector: Handle<Image>,
    pub floating_monster_body_sheet: Handle<Image>,
    pub floating_monster_body_atlas: Handle<TextureAtlasLayout>,
    pub blast_sprite_sheet: Handle<Image>,
    pub blast_sprite_atlas: Handle<TextureAtlasLayout>,
    pub monster_body_sheet: Handle<Image>,
    pub monster_body_atlas: Handle<TextureAtlasLayout>,

    // fx ---------------------------------------------------------------
    pub bullet: Handle<Image>,
    pub tracer: Handle<Image>,
    pub muzzle_flash: Handle<Image>,
    pub casing: Handle<Image>,
    pub dust_puff: Handle<Image>,
    pub spark: Handle<Image>,
    pub shadow_small: Handle<Image>,
    pub blood_splat: Handle<Image>,
    pub crosshair: Handle<Image>,
    pub hit_marker: Handle<Image>,

    // hud --------------------------------------------------------------
    pub ui_panel: Handle<Image>,
    pub ui_slot: Handle<Image>,
    pub ui_slot_hover: Handle<Image>,
    pub icon_health: Handle<Image>,
    pub icon_stamina: Handle<Image>,
    pub icon_ammo: Handle<Image>,
    pub portrait: Handle<Image>,

    pub font: Handle<Font>,
    pub font_bold: Handle<Font>,
}

impl FromWorld for GameAssets {
    fn from_world(world: &mut World) -> Self {
        let player_body_atlas =
            world
                .resource_mut::<Assets<TextureAtlasLayout>>()
                .add(TextureAtlasLayout::from_grid(
                    UVec2::splat(32),
                    4,
                    2,
                    None,
                    None,
                ));
        let monster_body_atlas =
            world
                .resource_mut::<Assets<TextureAtlasLayout>>()
                .add(TextureAtlasLayout::from_grid(
                    UVec2::splat(32),
                    14,
                    3,
                    None,
                    None,
                ));
        let floating_monster_body_atlas =
            world
                .resource_mut::<Assets<TextureAtlasLayout>>()
                .add(TextureAtlasLayout::from_grid(
                    UVec2::splat(32),
                    6,
                    3,
                    None,
                    None,
                ));
        let blast_sprite_atlas =
            world
                .resource_mut::<Assets<TextureAtlasLayout>>()
                .add(TextureAtlasLayout::from_grid(
                    UVec2::splat(12),
                    4,
                    3,
                    None,
                    None,
                ));
        let assets = world.resource::<AssetServer>();
        let load = |path: &'static str| assets.load::<Image>(path);
        Self {
            tiles_sand: [
                load("sprites/tile_sand_1.png"),
                load("sprites/tile_sand_2.png"),
                load("sprites/tile_sand_3.png"),
            ],
            tiles_dirt: [
                load("sprites/tile_dirt_1.png"),
                load("sprites/tile_dirt_2.png"),
                load("sprites/tile_dirt_3.png"),
            ],
            tiles_gravel: [
                load("sprites/tile_gravel_1.png"),
                load("sprites/tile_gravel_2.png"),
            ],
            tiles_drygrass: [
                load("sprites/tile_drygrass_1.png"),
                load("sprites/tile_drygrass_2.png"),
            ],
            tiles_asphalt: [
                load("sprites/tile_asphalt_1.png"),
                load("sprites/tile_asphalt_2.png"),
                load("sprites/tile_asphalt_3.png"),
            ],
            road_double_h: load("sprites/tile_road_double_h.png"),
            road_double_v: load("sprites/tile_road_double_v.png"),
            road_cross_h: load("sprites/tile_road_cross_h.png"),
            road_cross_v: load("sprites/tile_road_cross_v.png"),
            tiles_sidewalk: [
                load("sprites/tile_sidewalk_1.png"),
                load("sprites/tile_sidewalk_2.png"),
            ],
            tiles_checker: [
                load("sprites/tile_checker_1.png"),
                load("sprites/tile_checker_2.png"),
            ],
            tiles_wood: [
                load("sprites/tile_wood_1.png"),
                load("sprites/tile_wood_2.png"),
            ],
            tiles_concrete: [
                load("sprites/tile_concrete_1.png"),
                load("sprites/tile_concrete_2.png"),
            ],

            walls_brick: [
                load("sprites/wall_brick_1.png"),
                load("sprites/wall_brick_2.png"),
            ],
            walls_brick_broken: [
                load("sprites/wall_brick_broken_1.png"),
                load("sprites/wall_brick_broken_2.png"),
            ],
            walls_concrete: [
                load("sprites/wall_concrete_1.png"),
                load("sprites/wall_concrete_2.png"),
            ],
            wall_concrete_broken: load("sprites/wall_concrete_broken.png"),
            walls_metal: [
                load("sprites/wall_metal_1.png"),
                load("sprites/wall_metal_2.png"),
            ],

            decal_leaf: [
                load("sprites/decal_leaf_1.png"),
                load("sprites/decal_leaf_2.png"),
            ],
            decal_grass: [
                load("sprites/decal_grass_1.png"),
                load("sprites/decal_grass_2.png"),
            ],
            decal_oil: load("sprites/decal_oil.png"),
            decal_blood: [
                load("sprites/decal_blood_1.png"),
                load("sprites/decal_blood_2.png"),
            ],
            decal_rubble: [
                load("sprites/decal_rubble_1.png"),
                load("sprites/decal_rubble_2.png"),
            ],

            turret: load("sprites/turret.png"),
            turret_head: load("sprites/turret_head.png"),

            player_body_sheet: load("sprites/player_body_sprite_sheet.png"),
            player_body_atlas,
            rifle_auto_g36: load("sprites/rifle_auto_g36.png"),
            rifle_auto_aa12: load("sprites/rifle_auto_aa12.png"),
            smg_kriss_vector: load("sprites/smg_kriss_vector.png"),
            floating_monster_body_sheet: load("sprites/monster_floating_body_sprite_sheet.png"),
            floating_monster_body_atlas,
            blast_sprite_sheet: load("sprites/blast_sprite_sheet.png"),
            blast_sprite_atlas,
            monster_body_sheet: load("sprites/monster_body_sprite_sheet.png"),
            monster_body_atlas,

            bullet: load("sprites/bullet.png"),
            tracer: load("sprites/tracer.png"),
            muzzle_flash: load("sprites/muzzle_flash.png"),
            casing: load("sprites/casing.png"),
            dust_puff: load("sprites/dust_puff.png"),
            spark: load("sprites/spark.png"),
            shadow_small: load("sprites/shadow_small.png"),
            blood_splat: load("sprites/blood_splat.png"),
            crosshair: load("sprites/crosshair.png"),
            hit_marker: load("sprites/hit_marker.png"),

            ui_panel: load("sprites/ui_panel.png"),
            ui_slot: load("sprites/ui_slot.png"),
            ui_slot_hover: load("sprites/ui_slot_hover.png"),
            icon_health: load("sprites/icon_health.png"),
            icon_stamina: load("sprites/icon_stamina.png"),
            icon_ammo: load("sprites/icon_ammo.png"),
            portrait: load("sprites/portrait.png"),

            font: assets.load::<Font>("fonts/Silkscreen-Regular.ttf"),
            font_bold: assets.load::<Font>("fonts/Silkscreen-Bold.ttf"),
        }
    }
}

pub struct GameAssetsPlugin;

impl Plugin for GameAssetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameAssets>();
    }
}
