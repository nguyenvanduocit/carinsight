#![allow(clippy::unwrap_used)]

use std::time::Duration;

use car_core::trip::{TripEvent, TripState, step};
use chrono::NaiveDate;

fn run(readings: &[(u64, Option<f64>)]) -> Vec<TripEvent> {
    let wall = NaiveDate::from_ymd_opt(2026, 12, 19)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap();
    let mut state = TripState::Idle;
    let mut events = Vec::new();
    for &(secs, rpm) in readings {
        let (next, event) = step(state, rpm, Duration::from_secs(secs), wall);
        state = next;
        events.extend(event);
    }
    events
}

#[test]
fn key_off_ends_the_trip_when_the_engine_stops_answering() {
    // Driving, then the ignition is switched off: `01 0C` gets NO DATA, not 0.
    let events = run(&[
        (0, Some(800.0)),
        (10, Some(1500.0)),
        (20, None),
        (50, None),
        (81, None),
    ]);
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(matches!(events.last(), Some(TripEvent::Ended { .. })));
}

#[test]
fn a_short_dropout_does_not_end_the_trip() {
    let events = run(&[
        (0, Some(800.0)),
        (10, None),
        (30, Some(900.0)),
        (75, Some(900.0)),
    ]);
    assert_eq!(events.len(), 1, "{events:?}");
}
