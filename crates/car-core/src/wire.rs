//! What the phone sends the server while driving.

use serde::{Deserialize, Serialize};

use crate::row::{Row, format_time};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WireRow {
    pub time: String,
    pub values: Vec<Option<f64>>,
}

impl From<&Row> for WireRow {
    fn from(r: &Row) -> WireRow {
        WireRow {
            time: format_time(r.time),
            values: r.values.clone(),
        }
    }
}

/// Consecutive rows of one trip; `seq` is the index of the first row in the trip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveBatch {
    pub trip_id: String,
    pub seq: u64,
    pub rows: Vec<WireRow>,
}
