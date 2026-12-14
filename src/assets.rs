use bevy::prelude::*;

#[derive(Resource, Clone)]
pub struct GameAssets {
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
                    crate::player::PLAYER_ATLAS_COLUMNS as u32,
                    crate::player::PLAYER_ATLAS_ROWS as u32,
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
            muzzle_flash: load("sprites/muzzle_flash.png"),
            casing: load("sprites/casing.png"),
            dust_puff: load("sprites/dust_puff.png"),
            spark: load("sprites/spark.png"),
            shadow_small: load("sprites/shadow_small.png"),
            blood_splat: load("sprites/blood_splat.png"),
            crosshair: load("sprites/crosshair.png"),
            hit_marker: load("sprites/hit_marker.png"),

            ui_panel: load("sprites/ui_panel.png"),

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
