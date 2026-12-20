//! The 41 data columns OBD Fusion logs for this car (after `Time`), in its order, and where each one comes from.

use crate::elm::{EcuMessage, Header, Pids, Request};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpsField {
    Latitude,
    Longitude,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// OBD Mode 01, asked of the PCM (`7E0`, answers on `7E8`).
    Mode01 {
        pid: u8,
    },
    /// UDS `22` to `header`, answer on `header + 8`.
    Did {
        header: Header,
        did: u16,
    },
    /// Computed from other columns in [`crate::row::fill_calculated`].
    Calculated,
    Gps(GpsField),
    /// No verified source yet: always empty.
    None,
}

/// Decodes the data bytes after the PID or DID.
pub type Decode = fn(&[u8]) -> Option<f64>;

/// How often a channel is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    /// Every row: it moves within a second (RPM, speed, pedal, pressures).
    EveryRow,
    /// Every [`SLOW_EVERY`]; rows in between repeat the last reading. Temperatures, barometric pressure, odometer.
    Slow,
}

/// How often [`Rate::Slow`] channels are asked.
pub const SLOW_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Debug, Clone, Copy)]
pub struct Channel {
    pub column: &'static str,
    pub source: Source,
    pub rate: Rate,
    decode: Decode,
}

impl Channel {
    const fn slow(self) -> Channel {
        Channel {
            rate: Rate::Slow,
            ..self
        }
    }
}

/// Header the Mode 01 requests go to: the PCM only, so the TCM does not answer too.
pub const PCM: u16 = 0x7E0;

fn a(d: &[u8]) -> Option<f64> {
    d.first().map(|&x| f64::from(x))
}
fn ab(d: &[u8]) -> Option<f64> {
    Some(f64::from(u16::from_be_bytes([*d.first()?, *d.get(1)?])))
}
fn abcd(d: &[u8]) -> Option<f64> {
    Some(f64::from(u32::from_be_bytes([
        *d.first()?,
        *d.get(1)?,
        *d.get(2)?,
        *d.get(3)?,
    ])))
}
/// Unsigned 16-bit big-endian at `i`.
fn u16_at(d: &[u8], i: usize) -> Option<f64> {
    Some(f64::from(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?])))
}
/// Signed 16-bit big-endian at `i`.
fn i16_at(d: &[u8], i: usize) -> Option<f64> {
    Some(f64::from(i16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?])))
}
fn byte_at(d: &[u8], i: usize) -> Option<f64> {
    d.get(i).map(|&x| f64::from(x))
}
/// `value` only when bit `bit` of byte A (the PID's support bits) is set: an unsupported field holds filler.
fn if_supported(d: &[u8], bit: u8, value: Option<f64>) -> Option<f64> {
    d.first().filter(|&&a| a & (1 << bit) != 0).and(value)
}
fn none(_: &[u8]) -> Option<f64> {
    None
}

const fn m01(column: &'static str, pid: u8, decode: Decode) -> Channel {
    Channel {
        column,
        source: Source::Mode01 { pid },
        rate: Rate::EveryRow,
        decode,
    }
}
const fn did(column: &'static str, header: u16, did: u16, decode: Decode) -> Channel {
    Channel {
        column,
        source: Source::Did {
            header: Header::from_raw(header),
            did,
        },
        rate: Rate::EveryRow,
        decode,
    }
}
const fn unknown(column: &'static str) -> Channel {
    Channel {
        column,
        source: Source::None,
        rate: Rate::EveryRow,
        decode: none,
    }
}
const fn calc(column: &'static str) -> Channel {
    Channel {
        column,
        source: Source::Calculated,
        rate: Rate::EveryRow,
        decode: none,
    }
}

