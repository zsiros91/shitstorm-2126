//! Tárgyikonok: a végleges asset, vagy ha még nincs, kódból generált placeholder.

use std::collections::HashMap;
use std::path::Path;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{ItemDefs, ItemId};

pub(crate) const ICON_SIZE: u32 = 16;

#[derive(Resource, Default)]
pub(crate) struct ItemIcons(HashMap<ItemId, Handle<Image>>);

impl ItemIcons {
    pub(crate) fn get(&self, id: ItemId) -> Option<Handle<Image>> {
        self.0.get(&id).cloned()
    }
}

/// 16x16 RGBA placeholder: 12x12-es, levágott sarkú, sötétebb szélű tömb átlátszó
/// kerettel, így az outline (és a pickup) a valódi sziluettet követi, nem négyzetet.
pub(super) fn placeholder_pixels(color: [u8; 3]) -> Vec<u8> {
    let [r, g, b] = color;
    // Sötétebb szél; u16-ban számolunk, hogy a szorzás ne csorduljon túl.
    let darker = |channel: u8| (u16::from(channel) * 6 / 10) as u8;
    let edge = [darker(r), darker(g), darker(b)];
    let (low, high) = (2, ICON_SIZE - 3);
    let mut pixels = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let inside = (low..=high).contains(&x) && (low..=high).contains(&y);
            let corner = (x == low || x == high) && (y == low || y == high);
            let rgba = if !inside || corner {
                [0, 0, 0, 0]
            } else if x == low || x == high || y == low || y == high {
                [edge[0], edge[1], edge[2], 255]
            } else {
                [r, g, b, 255]
            };
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

pub(super) fn load_item_icons(
    mut commands: Commands,
    defs: Res<ItemDefs>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
) {
    let asset_root = crate::asset_path();
    let mut icons = HashMap::new();
    for (id, def) in defs.iter() {
        let handle = if Path::new(&asset_root).join(def.sprite_path).is_file() {
            asset_server.load(def.sprite_path)
        } else {
            images.add(Image::new(
                Extent3d {
                    width: ICON_SIZE,
                    height: ICON_SIZE,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                placeholder_pixels(def.placeholder_color),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            ))
        };
        icons.insert(id, handle);
    }
    commands.insert_resource(ItemIcons(icons));
}
