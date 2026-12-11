use std::collections::HashMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum ItemId {
    Medkit,
    Battery,
    MetalScrap,
    /// Lőszerdoboz turretekhez (`turret_inventory::ROUNDS_PER_AMMO` lövés).
    Ammo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ItemStack {
    pub id: ItemId,
    pub count: u32,
}

impl ItemStack {
    pub(crate) fn new(id: ItemId, count: u32) -> Self {
        Self { id, count }
    }
}

/// Egy tárgytípus adatai. A `max_stack` itt könnyen átírható.
#[derive(Clone, Debug)]
pub(crate) struct ItemDef {
    pub name: &'static str,
    /// Egy mondat a részletek panelhez.
    pub description: &'static str,
    pub max_stack: u32,
    /// Végleges ikon helye az `assets/` mappán belül. Ha a fájl nem létezik,
    /// a játék a `placeholder_color` színű, kódból generált ikont használja.
    pub sprite_path: &'static str,
    pub placeholder_color: [u8; 3],
}

#[derive(Resource, Debug)]
pub(crate) struct ItemDefs(HashMap<ItemId, ItemDef>);

impl Default for ItemDefs {
    fn default() -> Self {
        Self(HashMap::from([
            (
                ItemId::Medkit,
                ItemDef {
                    name: "Medkit",
                    description: "Field medical kit.",
                    max_stack: 3,
                    sprite_path: "sprites/item_medkit.png",
                    placeholder_color: [214, 52, 52],
                },
            ),
            (
                ItemId::Battery,
                ItemDef {
                    name: "Battery",
                    description: "Power cell for turrets.",
                    max_stack: 5,
                    sprite_path: "sprites/item_battery.png",
                    placeholder_color: [70, 190, 80],
                },
            ),
            (
                ItemId::MetalScrap,
                ItemDef {
                    name: "Metal scrap",
                    description: "Salvaged scrap metal.",
                    max_stack: 20,
                    sprite_path: "sprites/item_metal_scrap.png",
                    placeholder_color: [140, 144, 150],
                },
            ),
            (
                ItemId::Ammo,
                ItemDef {
                    name: "Ammo",
                    description: "Box of 30 rounds. Feeds a turret.",
                    max_stack: 8,
                    sprite_path: "sprites/item_ammo.png",
                    placeholder_color: [226, 180, 58],
                },
            ),
        ]))
    }
}

impl ItemDefs {
    pub(crate) fn get(&self, id: ItemId) -> Option<&ItemDef> {
        self.0.get(&id)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (ItemId, &ItemDef)> {
        self.0.iter().map(|(id, def)| (*id, def))
    }
}
