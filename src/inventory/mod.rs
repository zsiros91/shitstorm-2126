//! Rács-inventory: adatmodell (UI-tól függetlenül), a host-oldali műveletek
//! (áthelyezés, eldobás) és a megjelenítő / kezelő panel.

mod drag;
mod ops;
mod ui;

use bevy::prelude::*;
use bevy_replicon::prelude::{SendTargets, ToClients};
use serde::{Deserialize, Serialize};

use crate::items::{ItemDefs, ItemId, ItemStack, add_to_slots, count_in, remove_one};
use crate::session::PlayerSlot;
use crate::turret_inventory::TurretInventory;
use crate::weapon::WeaponItem;

// Az integrációs tesztek (net) a host-oldali rendszert közvetlenül futtatják.
#[cfg(test)]
pub(crate) use ops::process_inventory_ops;

pub(crate) const COLS: usize = 6;
pub(crate) const ROWS: usize = 5;
pub(crate) const SLOT_COUNT: usize = COLS * ROWS;
/// A két fegyverslot. Az indexük a rács után következik (30, 31), így a húzás és az
/// eldobás ugyanazzal a `MoveItem` / `DropItem` üzenettel működik, mint a tárgyaknál.
pub(crate) const WEAPON_SLOTS: usize = 2;
pub(crate) const WEAPON_SLOT_BASE: usize = SLOT_COUNT;
/// A turret inventoryja: 4x3 rács (32..=43) és egy fegyverslot (44). Ugyanabban az
/// indextérben él, mint a játékosé, így a húzás a két panel között is egy `MoveItem`.
pub(crate) const TURRET_COLS: usize = 4;
pub(crate) const TURRET_ROWS: usize = 3;
pub(crate) const TURRET_GRID_SLOTS: usize = TURRET_COLS * TURRET_ROWS;
pub(crate) const TURRET_SLOT_BASE: usize = WEAPON_SLOT_BASE + WEAPON_SLOTS;
pub(crate) const TURRET_WEAPON_INDEX: usize = TURRET_SLOT_BASE + TURRET_GRID_SLOTS;

/// Egy slot-index jelentése. A turret slotjai a megnyitott (host oldalon: a legközelebbi)
/// turretre vonatkoznak.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    /// A játékos rácsa.
    Cell(usize),
    /// A játékos fegyverslotja (0 vagy 1).
    Weapon(usize),
    /// A turret rácsa.
    TurretCell(usize),
    /// A turret fegyverslotja.
    TurretWeapon,
}

pub(crate) fn slot_of(index: usize) -> Option<Slot> {
    if index < SLOT_COUNT {
        Some(Slot::Cell(index))
    } else if let Some(slot) = weapon_slot(index) {
        Some(Slot::Weapon(slot))
    } else if let Some(cell) = index
        .checked_sub(TURRET_SLOT_BASE)
        .filter(|cell| *cell < TURRET_GRID_SLOTS)
    {
        Some(Slot::TurretCell(cell))
    } else {
        (index == TURRET_WEAPON_INDEX).then_some(Slot::TurretWeapon)
    }
}

impl Slot {
    pub(crate) fn is_weapon(self) -> bool {
        matches!(self, Self::Weapon(_) | Self::TurretWeapon)
    }

    pub(crate) fn is_turret(self) -> bool {
        matches!(self, Self::TurretCell(_) | Self::TurretWeapon)
    }
}

/// Melyik fegyverslot (0 vagy 1) tartozik egy slot-indexhez; rácsmezőnél `None`.
pub(crate) fn weapon_slot(index: usize) -> Option<usize> {
    index
        .checked_sub(WEAPON_SLOT_BASE)
        .filter(|slot| *slot < WEAPON_SLOTS)
}

/// Egy slot tartalma: tárgy-stack a rácsban, fegyver a fegyverslotokban.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotContent {
    Stack(ItemStack),
    Weapon(WeaponItem),
}

/// Egy slot tartalma a játékos vagy a megnyitott turret inventoryjában.
pub(crate) fn content_at(
    inventory: &Inventory,
    turret: Option<&TurretInventory>,
    index: usize,
) -> Option<SlotContent> {
    match slot_of(index)? {
        Slot::Cell(_) | Slot::Weapon(_) => inventory.content(index),
        Slot::TurretCell(cell) => turret?.slots[cell].map(SlotContent::Stack),
        Slot::TurretWeapon => turret.map(|turret| SlotContent::Weapon(turret.weapon)),
    }
}

