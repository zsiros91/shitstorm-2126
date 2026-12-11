//! A legközelebbi tárgy kiemelése: 1 pixeles outline és egy felvételi prompt.
//!
//! Outline: a meglévő sziluett-shadert használja (`interaction::outline`), amely a
//! sprite átlátszó határát követi. Indok: a "nyolc eltolt fehér gyerek sprite"
//! megoldás a sprite színével szorozna (egy piros ikonból nem lesz fehér körvonal),
//! a shader viszont tetszőleges ikonnal működik, és egyszerre csak egy quad él.
//! A quad csak akkor jön létre / törlődik, amikor a `NearestPickup` változik.
//!
//! Prompt: ugyanaz a felirat-stílus, mint a turretek feletti (`ui_theme`), a tárgy alatt.

use bevy::prelude::*;

use super::NearestPickup;
use crate::arena::Z_BRIGHT;
use crate::assets::GameAssets;
use crate::camera::OffscreenRenderCamera;
use crate::interaction::outline::{OutlineMaterial, OutlineQuadMesh};
use crate::inventory::{Inventory, WEAPON_SLOTS};
use crate::items::{GroundItem, GroundWeapon, ItemDefs, ItemViewRef};
use crate::player::PlayerOwner;
use crate::session::SessionState;
use crate::states::{GameSet, GameState};
use crate::ui_theme::{place_world_prompt, world_prompt_root, world_prompt_text};
use crate::weapon::WeaponKind;

/// Pontosan 1 pixel art pixel (1 world unit = 1 sprite texel).
const OUTLINE_THICKNESS: f32 = 1.0;
/// Világos sárga, hogy elváljon a turret outline-jának szürkésfehérjétől.
const OUTLINE_COLOR: Color = Color::srgb(1.0, 0.95, 0.55);

/// A prompt ennyivel van a tárgy földi pontja alatt (world unit), az árnyék alatt.
const PROMPT_OFFSET_BELOW: f32 = 14.0;

#[derive(Resource, Default)]
struct OutlineState {
    target: Option<Entity>,
    quad: Option<Entity>,
}

#[derive(Component)]
struct PickupPrompt;

#[derive(Component)]
struct PickupPromptText;

pub(super) struct HighlightPlugin;

impl Plugin for HighlightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OutlineState>()
            .add_systems(OnEnter(GameState::Playing), spawn_prompt)
            .add_systems(
                Update,
                (sync_outline, update_prompt)
                    .in_set(GameSet::Ui)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), reset_outline);
    }
}

fn reset_outline(mut state: ResMut<OutlineState>) {
    *state = OutlineState::default();
}

fn sync_outline(
    mut commands: Commands,
    nearest: Res<NearestPickup>,
    mesh: Res<OutlineQuadMesh>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    mut materials: ResMut<Assets<OutlineMaterial>>,
    mut state: ResMut<OutlineState>,
    views: Query<&ItemViewRef>,
    sprites: Query<&Sprite>,
) {
    let wanted = nearest.0;
    if state.target == wanted {
        return;
    }
    if let Some(quad) = state.quad.take() {
        commands.entity(quad).try_despawn();
    }
    state.target = None;

    let Some(item) = wanted else {
        return;
    };
    // Ha a látvány még nem készült el, a következő frame újra próbálkozik.
    let Ok(view) = views.get(item) else {
        return;
    };
    let Ok(sprite) = sprites.get(view.0) else {
        return;
    };
    let Some(material) = OutlineMaterial::of(sprite, &layouts, OUTLINE_THICKNESS, OUTLINE_COLOR)
    else {
        return;
    };

    let size = material.quad_size();
    let quad = commands
        .spawn((
            ChildOf(view.0),
            Mesh2d(mesh.0.clone()),
            MeshMaterial2d(materials.add(material)),
            // A világos réteg (Z_BRIGHT) az éjszakai overlay fölött van, így az outline éles marad.
            Transform::from_xyz(0.0, 0.0, Z_BRIGHT).with_scale(size.extend(1.0)),
        ))
        .id();
    state.target = wanted;
    state.quad = Some(quad);
}

fn spawn_prompt(mut commands: Commands, assets: Res<GameAssets>) {
    commands
        .spawn((world_prompt_root(), PickupPrompt))
        .with_child((world_prompt_text(&assets), PickupPromptText));
}

/// A felirat szövege: "PRESS [Q] PICK UP MEDKIT x2" (a darabszám csak 1 fölött).
pub(super) fn pickup_label(name: &str, count: u32) -> String {
    if count > 1 {
        format!("PRESS [Q] PICK UP {} x{count}", name.to_uppercase())
    } else {
        format!("PRESS [Q] PICK UP {}", name.to_uppercase())
    }
}

/// Fegyvernél: ha a két fegyverslot tele van, a kézben lévő cserélődik — ezt mondja ki.
pub(super) fn weapon_pickup_label(picked: WeaponKind, swapped_out: Option<WeaponKind>) -> String {
    match swapped_out {
        Some(old) => format!(
            "PRESS [Q] SWAP {} FOR {}",
            old.name().to_uppercase(),
            picked.name().to_uppercase()
        ),
        None => format!("PRESS [Q] PICK UP {}", picked.name().to_uppercase()),
    }
}

/// A prompt a kiemelt tárgy alatt; csak a `NearestPickup` tárgyánál látszik.
fn update_prompt(
    nearest: Res<NearestPickup>,
    defs: Res<ItemDefs>,
    session: Res<SessionState>,
    camera: Single<(&Camera, &GlobalTransform), Without<OffscreenRenderCamera>>,
    items: Query<(&GlobalTransform, Option<&GroundItem>, Option<&GroundWeapon>)>,
    players: Query<(&PlayerOwner, &Inventory)>,
    mut prompt: Single<(&mut Node, &mut Visibility), With<PickupPrompt>>,
    mut text: Single<&mut Text, With<PickupPromptText>>,
) {
    let (camera, camera_transform) = *camera;
    let inventory = players
        .iter()
        .find(|(owner, _)| owner.0 == session.local_slot)
        .map(|(_, inventory)| inventory);
    let target = nearest.0.and_then(|entity| {
        let (transform, item, weapon) = items.get(entity).ok()?;
        let label = match (item, weapon) {
            (Some(item), _) => pickup_label(defs.get(item.stack.id)?.name, item.stack.count),
            (None, Some(ground)) => {
                let swapped_out = inventory
                    .filter(|inventory| inventory.weapon_count() >= WEAPON_SLOTS)
                    .and_then(Inventory::active)
                    .map(|item| item.kind);
                weapon_pickup_label(ground.weapon.kind, swapped_out)
            }
            (None, None) => return None,
        };
        let screen = camera
            .world_to_viewport(
                camera_transform,
                transform.translation() - Vec3::Y * PROMPT_OFFSET_BELOW,
            )
            .ok()?;
        Some((screen, label))
    });

    let (node, visibility) = &mut *prompt;
    place_world_prompt(node, visibility, &mut text, target);
}
