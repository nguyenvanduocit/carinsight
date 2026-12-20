//! The car's slow-changing state, read with service 22: fuel and range, tyres, 12 V battery, oil, DPF, AdBlue, and
//! the engaged gear. DIDs and scaling are OBDb Ford-Ranger's, each checked against this car's live replies on
//! 2026-12-19 (docs/research/obdb-ranger-scan-2026-12-19.md). Screen only: a value is read while a page showing it
//! is on screen, and never logged.

use crate::elm::{EcuMessage, Header};

const PCM: u16 = 0x7E0;
const BCM: u16 = 0x726;

/// The engaged gear (PCM `22 1E1F`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gear {
    Park,
    /// 1 to 10.
    Forward(u8),
    /// A code OBDb does not name (reverse and neutral among them); shown raw until a drive maps it.
    Other(u8),
}

impl Gear {
    fn from_code(code: u8) -> Gear {
        match code {
            70 => Gear::Park,
            1..=10 => Gear::Forward(code),
            // Not in OBDb: this car's 6-speed reported it in sixth on 2026-12-20 (seen by the driver, unconfirmed
            // against the RPM/speed ratio; `gear-<trip>.txt` records every code to check it).
            129 => Gear::Forward(6),
            other => Gear::Other(other),
        }
    }
}

/// Tyres in the order the BCM numbers them.
pub const TYRES: [&str; 4] = ["Front left", "Front right", "Rear right", "Rear left"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Vehicle {
    pub fuel_pct: Option<f64>,
    /// Distance to empty as the cluster shows it.
    pub range_km: Option<f64>,
    /// In [`TYRES`] order.
    pub tyre_psi: [Option<f64>; 4],
    pub tyre_temp_c: Option<f64>,
    pub battery_soc_pct: Option<f64>,
    pub battery_v: Option<f64>,
    /// Positive while charging.
    pub battery_a: Option<f64>,
    pub oil_life_pct: Option<f64>,
    pub oil_km: Option<f64>,
    pub dpf_soot_pct: Option<f64>,
    /// OBDb names the unit litres; at 63.75 (raw 255, the byte's ceiling) on the first read it may be a "not
    /// available" value, so treat it as unconfirmed until it moves.
    pub adblue_l: Option<f64>,
    pub outdoor_c: Option<f64>,
    /// A/C refrigerant pressure (PCM `22 0604`, OBDb `RANGER_PCM_A_C_REFRIG_P`): 879 kPa idling on 2026-12-19.
    pub ac_kpa: Option<f64>,
    /// The raw byte of PCM `22 1E1F`; [`Vehicle::gear`] names it.
    pub gear_code: Option<u8>,
}

impl Vehicle {
    #[must_use]
    pub fn gear(&self) -> Option<Gear> {
        self.gear_code.map(Gear::from_code)
    }
}

/// One value of [`Vehicle`], to ask for it and to read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Car {
    Gear,
    FuelPct,
    RangeKm,
    OilLifePct,
    OilKm,
    DpfSootPct,
    AdBlueL,
    OutdoorC,
    AcKpa,
    TyreFrontLeft,
    TyreFrontRight,
    TyreRearRight,
    TyreRearLeft,
    TyreTempC,
    BatterySocPct,
    BatteryV,
    BatteryA,
}

impl Car {
    /// Its value in `v`; the gear has none as a number.
    #[must_use]
    pub fn get(self, v: &Vehicle) -> Option<f64> {
        match self {
            Car::Gear => None,
            Car::FuelPct => v.fuel_pct,
            Car::RangeKm => v.range_km,
            Car::OilLifePct => v.oil_life_pct,
            Car::OilKm => v.oil_km,
            Car::DpfSootPct => v.dpf_soot_pct,
            Car::AdBlueL => v.adblue_l,
            Car::OutdoorC => v.outdoor_c,
            Car::AcKpa => v.ac_kpa,
            Car::TyreFrontLeft => v.tyre_psi[0],
            Car::TyreFrontRight => v.tyre_psi[1],
            Car::TyreRearRight => v.tyre_psi[2],
            Car::TyreRearLeft => v.tyre_psi[3],
            Car::TyreTempC => v.tyre_temp_c,
            Car::BatterySocPct => v.battery_soc_pct,
            Car::BatteryV => v.battery_v,
            Car::BatteryA => v.battery_a,
        }
    }