/// Melyik turret panelje van nyitva a helyi játékosnál (a kliens oldali entity).
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TurretPanel(pub Option<Entity>);

/// A játékos tárgyai és fegyverei. Replikált, így a vendég is látja a sajátját.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Inventory {
    pub slots: [Option<ItemStack>; SLOT_COUNT],
    pub weapons: [Option<WeaponItem>; WEAPON_SLOTS],
    /// A kézben lévő fegyver slotja (0 vagy 1).
    pub active_weapon: u8,
}

impl Inventory {
    pub(crate) fn with_weapons(weapons: [Option<WeaponItem>; WEAPON_SLOTS]) -> Self {
        Self {
            weapons,
            ..default()
        }
    }

    /// A slot tartalma, a rácsban és a fegyverslotokban egyaránt.
    pub(crate) fn content(&self, index: usize) -> Option<SlotContent> {
        match weapon_slot(index) {
            Some(slot) => self.weapons[slot].map(SlotContent::Weapon),
            None => self
                .slots
                .get(index)
                .copied()
                .flatten()
                .map(SlotContent::Stack),
        }
    }

    /// A kézben lévő fegyver (a slotban tárolt tárral).
    pub(crate) fn active(&self) -> Option<WeaponItem> {
        self.weapons
            .get(usize::from(self.active_weapon))
            .copied()
            .flatten()
    }

    pub(crate) fn weapon_count(&self) -> usize {
        self.weapons.iter().flatten().count()
    }

    /// A kézben lévő fegyver aktuális állapotát (a tárat) visszaírja a slotjába.
    pub(crate) fn store_active_weapon(&mut self, live: WeaponItem) {
        if let Some(slot) = self.weapons.get_mut(usize::from(self.active_weapon))
            && let Some(item) = slot
            && item.kind == live.kind
            && *item != live
        {
            *item = live;
        }
    }

    /// Kézbe veszi a slot fegyverét. `false`, ha a slot üres.
    pub(crate) fn select_weapon(&mut self, slot: usize) -> bool {
        if self.weapons.get(slot).copied().flatten().is_none() {
            return false;
        }
        self.active_weapon = slot as u8;
        true
    }

    /// Az utolsó fegyver nem dobható el: a játékosnál mindig van mivel lőni.
    pub(crate) fn can_drop_weapon(&self, slot: usize) -> bool {
        self.weapons.get(slot).copied().flatten().is_some() && self.weapon_count() > 1
    }

    /// Kivesz egy fegyvert eldobáshoz. Ha a kézben lévőt viszi el, a másik kerül kézbe.
    pub(crate) fn take_weapon(&mut self, slot: usize) -> Option<WeaponItem> {
        if !self.can_drop_weapon(slot) {
            return None;
        }
        let item = self.weapons[slot].take();
        if usize::from(self.active_weapon) == slot
            && let Some(other) = (0..WEAPON_SLOTS).find(|other| self.weapons[*other].is_some())
        {
            self.active_weapon = other as u8;
        }
        item
    }

    /// Felvett fegyver: az első üres fegyverslotba kerül, ha nincs ilyen, a kézben lévő
    /// helyére. Mindkét esetben kézbe kerül. A kicserélt (földre kerülő) fegyvert adja vissza.
    pub(crate) fn receive_weapon(&mut self, item: WeaponItem) -> Option<WeaponItem> {
        let slot = self
            .weapons
            .iter()
            .position(Option::is_none)
            .unwrap_or(usize::from(self.active_weapon));
        self.active_weapon = slot as u8;
        self.weapons[slot].replace(item)
    }

    /// Két fegyverslot cseréje; a kézben lévő fegyver kézben marad (a jelölő vele megy).
    fn swap_weapons(&mut self, from: usize, to: usize) -> bool {
        if from == to || self.weapons[from].is_none() {
            return false;
        }
        self.weapons.swap(from, to);
        let active = usize::from(self.active_weapon);
        if active == from {
            self.active_weapon = to as u8;
        } else if active == to {
            self.active_weapon = from as u8;
        }
        true
    }

    /// Betesz egy stacket. Először a meglévő, nem teli azonos típusú stackeket tölti,
    /// aztán az első üres slotokat. A maradékot adja vissza (`None`: minden elfért).
    pub(crate) fn try_add(&mut self, stack: ItemStack, defs: &ItemDefs) -> Option<ItemStack> {
        add_to_slots(&mut self.slots, stack, defs)
    }

    /// Hány db van az adott tárgyból a rácsban.
    pub(crate) fn count(&self, id: ItemId) -> u32 {
        count_in(&self.slots, id)
    }

