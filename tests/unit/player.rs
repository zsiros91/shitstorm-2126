use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use super::{WalkAnim, is_host, player_atlas_index, spawn_rejoined_client};
use crate::session::{InviteKey, PlayerSlot, SessionState};
use crate::states::GameState;

fn rejoined_player_app(session: SessionState) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
        .init_asset::<Image>()
        .init_asset::<Font>()
        .init_asset::<TextureAtlasLayout>()
        .insert_state(GameState::Playing)
        .insert_resource(session)
        .init_resource::<crate::assets::GameAssets>()
        .add_systems(
            Update,
            spawn_rejoined_client
                .run_if(in_state(GameState::Playing))
                .run_if(is_host),
        );
    app.finish();
    app
}

#[test]
fn player_animation_frames_match_the_sheet_rows() {
    let mut animation = WalkAnim::default();
    assert_eq!(player_atlas_index(&animation), 0);

    animation.frame = 1;
    assert_eq!(player_atlas_index(&animation), 1);

    animation.moving = true;
    for frame in 0..4 {
        animation.frame = frame;
        assert_eq!(player_atlas_index(&animation), frame + 4);
    }
}

#[test]
fn host_spawns_one_client_player_when_a_guest_rejoins_mid_match() {
    let mut session = SessionState::default();
    session.begin_host(
        "Dustwind".to_string(),
        "127.0.0.1:7777".parse().unwrap(),
        InviteKey("invite key".to_string()),
    );
    session.add_client();
    let mut app = rejoined_player_app(session);
    app.world_mut().spawn(super::PlayerOwner(PlayerSlot::Host));

    app.update();
    app.update();

    let mut players = app.world_mut().query::<&super::PlayerOwner>();
    let owners = players
        .iter(app.world())
        .map(|owner| owner.0)
        .collect::<Vec<_>>();
    assert_eq!(
        owners
            .iter()
            .filter(|&&slot| slot == PlayerSlot::Client)
            .count(),
        1
    );
    assert!(owners.contains(&PlayerSlot::Host));
}