    /// The gear changes within seconds and is asked with every row; the rest every half minute or so.
    #[must_use]
    pub fn every_row(self) -> bool {
        self == Car::Gear
    }

    /// The module header and DID that answer it; every [`Car`] has one in [`FIELDS`].
    #[must_use]
    pub fn request(self) -> Option<(u16, u16)> {
        FIELDS
            .iter()
            .find(|f| f.car == self)
            .map(|f| (f.header, f.did))
    }
}

/// Where one value lives and how to read the bytes after `62 DID`.
struct Field {
    car: Car,
    header: u16,
    did: u16,
    read: fn(&mut Vehicle, Option<&[u8]>),
}

fn byte(d: &[u8], i: usize) -> Option<f64> {
    d.get(i).map(|&b| f64::from(b))
}

fn word(d: &[u8]) -> Option<f64> {
    match d {
        [a, b, ..] => Some(f64::from(u16::from_be_bytes([*a, *b]))),
        _ => None,
    }
}

const FIELDS: [Field; 17] = [
    Field {
        car: Car::Gear,
        header: PCM,
        did: 0x1E1F,
        read: |v, d| v.gear_code = d.and_then(|d| d.first()).copied(),
    },
    Field {
        car: Car::FuelPct,
        header: PCM,
        did: 0xF42F,
        read: |v, d| v.fuel_pct = d.and_then(|d| byte(d, 0)).map(|a| a * 100.0 / 255.0),
    },
    Field {
        car: Car::RangeKm,
        header: PCM,
        did: 0x4195,
        read: |v, d| v.range_km = d.and_then(word).map(|w| w / 10.0),
    },
    Field {
        car: Car::OilLifePct,
        header: PCM,
        did: 0x054B,
        read: |v, d| v.oil_life_pct = d.and_then(|d| byte(d, 0)),
    },
    Field {
        car: Car::OilKm,
        header: PCM,
        did: 0x0542,
        read: |v, d| v.oil_km = d.and_then(word),
    },
    Field {
        car: Car::DpfSootPct,
        header: PCM,
        did: 0x0579,
        read: |v, d| v.dpf_soot_pct = d.and_then(word),
    },
    Field {
        car: Car::AdBlueL,
        header: PCM,
        did: 0x0487,
        read: |v, d| v.adblue_l = d.and_then(|d| byte(d, 0)).map(|a| a / 4.0),
    },
    Field {
        car: Car::OutdoorC,
        header: PCM,
        did: 0xDD05,
        read: |v, d| v.outdoor_c = d.and_then(|d| byte(d, 0)).map(|a| a - 40.0),
    },
    Field {
        car: Car::AcKpa,
        header: PCM,
        did: 0x0604,
        read: |v, d| v.ac_kpa = d.and_then(word),
    },
    Field {
        car: Car::TyreFrontLeft,
        header: BCM,
        did: 0x2813,
        read: |v, d| v.tyre_psi[0] = d.and_then(word).map(|w| w / 20.0),
    },
    Field {
        car: Car::TyreFrontRight,
        header: BCM,
        did: 0x2814,
        read: |v, d| v.tyre_psi[1] = d.and_then(word).map(|w| w / 20.0),
    },
    Field {
        car: Car::TyreRearRight,
        header: BCM,
        did: 0x2815,
        read: |v, d| v.tyre_psi[2] = d.and_then(word).map(|w| w / 20.0),
    },
    Field {
        car: Car::TyreRearLeft,
        header: BCM,
        did: 0x2816,
        read: |v, d| v.tyre_psi[3] = d.and_then(word).map(|w| w / 20.0),
    },
    // Byte 6; 255 is "no reading" (OBDb nullmax 215 °C).
    Field {
        car: Car::TyreTempC,
        header: BCM,
        did: 0x280B,
        read: |v, d| {
            v.tyre_temp_c = d
                .and_then(|d| byte(d, 6))
                .filter(|&a| a < 255.0)
                .map(|a| a - 40.0)
        },
    },
    Field {
        car: Car::BatterySocPct,
        header: BCM,
        did: 0x4028,
        read: |v, d| v.battery_soc_pct = d.and_then(|d| byte(d, 0)),
    },
    Field {
        car: Car::BatteryV,
        header: BCM,
        did: 0x402A,
        read: |v, d| v.battery_v = d.and_then(|d| byte(d, 0)).map(|a| a / 20.0 + 6.0),
    },
    Field {
        car: Car::BatteryA,
        header: BCM,
        did: 0x402B,
        read: |v, d| v.battery_a = d.and_then(|d| byte(d, 0)).map(|a| a - 127.0),
    },
];

