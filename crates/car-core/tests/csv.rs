#![allow(clippy::unwrap_used)]
mod common;

use car_core::row::{csv_header, format_row, parse_csv, parse_time};
use car_core::summary::summarize;

fn fixture() -> String {
    std::fs::read_to_string(common::fixture_path("trip.csv")).unwrap()
}

#[test]
fn round_trip_and_summary() {
    let rows = parse_csv(&fixture()).unwrap();
    assert_eq!(rows.len(), 3);
    // Our files carry the logged columns only; reading one back gives the row's logged values.
    assert_eq!(
        parse_csv(&(csv_header() + &format_row(&rows[1]))).unwrap()[0],
        rows[1].logged()
    );
    let s = summarize("20260101_120000", &rows).unwrap();
    assert_eq!(s.odometer_start_km, Some(100.0));
    assert_eq!(s.odometer_end_km, Some(101.0));
    assert_eq!(s.distance_km, Some(1.0));
    assert_eq!(s.duration_s, 60);
    assert!(s.gps_start.is_some_and(|(la, _)| la > 10.0));
}

#[test]
fn time_at_noon_and_midnight() {
    let t = parse_time("12/19/2026 12:05:01.1234 AM").unwrap();
    assert_eq!(car_core::row::format_time(t), "12/19/2026 12:05:01.1234 AM");
    let t = parse_time("12/19/2026 01:05:01.1234 PM").unwrap();
    assert_eq!(car_core::row::format_time(t), "12/19/2026 01:05:01.1234 PM");
}
