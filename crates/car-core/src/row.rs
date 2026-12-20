//! One sample, the trip CSV (OBD Fusion's format, with the [`LOG`] columns only), and the columns computed from
//! other columns.

use chrono::{NaiveDateTime, Timelike};

use crate::catalog::{CHANNELS, LOG, REFERENCE_TORQUE_NM, col};

const BOM: &str = "\u{feff}";
const TIME_FORMAT: &str = "%m/%d/%Y %I:%M:%S";

/// One sample: local time and one value per entry of [`CHANNELS`] (`None` = no reading).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub time: NaiveDateTime,
    pub values: Vec<Option<f64>>,
}

impl Row {
    pub fn empty(time: NaiveDateTime) -> Row {
        Row {
            time,
            values: vec![None; CHANNELS.len()],
        }
    }

    pub fn get(&self, index: usize) -> Option<f64> {
        self.values.get(index).copied().flatten()
    }

    pub fn set(&mut self, index: usize, value: Option<f64>) {
        if let Some(slot) = self.values.get_mut(index) {
            *slot = value;
        }
    }

    /// This row with only the [`LOG`] columns kept: what a trip stores, writes and uploads.
    #[must_use]
    pub fn logged(&self) -> Row {
        let mut out = Row::empty(self.time);
        for &i in &LOG {
            out.set(i, self.get(i));
        }
        out
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CsvError {
    #[error("line {line}: {reason}")]
    Line { line: usize, reason: String },
}

/// The header line as OBD Fusion writes it (BOM, `Time`, then the column names, separated by `, `), for the [`LOG`]
/// columns.
pub fn csv_header() -> String {
    let mut s = String::from(BOM);
    s.push_str("Time");
    for ch in LOG.iter().filter_map(|&i| CHANNELS.get(i)) {
        s.push_str(", ");
        s.push_str(ch.column);
    }
    s.push('\n');
    s
}

/// `12/19/2026 10:13:06.5050 AM`: local time, 12-hour clock, four decimal places.
pub fn format_time(t: NaiveDateTime) -> String {
    let tenth_ms = t.nanosecond() / 100_000;
    format!(
        "{}.{:04} {}",
        t.format(TIME_FORMAT),
        tenth_ms.min(9999),
        t.format("%p")
    )
}

pub fn parse_time(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s.trim(), "%m/%d/%Y %I:%M:%S%.f %p").ok()
}

/// One data line under [`csv_header`]: the [`LOG`] values separated by `,` (no space, as OBD Fusion writes rows),
/// missing values empty.
pub fn format_row(row: &Row) -> String {
    let mut s = format_time(row.time);
    for v in LOG.iter().map(|&i| row.get(i)) {
        s.push(',');
        if let Some(v) = v {
            // As OBD Fusion writes them: single precision, shortest form (85.490196, not 85.49019607843137).
            #[allow(clippy::cast_possible_truncation)]
            s.push_str(&(v as f32).to_string());
        }
    }
    s.push('\n');
    s
}

/// Rows of a CSV in this format (OBD Fusion's or ours). Columns are matched to [`CHANNELS`] by header name, so
/// older OBD Fusion layouts load too; columns not in the catalog are dropped, catalog columns absent from the file
/// stay `None`. A line with more values than the header is an error.
pub fn parse_csv(text: &str) -> Result<Vec<Row>, CsvError> {
    let mut lines = text.trim_start_matches(BOM).lines().enumerate();
    let header: Vec<Option<usize>> = lines
        .next()
        .map(|(_, l)| {
            l.split(',')
                .skip(1)
                .map(|name| CHANNELS.iter().position(|c| c.column == name.trim()))
                .collect()
        })
        .unwrap_or_default();
    let mut rows = Vec::new();
    for (i, line) in lines {
        if line.trim().is_empty() {
            continue;
        }
        let err = |reason: &str| CsvError::Line {
            line: i + 1,
            reason: reason.to_owned(),
        };
        let mut fields = line.split(',');
        let time = fields
            .next()
            .and_then(parse_time)
            .ok_or_else(|| err("bad time"))?;
        let mut row = Row::empty(time);
        for (n, field) in fields.enumerate() {
            let slot = header
                .get(n)
                .ok_or_else(|| err("more values than columns"))?;
            let field = field.trim();
            if let Some(index) = slot
                && !field.is_empty()
            {
                row.set(
                    *index,
                    Some(field.parse::<f64>().map_err(|_| err("bad number"))?),
                );
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

/// Fills Boost, RPM/speed ratio, Acceleration, Acceleration (Avg), Engine Torque and Engine Power.
///
/// `recent_accel` holds the previous acceleration values (oldest first) for the moving average.
/// Torque and power come from the PCM's actual torque (`01 62`) × reference torque, not from a vehicle-mass
/// estimate as OBD Fusion does.
pub fn fill_calculated(prev: Option<&Row>, recent_accel: &[f64], row: &mut Row) {
    let boost = match (row.get(col::MAP), row.get(col::BARO)) {
        (Some(map), Some(baro)) => Some(map - baro),
        _ => None,
    };
    row.set(col::BOOST, boost);

    let ratio = match (row.get(col::RPM), row.get(col::SPEED)) {
        (Some(rpm), Some(speed)) if speed > 0.0 => Some(round2(rpm / speed)),
        _ => None,
    };
    row.set(col::RPM_SPEED_RATIO, ratio);

    let accel = prev.and_then(|p| {
        let dt = (row.time - p.time).num_milliseconds() as f64 / 1000.0;
        match (p.get(col::SPEED), row.get(col::SPEED)) {
            (Some(v0), Some(v1)) if dt > 0.0 => Some((v1 - v0) / 3.6 / dt),
            _ => None,
        }
    });
    row.set(col::ACCEL, accel);
    let avg = accel.map(|a| {
        let sum: f64 = recent_accel.iter().sum::<f64>() + a;
        sum / (recent_accel.len() + 1) as f64
    });
    row.set(col::ACCEL_AVG, avg);

    let torque = row
        .get(col::TORQUE_PCT)
        .map(|pct| (pct * REFERENCE_TORQUE_NM / 100.0).max(0.0));
    row.set(col::TORQUE_NM, torque);
    let power = match (torque, row.get(col::RPM)) {
        // PS = N·m × rpm / 7023.5
        (Some(t), Some(rpm)) => Some(t * rpm / 7023.5),
        _ => None,
    };
    row.set(col::POWER_PS, power);
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// `YYYYMMDD_HHMMSS` of the trip's first row.
pub fn trip_id(start: NaiveDateTime) -> String {
    start.format("%Y%m%d_%H%M%S").to_string()
}

pub fn file_name(trip_id: &str) -> String {
    format!("CSVLog_{trip_id}.csv")
}
