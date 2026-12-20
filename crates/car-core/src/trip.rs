//! When a trip starts and ends: RPM > 0 starts one; RPM = 0 or no answer for 60 s ends it (with the key off the
//! engine computer stops answering, so a missing reading counts as 0 during a trip).

use std::time::Duration;

use chrono::NaiveDateTime;

use crate::row::trip_id;

pub const END_AFTER: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TripState {
    Idle,
    Driving {
        trip_id: String,
        zero_since: Option<Duration>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TripEvent {
    Started { trip_id: String },
    Ended { trip_id: String },
}

/// `now` is a monotonic clock; `wall` names a new trip.
pub fn step(
    state: TripState,
    rpm: Option<f64>,
    now: Duration,
    wall: NaiveDateTime,
) -> (TripState, Option<TripEvent>) {
    step_with_timeout(state, rpm, now, wall, END_AFTER)
}

pub fn step_with_timeout(
    state: TripState,
    rpm: Option<f64>,
    now: Duration,
    wall: NaiveDateTime,
    timeout: Duration,
) -> (TripState, Option<TripEvent>) {
    match (state, rpm) {
        (TripState::Idle, Some(r)) if r > 0.0 => {
            let id = trip_id(wall);
            (
                TripState::Driving {
                    trip_id: id.clone(),
                    zero_since: None,
                },
                Some(TripEvent::Started { trip_id: id }),
            )
        }
        (TripState::Driving { trip_id, .. }, Some(r)) if r > 0.0 => (
            TripState::Driving {
                trip_id,
                zero_since: None,
            },
            None,
        ),
        (
            TripState::Driving {
                trip_id,
                zero_since,
            },
            _,
        ) => {
            let since = zero_since.unwrap_or(now);
            if now.saturating_sub(since) >= timeout {
                (TripState::Idle, Some(TripEvent::Ended { trip_id }))
            } else {
                (
                    TripState::Driving {
                        trip_id,
                        zero_since: Some(since),
                    },
                    None,
                )
            }
        }
        (state, _) => (state, None),
    }
}
