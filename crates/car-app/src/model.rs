use car_core::profile::{Profile, Values};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;

/// Where the link to the car stands.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Link {
    /// No adapter yet: Bluetooth is scanning or waiting for the remembered one.
    #[default]
    Searching,
    /// The adapter is connected and being set up.
    Connecting,
    /// The adapter answers but the car does not (ignition off).
    CarOff,
    /// This car answers.
    Connected,
    /// The adapter dropped at this moment; Bluetooth reconnects by itself.
    Lost(Instant),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AdapterStats {
    pub requests: u64,
    pub timeouts: u64,
    pub last_reply: Option<Instant>,
    pub latency_ms: u128,
    pub restarts: u64,
    pub batch_rests: u64,
}

/// What the screen shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    /// The latest detail behind [`Link`], as the adapter or the logger worded it.
    pub status: String,
    pub link: Link,
    pub logging: bool,
    pub adapter: AdapterStats,
    pub profile_check: Option<(Instant, String)>,
    pub voltage: Option<String>,
    pub trip: Option<(String, Option<f64>, usize)>,
    pub profile: Option<Arc<Profile>>,
    pub vin: Option<String>,
    pub values: Values,
    pub history: BTreeMap<String, VecDeque<(Instant, f64)>>,
    pub track: VecDeque<(f64, f64)>,
}

pub struct Need {
    pub page: usize,
}