/// Index of a column in [`CHANNELS`] and in [`crate::row::Row::values`].
pub mod col {
    pub const COOLANT: usize = 0;
    pub const MAP: usize = 1;
    pub const RPM: usize = 2;
    pub const SPEED: usize = 3;
    pub const INTAKE_AIR: usize = 4;
    pub const MAF: usize = 5;
    pub const BARO: usize = 6;
    pub const LOAD: usize = 7;
    pub const PEDAL: usize = 8;
    pub const OIL: usize = 10;
    pub const TORQUE_PCT: usize = 12;
    pub const RPM_SPEED_RATIO: usize = 24;
    pub const FUEL_RATE: usize = 25;
    pub const ODOMETER: usize = 26;
    pub const EGT_2: usize = 28;
    pub const TFT: usize = 33;
    pub const BOOST: usize = 34;
    pub const ACCEL: usize = 35;
    pub const ACCEL_AVG: usize = 36;
    pub const POWER_PS: usize = 37;
    pub const TORQUE_NM: usize = 38;
    pub const LATITUDE: usize = 39;
    pub const LONGITUDE: usize = 40;
}

/// Engine reference torque reported by the PCM (`22 F463`, 2026-12-19).
pub const REFERENCE_TORQUE_NM: f64 = 420.0;

/// The columns every trip logs: read on every row (or every [`SLOW_EVERY`]) and written to the CSV. A channel not
/// listed is read only while a page that shows it is on screen, and never logged. The calculated columns need
/// MAP, baro, RPM, speed and torque %; the trip summary needs the odometer and GPS.
pub const LOG: [usize; 23] = [
    col::RPM,
    col::SPEED,
    col::MAP,
    col::BARO,
    col::COOLANT,
    col::OIL,
    col::INTAKE_AIR,
    col::TORQUE_PCT,
    col::PEDAL,
    col::LOAD,
    col::MAF,
    col::FUEL_RATE,
    col::EGT_2,
    col::TFT,
    col::ODOMETER,
    col::BOOST,
    col::RPM_SPEED_RATIO,
    col::ACCEL,
    col::ACCEL_AVG,
    col::POWER_PS,
    col::TORQUE_NM,
    col::LATITUDE,
    col::LONGITUDE,
];

