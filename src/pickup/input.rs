use bevy::prelude::*;

use super::NearestPickup;
use crate::session::{PlayerAction, SessionState, SlotAction};
use crate::states::InputCaptureBlocked;

pub(super) const PICKUP_KEY: KeyCode = KeyCode::KeyQ;
/// Az eldobás gombja a későbbi DropItem rendszerhez; szándékosan nem a Q.
#[allow(dead_code)]
pub(crate) const DROP_KEY: KeyCode = KeyCode::KeyG;

/// A Q csak kérést küld. Ha nincs tárgy a közelben, nincs mit kérni, így a
/// vendég sem küld felesleges hálózati üzenetet.
pub(super) fn read_pickup_key(
    keys: Res<ButtonInput<KeyCode>>,
    blocked: Res<InputCaptureBlocked>,
    session: Res<SessionState>,
    nearest: Res<NearestPickup>,
    mut requests: MessageWriter<SlotAction>,
) {
    if blocked.0 || nearest.0.is_none() || !keys.just_pressed(PICKUP_KEY) {
        return;
    }
    requests.write(SlotAction {
        slot: session.local_slot,
        action: PlayerAction::Pickup,
    });
}
