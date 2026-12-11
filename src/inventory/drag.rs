//! Drag & drop, kijelölés és az eldobás gombja (G).
//!
//! A kezelés szándékosan egyszerű és kiszámítható:
//! - bal gombos húzás: az egész stack áthelyezése (üres slotra, azonos típusra összevon,
//!   eltérőre kicserél)
//! - jobb gombos húzás: a stack fele
//! - a panelen kívül elengedve a tárgy a földre kerül
//! - egy másik egérgomb lenyomása, vagy elengedés a panel üres részén: mégse
//! - G: a kurzor alatti (vagy kijelölt) stack eldobása, Shift+G: csak egy darab
//! - fegyverek: a két fegyverslot egymással cserélhető, a rácsba nem húzhatók (és
//!   tárgy sem kerülhet fegyverslotba); eldobni ugyanígy lehet, kivéve az utolsót

use bevy::prelude::*;

use super::{
    Inventory, InventoryOpen, Slot, SlotContent, TURRET_WEAPON_INDEX, TurretPanel, content_at,
    slot_of,
};
use crate::player::{Player, PlayerOwner};
use crate::session::{PlayerAction, SessionState, SlotAction};
use crate::states::{GameState, gameplay_active};
use crate::turret_inventory::TurretInventory;

pub(super) const DROP_KEY: KeyCode = KeyCode::KeyG;

/// Egy folyamatban lévő húzás.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Drag {
    pub index: usize,
    pub button: MouseButton,
    pub amount: u32,
    pub content: SlotContent,
}

#[derive(Resource, Default, PartialEq, Eq)]
pub(super) struct DragState(pub Option<Drag>);

/// A legutóbb kattintott slot; a G ezt dobja, ha a kurzor nem slot felett van.
#[derive(Resource, Default, PartialEq, Eq)]
pub(super) struct Selection(pub Option<usize>);

/// Hol van a kurzor a panelen.
#[derive(Resource, Default, PartialEq, Eq)]
pub(super) struct PanelCursor {
    pub slot: Option<usize>,
    pub over_panel: bool,
}

/// Mi történjen egy húzás elengedésekor.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Release {
    Move { to: usize },
    Drop,
    Cancel,
}

/// Bal gombbal az egész stack, jobbal a fele (felfelé kerekítve). Fegyver mindig egy.
pub(super) fn drag_amount(button: MouseButton, content: SlotContent) -> u32 {
    match content {
        SlotContent::Weapon(_) => 1,
        SlotContent::Stack(stack) if button == MouseButton::Right => stack.count.div_ceil(2),
        SlotContent::Stack(stack) => stack.count,
    }
}

/// Elengedéskor: másik slot fölött áthelyezés (ha a két slot fajtája egyezik, a két
/// panel között is), a panelen kívül eldobás, egyébként mégse. A turret fegyvere
/// zárolt: csak cserélhető, a földre nem dobható.
pub(super) fn resolve_release(source: usize, target: Option<usize>, over_panel: bool) -> Release {
    let kind = |index| slot_of(index).map(Slot::is_weapon);
    match target {
        Some(to) if to != source && kind(to).is_some() && kind(to) == kind(source) => {
            Release::Move { to }
        }
        Some(_) => Release::Cancel,
        None if !over_panel && source != TURRET_WEAPON_INDEX => Release::Drop,
        None => Release::Cancel,
    }
}

/// Ugyanaz-e még a forrás slotban, amit felemeltünk (közben a host módosíthatta).
fn same_kind(current: Option<SlotContent>, dragged: SlotContent) -> bool {
    match (current, dragged) {
        (Some(SlotContent::Stack(now)), SlotContent::Stack(then)) => now.id == then.id,
        (Some(SlotContent::Weapon(now)), SlotContent::Weapon(then)) => now.kind == then.kind,
        _ => false,
    }
}

/// A hálózati üzenetben `u8` utazik; a stackek jóval 255 alatt vannak.
pub(super) fn wire(value: impl TryInto<u8>) -> u8 {
    value.try_into().unwrap_or(u8::MAX)
}

pub(super) fn add_systems(app: &mut App) {
    app.init_resource::<DragState>()
        .init_resource::<Selection>()
        .init_resource::<PanelCursor>()
        .add_systems(OnEnter(GameState::Playing), reset)
        .add_systems(
            Update,
            (drag_input, drop_key)
                .chain()
                .run_if(in_state(GameState::Playing))
                .run_if(gameplay_active),
        );
}