pub static CHANNELS: [Channel; 41] = [
    m01("Engine coolant temperature (°C)", 0x05, |d| {
        a(d).map(|x| x - 40.0)
    })
    .slow(),
    m01("Intake manifold absolute pressure (kPa)", 0x0B, a),
    m01("Engine RPM (RPM)", 0x0C, |d| ab(d).map(|x| x / 4.0)),
    m01("Vehicle speed (km/h)", 0x0D, a),
    m01("Intake air temperature (°C)", 0x0F, |d| {
        a(d).map(|x| x - 40.0)
    })
    .slow(),
    m01("Mass air flow rate (g/s)", 0x10, |d| {
        ab(d).map(|x| x / 100.0)
    }),
    m01("Barometric pressure (kPa)", 0x33, a).slow(),
    m01("Absolute load value (%)", 0x43, |d| {
        ab(d).map(|x| x * 100.0 / 255.0)
    }),
    m01("Accelerator pedal position D (%)", 0x49, |d| {
        a(d).map(|x| x * 100.0 / 255.0)
    }),
    m01("Fuel rail pressure (absolute) (kPa)", 0x59, |d| {
        ab(d).map(|x| x * 10.0)
    }),
    m01("Engine oil temperature (°C)", 0x5C, |d| {
        a(d).map(|x| x - 40.0)
    })
    .slow(),
    m01("Fuel injection timing (deg)", 0x5D, |d| {
        ab(d).map(|x| x / 128.0 - 210.0)
    }),
    m01("Actual engine - percent torque (%)", 0x62, |d| {
        a(d).map(|x| x - 125.0)
    }),
    // 01 69: A = support bits (0–2 EGR A, 3–5 EGR B), B..D = EGR A, E..G = EGR B (commanded, actual, error).
    m01("Actual EGR B duty cycle/position (%)", 0x69, |d| {
        if_supported(d, 4, byte_at(d, 5).map(|x| x * 100.0 / 255.0))
    }),
    m01("EGR B error (%)", 0x69, |d| {
        if_supported(d, 5, byte_at(d, 6).map(|x| x * 100.0 / 128.0 - 100.0))
    }),
    // 01 7A: A = support bits (0 delta, 1 inlet, 2 outlet), then delta (signed), inlet, outlet, each /100 kPa.
    m01("DPF bank 1 delta pressure (kPa)", 0x7A, |d| {
        if_supported(d, 0, i16_at(d, 1).map(|x| x / 100.0))
    }),
    m01("DPF bank 1 inlet pressure (kPa)", 0x7A, |d| {
        if_supported(d, 1, u16_at(d, 3).map(|x| x / 100.0))
    }),
    m01("DPF bank 1 outlet pressure (kPa)", 0x7A, |d| {
        if_supported(d, 2, u16_at(d, 5).map(|x| x / 100.0))
    }),
    // ABS. Whole degrees (raw is always a multiple of 10), unlike the 0.1° pinion angle.
    did("Steering Wheel Angle (deg)", 0x760, 0x3302, |d| {
        u16_at(d, 0).map(|x| x / 10.0 - 780.0)
    }),
    unknown("Pull Drift Compensation Value (N•m)"),
    unknown("Steering Pinion Angle (deg)"),
    did(
        "Steering Shaft Torque Sensor #2 (N•m)",
        0x730,
        0x330C,
        |d| a(d).map(|x| x / 10.0 - 12.7),
    ),
    // Tracks MAP (r 0.93 over 65 samples, 2026-12-19); values are multiples of 1/128 kPa like OBD Fusion's.
    did(
        "Turbocharger/Supercharger Boost Pressure A - Desired (kPa)",
        0x7E0,
        0x0466,
        |d| u16_at(d, 0).map(|x| x / 128.0),
    ),
    did(
        "Fuel Pressure Sensor B - Absolute Pressure - Raw (kPa)",
        0x7E0,
        0x0548,
        |d| i16_at(d, 0).map(|x| x * 0.5),
    ),
    calc("Engine Speed - Vehicle Speed Ratio (RPM/(km/h))"),
    m01("Fuel Rate - Engine Fuel Rate (g/s)", 0x9D, |d| {
        u16_at(d, 0).map(|x| x / 50.0)
    }),
    m01("Vehicle Odometer (km)", 0xA6, |d| abcd(d).map(|x| x / 10.0)).slow(),
    unknown(
        "Diesel Particulate Filter (DPF) System Percentage of the Maximum Soot Loading - Inferred Closed Loop (%)",
    ),
    // 01 78: A = support bits (0–3 sensors 1–4), then sensors 1–4, each /10 − 40 °C.
    m01(
        "Exhaust Gas Temperature (EGT) Bank 1 - Exhaust Gas Temperature Bank 1 Sensor 2 (°C)",
        0x78,
        |d| if_supported(d, 1, u16_at(d, 3).map(|x| x / 10.0 - 40.0)),
    ),
    m01(
        "Exhaust Gas Temperature (EGT) Bank 1 - Exhaust Gas Temperature Bank 1 Sensor 3 (°C)",
        0x78,
        |d| if_supported(d, 2, u16_at(d, 5).map(|x| x / 10.0 - 40.0)),
    ),
    // 01 69 B (commanded EGR A); 01 71 B (commanded VGT A). Both follow OBD Fusion's values across the RPM range.
    m01("EGR Valve Position - Desired (%)", 0x69, |d| {
        if_supported(d, 0, byte_at(d, 1).map(|x| x * 100.0 / 255.0))
    }),
    m01(
        "Turbocharger/Supercharger Wastegate A - Commanded (%)",
        0x71,
        |d| if_supported(d, 0, byte_at(d, 1).map(|x| x * 100.0 / 255.0)),
    ),
    unknown(
        "Progression of Turbocharger/Supercharger A Compressor Coking Protection Strategy To Reduce Maximum Power Output - Strategy Position (100% = Coking Strategy Has Progressed To Its Maximum Authority For Reducing Maximum Power Output) (%)",
    ),
    did(
        "Raw Transmission Fluid Temperature (TFT) (°C)",
        0x7E1,
        0x1E1C,
        |d| i16_at(d, 0).map(|x| x / 16.0),
    )
    .slow(),
    calc("Boost (kPa)"),
    calc("Acceleration (m/s²)"),
    calc("Acceleration (Avg) (m/s²)"),
    calc("Engine Power (PS)"),
    calc("Engine Torque (N•m)"),
    Channel {
        column: "Latitude (deg)",
        source: Source::Gps(GpsField::Latitude),
        rate: Rate::EveryRow,
        decode: none,
    },
    Channel {
        column: "Longitude (deg)",
        source: Source::Gps(GpsField::Longitude),
        rate: Rate::EveryRow,
        decode: none,
    },
];

