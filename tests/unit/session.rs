use std::net::SocketAddr;

use super::{InviteKey, MatchResult, PlayerSlot, SessionPhase, SessionRole, SessionState};

fn endpoint() -> SocketAddr {
    "192.168.1.10:7777".parse().unwrap()
}

#[test]
fn host_waits_for_a_client_before_starting() {
    let mut session = SessionState::default();

    session.begin_host(
        "Dustwind".to_string(),
        endpoint(),
        InviteKey("host key".to_string()),
    );

    assert_eq!(session.role, SessionRole::Host);
    assert_eq!(session.phase, SessionPhase::Hosting);
    assert_eq!(session.local_slot, PlayerSlot::Host);
    assert_eq!(session.invite_key, Some(InviteKey("host key".to_string())));
    assert!(!session.can_start());

    session.add_client();

    assert_eq!(session.phase, SessionPhase::Connected);
    assert_eq!(session.roster.len(), 2);
    assert!(session.can_start());

    session.remove_client();

    assert_eq!(session.phase, SessionPhase::Hosting);
    assert_eq!(session.roster.len(), 1);
    assert!(!session.can_start());
}

#[test]
fn join_selects_the_client_slot_without_authority() {
    let mut session = SessionState::default();

    session.begin_join(endpoint(), InviteKey("guest key".to_string()));

    assert_eq!(session.role, SessionRole::Client);
    assert_eq!(session.phase, SessionPhase::Connecting);
    assert_eq!(session.local_slot, PlayerSlot::Client);
    assert_eq!(session.invite_key, Some(InviteKey("guest key".to_string())));
    assert!(!session.authority());
    assert!(!session.can_start());
}

#[test]
fn failed_client_can_retry_with_saved_connection_details() {
    let mut session = SessionState::default();
    let key = InviteKey("any saved invite key".to_string());
    session.begin_join(endpoint(), key.clone());
    session.phase = SessionPhase::Failed;
    session.notice = "CONNECTION LOST".to_string();

    assert!(session.retry_join());
    assert_eq!(session.phase, SessionPhase::Connecting);
    assert_eq!(session.endpoint, Some(endpoint()));
    assert_eq!(session.invite_key, Some(key));
    assert!(session.notice.is_empty());
}

#[test]
fn only_a_failed_client_can_retry() {
    let mut session = SessionState::default();
    assert!(!session.retry_join());

    session.begin_join(endpoint(), InviteKey("key".to_string()));
    assert!(!session.retry_join());

    session.phase = SessionPhase::Failed;
    session.endpoint = None;
    assert!(!session.retry_join());
}

#[test]
fn reset_returns_to_offline_defaults() {
    let mut session = SessionState::default();
    session.begin_host(
        "Dustwind".to_string(),
        endpoint(),
        InviteKey("host key".to_string()),
    );
    session.add_client();
    session.last_result = Some(MatchResult::Victory);

    session.reset();

    assert_eq!(session.role, SessionRole::Offline);
    assert_eq!(session.phase, SessionPhase::Idle);
    assert_eq!(session.local_slot, PlayerSlot::Host);
    assert!(session.roster.is_empty());
    assert_eq!(session.last_result, None);
}

#[test]
fn match_results_have_lobby_labels() {
    assert_eq!(MatchResult::Victory.label(), "SURVIVED");
    assert_eq!(MatchResult::Defeat.label(), "OVERRUN");
    assert_eq!(MatchResult::Disconnected.label(), "CONNECTION LOST");
}