    /// Elvesz egyet az adott tárgyból. `false`, ha nincs belőle.
    pub(crate) fn remove_one(&mut self, id: ItemId) -> bool {
        remove_one(&mut self.slots, id)
    }

    /// Hány slot foglalt.
    pub(crate) fn used_slots(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    fn reduce(&mut self, index: usize, amount: u32) {
        let Some(stack) = self.slots.get_mut(index).and_then(Option::as_mut) else {
            return;
        };
        stack.count = stack.count.saturating_sub(amount);
        if stack.count == 0 {
            self.slots[index] = None;
        }
    }

    /// Áthelyez legfeljebb `amount` darabot a `from` slotból a `to` slotba. Üres célra
    /// letesz (részleges mennyiségnél szétválasztja a stacket), azonos típusnál összevon
    /// a `max_stack` határig, eltérő típusnál csak az egész stack cserélhető ki.
    /// A két fegyverslot egymással cserélhető; fegyver nem kerülhet a rácsba és fordítva.
    /// `false`, ha nem történt változás.
    pub(crate) fn move_stack(
        &mut self,
        from: usize,
        to: usize,
        amount: u32,
        defs: &ItemDefs,
    ) -> bool {
        match (weapon_slot(from), weapon_slot(to)) {
            (Some(from), Some(to)) => return self.swap_weapons(from, to),
            (None, None) => {}
            _ => return false,
        }
        if from == to || from >= SLOT_COUNT || to >= SLOT_COUNT {
            return false;
        }
        let Some(source) = self.slots[from] else {
            return false;
        };
        let amount = amount.min(source.count);
        if amount == 0 {
            return false;
        }
        let max = defs.get(source.id).map_or(1, |def| def.max_stack.max(1));

        match self.slots[to] {
            None => {
                let moved = amount.min(max);
                self.slots[to] = Some(ItemStack::new(source.id, moved));
                self.reduce(from, moved);
                true
            }
            Some(target) if target.id == source.id => {
                let moved = amount.min(max.saturating_sub(target.count));
                if moved == 0 {
                    return false;
                }
                self.slots[to] = Some(ItemStack::new(target.id, target.count + moved));
                self.reduce(from, moved);
                true
            }
            Some(_) if amount == source.count => {
                self.slots.swap(from, to);
                true
            }
            Some(_) => false,
        }
    }

    /// Kivesz legfeljebb `amount` darabot a slotból (pl. eldobáshoz).
    pub(crate) fn take(&mut self, index: usize, amount: u32) -> Option<ItemStack> {
        let stack = (*self.slots.get(index)?)?;
        let taken = amount.min(stack.count);
        if taken == 0 {
            return None;
        }
        self.reduce(index, taken);
        Some(ItemStack::new(stack.id, taken))
    }
}

/// Nyitva van-e az inventory panel. A kamera, a célzás és a lövés is ezt figyeli.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InventoryOpen(pub bool);

/// Rövid visszajelzés a játékosnak egy elutasított műveletről. A host küldi: a saját
/// játékosának helyi üzenetként, a vendégnek szerver-üzenetként.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InventoryNotice {
    /// A felvenni kívánt tárgy nem fért el.
    Full,
    /// Az utolsó fegyvert nem lehet eldobni.
    LastWeapon,
}

impl InventoryNotice {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Full => "INVENTORY FULL",
            Self::LastWeapon => "YOU NEED AT LEAST ONE WEAPON",
        }
    }
}

/// Elküldi az értesítést a kérő játékosnak.
pub(crate) fn notify(
    slot: PlayerSlot,
    notice: InventoryNotice,
    local: &mut MessageWriter<InventoryNotice>,
    guest: &mut MessageWriter<ToClients<InventoryNotice>>,
) {
    match slot {
        PlayerSlot::Host => {
            local.write(notice);
        }
        PlayerSlot::Client => {
            guest.write(ToClients {
                targets: SendTargets::CLIENTS_ONLY,
                message: notice,
            });
        }
    }
}

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InventoryOpen>()
            .init_resource::<TurretPanel>()
            .add_message::<InventoryNotice>();
        ui::add_systems(app);
        drag::add_systems(app);
        app.add_systems(
            Update,
            ops::process_inventory_ops
                .after(crate::player::capture_player_input)
                .in_set(crate::states::GameSet::Input)
                .run_if(crate::session::authority_active),
        );
    }
}

#[cfg(test)]
#[path = "../../tests/unit/inventory.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/inventory_ops.rs"]
mod ops_tests;
