//! Stackek kezelése egy `[Option<ItemStack>]` szeleten. A játékos és a turret
//! inventoryja is ezeken osztozik, így ugyanazok a szabályok érvényesek mindkettőre.

use super::{ItemDefs, ItemId, ItemStack};

fn max_stack(defs: &ItemDefs, id: ItemId) -> u32 {
    // A 0-s max_stack végtelen ciklust vagy üres stacket okozna.
    defs.get(id).map_or(1, |def| def.max_stack.max(1))
}

/// Betesz egy stacket. Először a meglévő, nem teli azonos típusú stackeket tölti,
/// aztán az első üres slotokat. A maradékot adja vissza (`None`: minden elfért).
pub(crate) fn add_to_slots(
    slots: &mut [Option<ItemStack>],
    stack: ItemStack,
    defs: &ItemDefs,
) -> Option<ItemStack> {
    if defs.get(stack.id).is_none() {
        return Some(stack);
    }
    let max = max_stack(defs, stack.id);
    let mut remaining = stack.count;
    if remaining == 0 {
        return None;
    }

    for existing in slots.iter_mut().flatten() {
        if existing.id != stack.id || existing.count >= max {
            continue;
        }
        let moved = (max - existing.count).min(remaining);
        existing.count += moved;
        remaining -= moved;
        if remaining == 0 {
            return None;
        }
    }

    for slot in slots.iter_mut().filter(|slot| slot.is_none()) {
        let moved = remaining.min(max);
        *slot = Some(ItemStack::new(stack.id, moved));
        remaining -= moved;
        if remaining == 0 {
            return None;
        }
    }

    Some(ItemStack::new(stack.id, remaining))
}

/// Hány db van az adott tárgyból összesen.
pub(crate) fn count_in(slots: &[Option<ItemStack>], id: ItemId) -> u32 {
    slots
        .iter()
        .flatten()
        .filter(|stack| stack.id == id)
        .map(|stack| stack.count)
        .sum()
}

/// Elvesz egyet az adott tárgyból (az utolsó stackből kezdve, hogy a töltött stackek
/// megmaradjanak). `false`, ha nincs belőle.
pub(crate) fn remove_one(slots: &mut [Option<ItemStack>], id: ItemId) -> bool {
    let Some(slot) = slots
        .iter_mut()
        .rev()
        .find(|slot| slot.is_some_and(|stack| stack.id == id))
    else {
        return false;
    };
    if let Some(stack) = slot {
        stack.count -= 1;
        if stack.count == 0 {
            *slot = None;
        }
    }
    true
}

/// Befér-e legalább egy darab az adott tárgyból.
pub(crate) fn has_room_for(slots: &[Option<ItemStack>], id: ItemId, defs: &ItemDefs) -> bool {
    let max = max_stack(defs, id);
    slots
        .iter()
        .any(|slot| slot.is_none_or(|stack| stack.id == id && stack.count < max))
}

/// Két slot közötti áthelyezés (a slotok akár két külön inventoryban vannak): üres
/// célra letesz (részleges mennyiségnél szétválasztja a stacket), azonos típusnál
/// összevon a `max_stack` határig, eltérő típusnál csak az egész stack cserélhető.
/// `dst_accepts` / `src_accepts`: elfogadja-e a cél / a forrás oldal az odakerülő tárgyat.
/// `false`, ha nem történt változás (ekkor a slotok érintetlenek).
pub(crate) fn transfer(
    source: &mut Option<ItemStack>,
    target: &mut Option<ItemStack>,
    amount: u32,
    defs: &ItemDefs,
    dst_accepts: impl Fn(ItemId) -> bool,
    src_accepts: impl Fn(ItemId) -> bool,
) -> bool {
    let Some(moving) = *source else {
        return false;
    };
    let amount = amount.min(moving.count);
    if amount == 0 {
        return false;
    }
    let max = max_stack(defs, moving.id);

    match *target {
        None => {
            if !dst_accepts(moving.id) {
                return false;
            }
            let moved = amount.min(max);
            *target = Some(ItemStack::new(moving.id, moved));
            reduce(source, moved);
            true
        }
        Some(existing) if existing.id == moving.id => {
            let moved = amount.min(max.saturating_sub(existing.count));
            if moved == 0 {
                return false;
            }
            *target = Some(ItemStack::new(existing.id, existing.count + moved));
            reduce(source, moved);
            true
        }
        Some(existing)
            if amount == moving.count && dst_accepts(moving.id) && src_accepts(existing.id) =>
        {
            std::mem::swap(source, target);
            true
        }
        Some(_) => false,
    }
}

fn reduce(slot: &mut Option<ItemStack>, amount: u32) {
    if let Some(stack) = slot {
        stack.count = stack.count.saturating_sub(amount);
        if stack.count == 0 {
            *slot = None;
        }
    }
}
