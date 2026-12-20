//! When to put a request on the car's bus while no trip runs. `ATRV` reads the voltage at the OBD port inside the
//! adapter and sends nothing to the car, so it is read every idle cycle; a CAN request is sent only when the car may
//! be awake. With the ignition off, traffic on the port can wake modules and drain the 12 V battery.

use std::time::Duration;

/// While the car stays silent, it is asked at most this often.
pub const QUIET_ASK_EVERY: Duration = Duration::from_secs(60);

/// At or above this the alternator is charging: the engine runs.
pub const CHARGING_V: f64 = 13.0;

/// A rise this large between two readings: the engine just started.
pub const RISE_V: f64 = 0.5;

/// What the idle loop knows before deciding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Idle {
    pub volts: Option<f64>,
    pub prev_volts: Option<f64>,
    /// The car answered the last request: the ignition is on.
    pub answered: bool,
    /// Time since the last request to the car; `None` before the first.
    pub since_ask: Option<Duration>,
}

/// True when the car should be asked now.
pub fn ask_car(idle: Idle) -> bool {
    idle.answered
        || idle.since_ask.is_none_or(|d| d >= QUIET_ASK_EVERY)
        || idle.volts.is_some_and(|v| v >= CHARGING_V)
        || idle
            .volts
            .zip(idle.prev_volts)
            .is_some_and(|(v, p)| v - p >= RISE_V)
}