fn reset(
    mut open: ResMut<InventoryOpen>,
    mut turret_panel: ResMut<TurretPanel>,
    mut drag: ResMut<DragState>,
    mut selection: ResMut<Selection>,
    mut cursor: ResMut<PanelCursor>,
) {
    open.0 = false;
    *turret_panel = TurretPanel::default();
    *drag = DragState::default();
    *selection = Selection::default();
    *cursor = PanelCursor::default();
}

fn local_inventory<'a>(
    session: &SessionState,
    players: &'a Query<(&PlayerOwner, &Inventory), With<Player>>,
) -> Option<&'a Inventory> {
    players
        .iter()
        .find(|(owner, _)| owner.0 == session.local_slot)
        .map(|(_, inventory)| inventory)
}

fn drag_input(
    mouse: Res<ButtonInput<MouseButton>>,
    open: Res<InventoryOpen>,
    session: Res<SessionState>,
    cursor: Res<PanelCursor>,
    turret_panel: Res<TurretPanel>,
    players: Query<(&PlayerOwner, &Inventory), With<Player>>,
    turrets: Query<&TurretInventory>,
    mut drag: ResMut<DragState>,
    mut selection: ResMut<Selection>,
    mut actions: MessageWriter<SlotAction>,
) {
    if !open.0 {
        if drag.0.is_some() {
            drag.0 = None;
        }
        return;
    }
    let Some(inventory) = local_inventory(&session, &players) else {
        return;
    };
    let turret = turret_panel.0.and_then(|entity| turrets.get(entity).ok());

    let Some(current) = drag.0 else {
        for button in [MouseButton::Left, MouseButton::Right] {
            let Some(slot) = cursor.slot.filter(|_| mouse.just_pressed(button)) else {
                continue;
            };
            selection.set_if_neq(Selection(Some(slot)));
            if let Some(content) = content_at(inventory, turret, slot) {
                drag.0 = Some(Drag {
                    index: slot,
                    button,
                    amount: drag_amount(button, content),
                    content,
                });
                break;
            }
        }
        return;
    };

    // A forrás közben elfogyott vagy másik tárgy került a helyére: mégse.
    let source_changed = !same_kind(
        content_at(inventory, turret, current.index),
        current.content,
    );
    let other = if current.button == MouseButton::Left {
        MouseButton::Right
    } else {
        MouseButton::Left
    };
    if source_changed || mouse.just_pressed(other) {
        drag.0 = None;
        return;
    }
    if !mouse.just_released(current.button) {
        return;
    }

    match resolve_release(current.index, cursor.slot, cursor.over_panel) {
        Release::Move { to } => {
            actions.write(SlotAction {
                slot: session.local_slot,
                action: PlayerAction::MoveItem {
                    from: wire(current.index),
                    to: wire(to),
                    amount: wire(current.amount),
                },
            });
            selection.set_if_neq(Selection(Some(to)));
        }
        Release::Drop => {
            actions.write(SlotAction {
                slot: session.local_slot,
                action: PlayerAction::DropItem {
                    slot: wire(current.index),
                    amount: wire(current.amount),
                },
            });
        }
        Release::Cancel => {}
    }
    drag.0 = None;
}

fn drop_key(
    keys: Res<ButtonInput<KeyCode>>,
    open: Res<InventoryOpen>,
    session: Res<SessionState>,
    cursor: Res<PanelCursor>,
    selection: Res<Selection>,
    drag: Res<DragState>,
    turret_panel: Res<TurretPanel>,
    players: Query<(&PlayerOwner, &Inventory), With<Player>>,
    turrets: Query<&TurretInventory>,
    mut actions: MessageWriter<SlotAction>,
) {
    if !open.0 || drag.0.is_some() || !keys.just_pressed(DROP_KEY) {
        return;
    }
    let Some(inventory) = local_inventory(&session, &players) else {
        return;
    };
    let Some(index) = cursor.slot.or(selection.0) else {
        return;
    };
    let turret = turret_panel.0.and_then(|entity| turrets.get(entity).ok());
    let amount = match content_at(inventory, turret, index) {
        Some(SlotContent::Stack(stack)) => {
            let one = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            if one { 1 } else { wire(stack.count) }
        }
        // A turret fegyvere zárolt.
        Some(SlotContent::Weapon(_)) if index == TURRET_WEAPON_INDEX => return,
        Some(SlotContent::Weapon(_)) => 1,
        None => return,
    };
    actions.write(SlotAction {
        slot: session.local_slot,
        action: PlayerAction::DropItem {
            slot: wire(index),
            amount,
        },
    });
}
