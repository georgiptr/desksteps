use crate::statistics::coverage::*;
use chrono::{DateTime, Utc};

fn at(second: i64) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-10-13T09:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
        + chrono::Duration::seconds(second)
}
fn reading(second: i64, steps: u32, elapsed: u32) -> Reading {
    Reading {
        utc: at(second),
        connection: "a".into(),
        ordered: true,
        timed: true,
        steps: Some(steps),
        elapsed: Some(elapsed),
        stopped: false,
    }
}
fn bound(steps: i64) -> Option<Option<Gap>> {
    Some(Some(Gap { steps }))
}

#[test]
fn close_ordered_timed_readings_on_one_connection_have_no_gap() {
    assert_eq!(gap(&reading(0, 0, 0), &reading(1, 2, 1)), None);
    assert_eq!(gap(&reading(0, 0, 0), &reading(5, 7, 5)), None);
}

#[test]
fn breaks_are_bounded_by_the_step_counter_whatever_their_length() {
    let prev = reading(0, 100, 50);
    // Steps credited without walking time, such as right after Pause.
    let untimed = Reading {
        timed: false,
        ..reading(1, 102, 51)
    };
    assert_eq!(gap(&prev, &untimed), bound(2));
    let unordered = Reading {
        ordered: false,
        ..reading(1, 103, 51)
    };
    assert_eq!(gap(&prev, &unordered), bound(3));
    let reconnected = Reading {
        connection: "b".into(),
        ..reading(2, 110, 55)
    };
    assert_eq!(gap(&prev, &reconnected), bound(10));
    // Hours later with the same workout: only the step difference counts.
    assert_eq!(gap(&prev, &reading(7200, 199, 3000)), bound(99));
    // An earlier wall clock is never treated as continuous.
    assert_eq!(gap(&reading(5, 0, 0), &reading(0, 0, 0)), bound(0));
    // Without a workout clock the step counter alone decides.
    let clockless = Reading {
        elapsed: None,
        ..reading(30, 130, 0)
    };
    assert_eq!(gap(&prev, &clockless), bound(30));
}

#[test]
fn a_new_workout_counts_only_its_own_steps_after_a_confirmed_stop() {
    let stopped = Reading {
        stopped: true,
        ..reading(0, 900, 600)
    };
    assert_eq!(gap(&stopped, &reading(9000, 5, 10)), bound(5));
    // A decreased clock alone is also a new workout.
    assert_eq!(gap(&stopped, &reading(200, 950, 3)), bound(950));
    assert_eq!(gap(&reading(0, 900, 600), &reading(200, 5, 10)), Some(None));
}

#[test]
fn missing_steps_cannot_bound_a_gap() {
    let prev = reading(0, 10, 10);
    let stepless = Reading {
        steps: None,
        ..reading(30, 10, 20)
    };
    assert_eq!(gap(&prev, &stepless), Some(None));
    assert_eq!(gap(&stepless, &reading(60, 20, 30)), Some(None));
}

#[test]
fn every_gap_must_hide_at_most_the_step_limit() {
    let g = |steps| Some(Gap { steps });
    assert_eq!(GAP_STEPS, 100);
    assert!(tiny(&[g(100), g(100), g(100), g(0)]));
    assert!(!tiny(&[g(0), g(101)]));
    assert!(!tiny(&[g(0), None]));
    assert!(tiny(&[]));
}
