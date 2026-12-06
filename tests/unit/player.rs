use super::{WalkAnim, player_atlas_index};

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