/// Folds the reply to `22 did` sent to `header` into `v`. No answer (or a negative one) clears that value, so the
/// screen never shows a stale reading as current.
pub fn apply(v: &mut Vehicle, header: u16, did: u16, msgs: &[EcuMessage]) {
    let Some(field) = FIELDS.iter().find(|f| f.header == header && f.did == did) else {
        return;
    };
    let response = Header::new(header).map(Header::response);
    let [hi, lo] = did.to_be_bytes();
    let data = msgs.iter().find_map(|m| match m.payload.as_slice() {
        [0x62, h, l, data @ ..]
            if *h == hi && *l == lo && (m.header.is_none() || m.header == response) =>
        {
            Some(data)
        }
        _ => None,
    });
    (field.read)(v, data);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(header: u16, payload: &[u8]) -> Vec<EcuMessage> {
        vec![EcuMessage {
            header: Header::new(header).map(Header::response),
            payload: payload.to_vec(),
        }]
    }

    /// Replies this car gave on 2026-12-19, engine idling in Park, decoded to what the scan reported.
    #[test]
    fn decodes_the_live_scan() {
        let mut v = Vehicle::default();
        apply(
            &mut v,
            0x7E0,
            0xF42F,
            &reply(0x7E0, &[0x62, 0xF4, 0x2F, 0x13]),
        );
        apply(
            &mut v,
            0x7E0,
            0x4195,
            &reply(0x7E0, &[0x62, 0x41, 0x95, 0x04, 0x3C]),
        );
        apply(
            &mut v,
            0x726,
            0x2813,
            &reply(0x726, &[0x62, 0x28, 0x13, 0x02, 0xAE]),
        );
        apply(
            &mut v,
            0x726,
            0x402B,
            &reply(0x726, &[0x62, 0x40, 0x2B, 0x91]),
        );
        apply(
            &mut v,
            0x7E0,
            0x1E1F,
            &reply(0x7E0, &[0x62, 0x1E, 0x1F, 0x46]),
        );
        apply(
            &mut v,
            0x7E0,
            0x0604,
            &reply(0x7E0, &[0x62, 0x06, 0x04, 0x03, 0x6F]),
        );
        assert_eq!(v.fuel_pct.map(|f| (f * 1000.0).round()), Some(7451.0));
        assert_eq!(v.range_km, Some(108.4));
        assert_eq!(v.tyre_psi[0], Some(34.3));
        assert_eq!(v.battery_a, Some(18.0));
        assert_eq!(v.gear(), Some(Gear::Park));
        assert_eq!(v.ac_kpa, Some(879.0));
        // A negative reply clears the value rather than keeping the old one.
        apply(&mut v, 0x7E0, 0xF42F, &reply(0x7E0, &[0x7F, 0x22, 0x31]));
        assert_eq!(v.fuel_pct, None);
    }
}
