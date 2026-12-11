use super::{ActionLimits, TokenBucket};
use crate::session::PlayerSlot;

#[test]
fn a_bucket_allows_a_burst_then_refuses_until_it_refills() {
    let mut bucket = TokenBucket::new(2.0, 3.0);

    assert!(bucket.try_take());
    assert!(bucket.try_take());
    assert!(bucket.try_take());
    assert!(!bucket.try_take(), "a burst után elfogy");

    bucket.refill(0.25);
    assert!(!bucket.try_take(), "fél token még kevés");
    bucket.refill(0.25);
    assert!(bucket.try_take());
}

#[test]
fn a_bucket_never_holds_more_than_its_burst() {
    let mut bucket = TokenBucket::new(10.0, 2.0);

    bucket.refill(100.0);

    assert!(bucket.try_take());
    assert!(bucket.try_take());
    assert!(!bucket.try_take());
}

#[test]
fn players_are_limited_independently() {
    let mut limits = ActionLimits::default();
    while limits.player(PlayerSlot::Client).drops.try_take() {}

    assert!(!limits.player(PlayerSlot::Client).drops.try_take());
    assert!(limits.player(PlayerSlot::Host).drops.try_take());
}
