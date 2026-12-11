//! Stackek kezelése egy `[Option<ItemStack>]` szeleten (a játékos inventoryja).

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
