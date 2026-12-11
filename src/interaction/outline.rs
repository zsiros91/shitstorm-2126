//! 2px off-white outline for the interaction target.
//!
//! Only one outline quad exists at a time, parented to the focused sprite, and it is
//! removed the moment the focus is lost. Nothing is drawn or updated otherwise.

use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

use super::InteractionFocus;
use crate::arena::Z_BRIGHT;
use crate::states::{GameSet, GameState};

const SHADER_PATH: &str = "shaders/sprite_outline.wgsl";
/// Outline thickness in world units. One world unit is one sprite pixel.
const OUTLINE_THICKNESS: f32 = 1.0;
/// `#E0E0E0`
const OUTLINE_COLOR: Color = Color::srgb(224.0 / 255.0, 224.0 / 255.0, 224.0 / 255.0);

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, PartialEq)]
pub(crate) struct OutlineMaterial {
    #[uniform(0)]
    frame_uv: Vec4,
    #[uniform(1)]
    size_thickness: Vec4,
    #[uniform(2)]
    flip: Vec4,
    #[uniform(3)]
    color: LinearRgba,
    #[texture(4)]
    #[sampler(5)]
    image: Handle<Image>,
}

impl Material2d for OutlineMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER_PATH.into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

impl OutlineMaterial {
    /// Describes what `sprite` currently shows, or `None` if it has no fixed size yet.
    /// `thickness` is in world units (one unit is one sprite pixel).
    pub(crate) fn of(
        sprite: &Sprite,
        layouts: &Assets<TextureAtlasLayout>,
        thickness: f32,
        color: Color,
    ) -> Option<Self> {
        let size = sprite.custom_size?;
        let frame_uv = match &sprite.texture_atlas {
            Some(atlas) => {
                let layout = layouts.get(&atlas.layout)?;
                atlas_uv_rect(*layout.textures.get(atlas.index)?, layout.size)
            }
            None => Vec4::new(0.0, 0.0, 1.0, 1.0),
        };
        Some(Self {
            frame_uv,
            size_thickness: Vec4::new(size.x, size.y, thickness, 0.0),
            flip: Vec4::new(f32::from(sprite.flip_x), f32::from(sprite.flip_y), 0.0, 0.0),
            color: color.into(),
            image: sprite.image.clone(),
        })
    }

    /// The quad has to be larger than the sprite so the outline has room around it.
    pub(crate) fn quad_size(&self) -> Vec2 {
        self.size_thickness.truncate().truncate() + Vec2::splat(2.0 * self.size_thickness.z)
    }
}

/// UV origin and size of an atlas frame inside its sheet.
fn atlas_uv_rect(frame: URect, sheet: UVec2) -> Vec4 {
    let sheet = sheet.as_vec2();
    let min = frame.min.as_vec2() / sheet;
    let size = frame.size().as_vec2() / sheet;
    Vec4::new(min.x, min.y, size.x, size.y)
}

#[derive(Component)]
struct OutlineQuad;

/// Shared unit quad that every outline stretches to its own size.
#[derive(Resource)]
pub(crate) struct OutlineQuadMesh(pub(crate) Handle<Mesh>);

/// The entity currently outlined and the quad that draws it.
#[derive(Resource, Default)]
struct OutlineView {
    target: Option<Entity>,
    quad: Option<Entity>,
    material: Handle<OutlineMaterial>,
}

pub(super) struct OutlinePlugin;

impl Plugin for OutlinePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<OutlineMaterial>::default())
            .init_resource::<OutlineView>()
            .add_systems(Startup, create_quad_mesh)
            .add_systems(
                Update,
                sync_outline
                    .in_set(GameSet::Effects)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), reset_outline);
    }
}

fn create_quad_mesh(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(OutlineQuadMesh(meshes.add(Rectangle::default())));
}

fn reset_outline(mut view: ResMut<OutlineView>) {
    *view = OutlineView::default();
}

fn sync_outline(
    mut commands: Commands,
    focus: Res<InteractionFocus>,
    mesh: Res<OutlineQuadMesh>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    mut materials: ResMut<Assets<OutlineMaterial>>,
    mut view: ResMut<OutlineView>,
    targets: Query<(&Sprite, &Transform), Without<OutlineQuad>>,
    mut quads: Query<&mut Transform, (With<OutlineQuad>, Without<Sprite>)>,
) {
    let wanted = focus.0.filter(|entity| targets.contains(*entity));

    if view.target != wanted {
        if let Some(quad) = view.quad.take() {
            commands.entity(quad).try_despawn();
        }
        view.target = wanted;

        if let Some(target) = wanted
            && let Ok((sprite, _)) = targets.get(target)
            && let Some(material) =
                OutlineMaterial::of(sprite, &layouts, OUTLINE_THICKNESS, OUTLINE_COLOR)
        {
            let handle = materials.add(material);
            let quad = commands
                .spawn((
                    OutlineQuad,
                    Mesh2d(mesh.0.clone()),
                    MeshMaterial2d(handle.clone()),
                    Transform::default(),
                    ChildOf(target),
                ))
                .id();
            view.quad = Some(quad);
            view.material = handle;
        }
    }

    let (Some(target), Some(quad)) = (view.target, view.quad) else {
        return;
    };
    let Ok((sprite, target_transform)) = targets.get(target) else {
        return;
    };
    let Some(material) = OutlineMaterial::of(sprite, &layouts, OUTLINE_THICKNESS, OUTLINE_COLOR)
    else {
        return;
    };

    // The pose changes every few frames; only touch the asset when it really did.
    if materials.get(&view.material) != Some(&material)
        && let Some(mut current) = materials.get_mut(&view.material)
    {
        *current = material.clone();
    }

    // Sit on the bright layer, above the night overlay, so the colour stays crisp.
    if let Ok(mut transform) = quads.get_mut(quad) {
        let size = material.quad_size();
        transform.set_if_neq(
            Transform::from_xyz(0.0, 0.0, Z_BRIGHT - target_transform.translation.z)
                .with_scale(size.extend(1.0)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_frames_map_to_their_cell_inside_the_sheet() {
        let rect = atlas_uv_rect(URect::new(32, 64, 64, 96), UVec2::new(224, 160));

        assert!((rect.x - 32.0 / 224.0).abs() < 1e-6);
        assert!((rect.y - 64.0 / 160.0).abs() < 1e-6);
        assert!((rect.z - 32.0 / 224.0).abs() < 1e-6);
        assert!((rect.w - 32.0 / 160.0).abs() < 1e-6);
    }

    #[test]
    fn outline_quad_is_padded_by_the_thickness_on_every_side() {
        let sprite = Sprite {
            custom_size: Some(Vec2::new(32.0, 20.0)),
            ..default()
        };
        let material = OutlineMaterial::of(&sprite, &Assets::default(), 2.0, Color::WHITE).unwrap();

        assert_eq!(material.quad_size(), Vec2::new(36.0, 24.0));
    }
}
