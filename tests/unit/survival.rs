use super::{
    PublishedStatusKey, WaveDirector, WavePhase, WaveScheduleConfig, advance_intermission,
    publish_survival_status, reset_survival,
};
use crate::gameplay::ObjectiveStatus;
use bevy::prelude::*;

#[test]
fn survival_director_starts_loading() {
    let director = WaveDirector::default();
    assert_eq!(director.phase, WavePhase::Loading);
    assert_eq!(director.status_text(), "LOADING SURVIVAL WAVES");
}

#[test]
fn survival_status_key_ignores_subsecond_countdown_changes() {
    let mut director = WaveDirector {
        phase: WavePhase::InitialDelay,
        seconds_remaining: 1.9,
        ..Default::default()
    };
    let key = director.status_key();

    director.seconds_remaining = 1.2;
    assert_eq!(director.status_key(), key);

    director.seconds_remaining = 0.9;
    assert_ne!(director.status_key(), key);
}

#[test]
fn survival_status_key_tracks_remaining_monsters() {
    let mut director = WaveDirector {
        phase: WavePhase::Active,
        monsters_remaining: 10,
        ..Default::default()
    };
    let key = director.status_key();

    director.monsters_remaining = 9;
    assert_ne!(director.status_key(), key);
}

#[test]
fn restarting_resets_cached_status_before_republishing_schedule_errors() {
    let failed_director = WaveDirector {
        phase: WavePhase::Failed,
        ..Default::default()
    };
    let previous_key = failed_director.status_key();
    let mut app = App::new();
    app.insert_resource(failed_director)
        .insert_resource(ObjectiveStatus {
            text: "WAVE DATA ERROR\nCHECK LOG".to_string(),
        })
        .insert_resource(PublishedStatusKey(Some(previous_key)))
        .add_systems(
            Update,
            (
                reset_survival,
                mark_schedule_failed,
                publish_survival_status,
            )
                .chain(),
        );

    app.update();

    assert_eq!(
        app.world().resource::<ObjectiveStatus>().text,
        "WAVE DATA ERROR\nCHECK LOG"
    );
}

fn mark_schedule_failed(mut director: ResMut<WaveDirector>) {
    director.phase = WavePhase::Failed;
}

#[test]
fn survival_schedule_has_twenty_valid_waves_and_one_minute_rests() {
    let schedule: WaveScheduleConfig =
        serde_json::from_str(include_str!("../../assets/config/survival_waves.json"))
            .expect("survival schedule JSON should parse");
    schedule
        .validate()
        .expect("survival schedule should satisfy its constraints");

    assert_eq!(schedule.waves.len(), 20);
    assert!(
        schedule
            .waves
            .iter()
            .all(|wave| wave.rest_after_seconds == 60.0 && wave.size >= wave.max_alive)
    );
    for (index, wave) in schedule.waves.iter().enumerate() {
        assert_eq!(wave.subwaves.len(), 2 + index / 5);
    }
}

#[test]
fn wave_status_shows_completion_and_rest_countdown() {
    let director = WaveDirector {
        phase: WavePhase::Intermission,
        wave_index: 0,
        seconds_remaining: 59.2,
        monsters_remaining: 0,
        ..Default::default()
    };

    let status = director.status_text();

    assert!(status.contains("WAVE 01 COMPLETED"));
    assert!(status.contains("NEXT WAVE IN 01:00"));
    assert!(status.contains("MONSTERS REMAINING 0"));
}

#[test]
fn rest_completion_starts_the_next_configured_wave() {
    let schedule: WaveScheduleConfig =
        serde_json::from_str(include_str!("../../assets/config/survival_waves.json"))
            .expect("survival schedule JSON should parse");
    let mut director = WaveDirector {
        phase: WavePhase::Intermission,
        wave_index: 0,
        seconds_remaining: 0.5,
        ..Default::default()
    };

    advance_intermission(&mut director, &schedule, 0.5);

    assert_eq!(director.phase, WavePhase::Active);
    assert_eq!(director.wave_index, 1);
    assert_eq!(director.monsters_remaining, schedule.waves[1].size);
}

#[test]
fn final_wave_completes_after_its_rest() {
    let schedule: WaveScheduleConfig =
        serde_json::from_str(include_str!("../../assets/config/survival_waves.json"))
            .expect("survival schedule JSON should parse");
    let mut director = WaveDirector {
        phase: WavePhase::Intermission,
        wave_index: 19,
        seconds_remaining: 0.5,
        ..Default::default()
    };

    advance_intermission(&mut director, &schedule, 0.5);

    assert_eq!(director.phase, WavePhase::Complete);
    assert!(director.status_text().contains("ALL 20 WAVES COMPLETE"));
}
