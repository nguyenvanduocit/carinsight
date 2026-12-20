//! One trip in a few hundred bytes: what an AI reads before deciding to download a whole CSV.

use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

use crate::catalog::{CHANNELS, col};
use crate::row::Row;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelStats {
    pub column: String,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TripSummary {
    pub trip_id: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub odometer_start_km: Option<f64>,
    pub odometer_end_km: Option<f64>,
    pub distance_km: Option<f64>,
    pub duration_s: i64,
    pub rows: u32,
    pub gps_start: Option<(f64, f64)>,
    pub gps_end: Option<(f64, f64)>,
    pub channels: Vec<ChannelStats>,
}

/// Odometer ≤ 0 and GPS (0, 0) are OBD Fusion's way of writing "no reading", so they are skipped, and so is a row
/// that is all zeros apart from GPS (OBD Fusion's placeholder before the first reading; barometric pressure is never 0) from the
/// channel statistics.
pub fn summarize(trip_id: &str, rows: &[Row]) -> Option<TripSummary> {
    let names: Vec<_> = CHANNELS.iter().map(|c| c.column.to_owned()).collect();
    summarize_columns(
        trip_id,
        rows,
        &names,
        col::ODOMETER,
        col::LATITUDE,
        col::LONGITUDE,
    )
}

pub fn summarize_columns(
    trip_id: &str,
    rows: &[Row],
    names: &[String],
    odo_idx: usize,
    lat: usize,
    lon: usize,
) -> Option<TripSummary> {
    let first = rows.first()?;
    let last = rows.last()?;
    let odo: Vec<f64> = rows
        .iter()
        .filter_map(|r| r.get(odo_idx))
        .filter(|&v| v > 0.0)
        .collect();
    let gps: Vec<(f64, f64)> = rows
        .iter()
        .filter_map(|r| Some((r.get(lat)?, r.get(lon)?)))
        .filter(|&(la, lo)| la != 0.0 || lo != 0.0)
        .collect();
    let odometer_start_km = odo.first().copied();
    let odometer_end_km = odo.last().copied();
    let readings: Vec<&Row> = rows
        .iter()
        .filter(|r| {
            r.values
                .iter()
                .enumerate()
                .any(|(i, v)| i != lat && i != lon && v.is_some_and(|v| v != 0.0))
        })
        .collect();
    let channels = names
        .iter()
        .enumerate()
        .filter_map(|(i, ch)| {
            let vals: Vec<f64> = readings.iter().filter_map(|r| r.get(i)).collect();
            let count = u32::try_from(vals.len()).ok().filter(|&c| c > 0)?;
            Some(ChannelStats {
                column: ch.clone(),
                min: vals.iter().copied().fold(f64::INFINITY, f64::min),
                max: vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                mean: vals.iter().sum::<f64>() / f64::from(count),
                count,
            })
        })
        .collect();
    Some(TripSummary {
        trip_id: trip_id.to_owned(),
        start: first.time,
        end: last.time,
        odometer_start_km,
        odometer_end_km,
        distance_km: odometer_start_km
            .zip(odometer_end_km)
            .map(|(a, b)| ((b - a) * 10.0).round() / 10.0),
        duration_s: (last.time - first.time).num_seconds(),
        rows: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        gps_start: gps.first().copied(),
        gps_end: gps.last().copied(),
        channels,
    })
}
