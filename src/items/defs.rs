use std::collections::HashMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum ItemId {
    Medkit,
    Battery,
    MetalScrap,
    Ammo556,
    Ammo45Acp,
    Ammo12Gauge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum AmmoCaliber {
    Rifle556,
    Pistol45,
    Shotgun12,
}

impl AmmoCaliber {
    pub(crate) const COUNT: usize = 3;
    #[cfg(test)]
    pub(crate) const ALL: [Self; Self::COUNT] = [Self::Rifle556, Self::Pistol45, Self::Shotgun12];

    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Rifle556 => 0,
            Self::Pistol45 => 1,
            Self::Shotgun12 => 2,
        }
    }

    pub(crate) const fn item_id(self) -> ItemId {
        match self {
            Self::Rifle556 => ItemId::Ammo556,
            Self::Pistol45 => ItemId::Ammo45Acp,
            Self::Shotgun12 => ItemId::Ammo12Gauge,
        }
    }

    pub(crate) const fn rounds_per_box(self) -> u32 {
        match self {
            Self::Rifle556 | Self::Pistol45 => 30,
            Self::Shotgun12 => 20,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Rifle556 => "5.56x45mm",
            Self::Pistol45 => ".45 ACP",
            Self::Shotgun12 => "12 Gauge",
        }
    }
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
                ItemId::Ammo556,
                ItemDef {
                    name: AmmoCaliber::Rifle556.label(),
                    description: "Box of 30 rounds. Fits the G36 and turrets.",
                    max_stack: 8,
                    sprite_path: "sprites/item_ammo_556.png",
                    placeholder_color: [196, 168, 74],
                },
            ),
            (
                ItemId::Ammo45Acp,
                ItemDef {
                    name: AmmoCaliber::Pistol45.label(),
                    description: "Box of 30 rounds. Fits the Kriss Vector.",
                    max_stack: 8,
                    sprite_path: "sprites/item_ammo_45acp.png",
                    placeholder_color: [214, 126, 68],
                },
            ),
            (
                ItemId::Ammo12Gauge,
                ItemDef {
                    name: AmmoCaliber::Shotgun12.label(),
                    description: "Box of 20 shells. Fits the AA-12.",
                    max_stack: 8,
                    sprite_path: "sprites/item_ammo_12gauge.png",
                    placeholder_color: [186, 62, 58],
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