/// The value of `channel` in `msg`, if `msg` is this channel's reply.
pub fn decode(channel: &Channel, msg: &EcuMessage) -> Option<f64> {
    match channel.source {
        Source::Mode01 { pid } => {
            let expected = Header::new(PCM).map(Header::response);
            if msg.header.is_some() && msg.header != expected {
                return None;
            }
            match msg.payload.as_slice() {
                [0x41, p, data @ ..] if *p == pid => (channel.decode)(data),
                _ => None,
            }
        }
        Source::Did { header, did } => {
            if msg.header.is_some() && msg.header != Some(header.response()) {
                return None;
            }
            let [hi, lo] = did.to_be_bytes();
            match msg.payload.as_slice() {
                [0x62, h, l, data @ ..] if *h == hi && *l == lo => (channel.decode)(data),
                _ => None,
            }
        }
        Source::Calculated | Source::Gps(_) | Source::None => None,
    }
}

/// Data bytes after `41 pid` for the PIDs in [`CHANNELS`]: what this PCM sent (`69`, `71`, `78`, `7A` measured in the
/// probe logs of 2026-12-19) or J1979's fixed size. A multi-PID reply can only be split with these.
pub(crate) fn data_len(pid: u8) -> Option<usize> {
    match pid {
        0x05 | 0x0B | 0x0D | 0x0F | 0x33 | 0x49 | 0x5C | 0x62 => Some(1),
        0x0C | 0x10 | 0x43 | 0x59 | 0x5D => Some(2),
        0x9D | 0xA6 => Some(4),
        0x71 => Some(6),
        0x69 | 0x7A => Some(7),
        0x78 => Some(9),
        _ => None,
    }
}

/// Splits one ECU's answer to a multi-PID request into one `41 pid data` message per PID, so [`decode`] reads it
/// like a single-PID answer. `None` unless every byte is accounted for by a PID that was asked (each at most once)
/// with a known length: a wrong length would shift every value after it, so such a reply is dropped whole.
pub fn split_mode01(msg: &EcuMessage, asked: &[u8]) -> Option<Vec<EcuMessage>> {
    let mut rest = match msg.payload.as_slice() {
        [0x41, rest @ ..] if !rest.is_empty() => rest,
        _ => return None,
    };
    let mut out: Vec<EcuMessage> = Vec::new();
    while let [pid, after @ ..] = rest {
        let seen = out.iter().any(|m| m.payload.get(1) == Some(pid));
        if !asked.contains(pid) || seen {
            return None;
        }
        let len = data_len(*pid)?;
        let data = after.get(..len)?;
        let mut payload = vec![0x41, *pid];
        payload.extend_from_slice(data);
        out.push(EcuMessage {
            header: msg.header,
            payload,
        });
        rest = after.get(len..)?;
    }
    Some(out)
}

/// The requests that read `columns` (indexes into [`CHANNELS`]), each with the module header it must be sent to,
/// grouped by header. A source shared by several columns is asked once; Mode 01 PIDs are packed up to [`Pids::MAX`]
/// per request. [`Rate::Slow`] channels are included only when `slow_due`.
pub fn poll_plan(columns: &[usize], slow_due: bool) -> Vec<(Header, Request)> {
    let mut pids: Vec<u8> = Vec::new();
    let mut plan: Vec<(Header, Request)> = Vec::new();
    let wanted = columns.iter().filter_map(|&i| CHANNELS.get(i));
    for ch in wanted.filter(|ch| slow_due || ch.rate == Rate::EveryRow) {
        match ch.source {
            Source::Mode01 { pid } if !pids.contains(&pid) => pids.push(pid),
            Source::Did { header, did } if !plan.contains(&(header, Request::ReadDid { did })) => {
                plan.push((header, Request::ReadDid { did }));
            }
            _ => {}
        }
    }
    if let Some(pcm) = Header::new(PCM) {
        plan.extend(
            pids.chunks(Pids::MAX)
                .filter_map(Pids::new)
                .map(|p| (pcm, Request::Mode01Many(p))),
        );
    }
    plan.sort_by_key(|(h, _)| *h);
    plan
}
