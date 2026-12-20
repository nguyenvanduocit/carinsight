//! Schema 1. Only the typed read requests below can cross from a profile to the adapter.
use crate::elm::{EcuMessage, Request};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

mod runtime;
pub use runtime::*;

/// Optional compatibility for local archives created before VIN-scoped storage.
pub const LEGACY_VIN: &str = match option_env!("CARINSIGHT_LEGACY_VIN") {
    Some(vin) => vin,
    None => "",
};
pub const MAX_BYTES: usize = 256 * 1024;
pub fn valid_vin(s: &str) -> bool {
    s.len() == 17
        && s.bytes().all(|b| {
            b.is_ascii_digit() || (b.is_ascii_uppercase() && !matches!(b, b'I' | b'O' | b'Q'))
        })
}
fn check(ok: bool, reason: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(reason.into()) }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub schema: u32,
    pub min_app: u32,
    pub id: String,
    pub version: u64,
    #[serde(rename = "match")]
    pub matching: Matching,
    pub adapter: AdapterConfig,
    pub signals: Vec<Signal>,
    pub trip: Trip,
    pub log: Log,
    pub widgets: Vec<Widget>,
    pub grid: Grid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Matching {
    pub vins: Vec<String>,
    #[serde(flatten)]
    pub hints: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterConfig {
    pub protocol: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trip {
    pub running: Condition,
    pub end_after_s: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub signal: String,
    pub above: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Log {
    pub layout: String,
    pub columns: Vec<Column>,
    #[serde(default)]
    pub roles: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub signal: String,
    pub csv: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    pub columns: u16,
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub title: String,
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub widget: String,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub signal: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<String>,
    #[serde(flatten)]
    pub options: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Signal {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<Query>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dec: Option<Decoder>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rate: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub gps: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub calc: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(flatten)]
    pub options: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "svc", deny_unknown_fields)]
pub enum Query {
    #[serde(rename = "01")]
    Current { pid: String },
    #[serde(rename = "09")]
    Info { pid: String },
    #[serde(rename = "22")]
    Did { hdr: String, did: String },
}
fn hex(s: &str, n: usize) -> Result<u16, String> {
    check(
        s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid hex field",
    )?;
    u16::from_str_radix(s, 16).map_err(|e| e.to_string())
}
impl Query {
    pub fn request(&self) -> Result<(u16, Request), String> {
        match self {
            Self::Current { pid } => Ok((
                0x7e0,
                Request::Mode01 {
                    pid: hex(pid, 2)? as u8,
                },
            )),
            Self::Info { pid } => Ok((
                0x7e0,
                Request::Mode09 {
                    pid: hex(pid, 2)? as u8,
                },
            )),
            Self::Did { hdr, did } => {
                let h = hex(hdr, 3)?;
                check(
                    (0x700..=0x7f7).contains(&h) && h != 0x7df,
                    "invalid physical header",
                )?;
                Ok((h, Request::ReadDid { did: hex(did, 4)? }))
            }
        }
    }
}
fn one() -> f64 {
    1.0
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decoder {
    #[serde(default)]
    pub bix: usize,
    pub len: usize,
    #[serde(default)]
    pub signed: bool,
    #[serde(default = "one")]
    pub mul: f64,
    #[serde(default = "one")]
    pub div: f64,
    #[serde(default)]
    pub add: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub if_bit: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub null_above: Option<f64>,
}
impl Decoder {
    pub fn decode(&self, data: &[u8]) -> Option<f64> {
        if let Some(bit) = self.if_bit
            && (*data.first()? & 1u8.checked_shl(bit.into())?) == 0
        {
            return None;
        }
        let end = self.bix.checked_add(self.len)?;
        if end > data.len() * 8 || !(1..=64).contains(&self.len) {
            return None;
        }
        let mut raw = 0i128;
        for i in self.bix..end {
            raw = raw * 2 + i128::from((data.get(i / 8)? >> (7 - i % 8)) & 1);
        }
        if self.signed && raw >= 1i128 << (self.len - 1) {
            raw -= 1i128 << self.len;
        }
        if self.null_above.is_some_and(|n| raw as f64 >= n) {
            return None;
        }
        let v = raw as f64 * self.mul / self.div + self.add;
        v.is_finite().then_some(v)
    }
}
impl Signal {
    pub fn decode(&self, msg: &EcuMessage) -> Option<f64> {
        let (h, r) = self.req.as_ref()?.request().ok()?;
        if msg.header?.raw() != h + 8 {
            return None;
        }
        let bytes = match (r, msg.payload.as_slice()) {
            (Request::Mode01 { pid }, [0x41, p, d @ ..])
            | (Request::Mode09 { pid }, [0x49, p, d @ ..])
                if *p == pid =>
            {
                d
            }
            (Request::ReadDid { did }, [0x62, a, b, d @ ..])
                if u16::from_be_bytes([*a, *b]) == did =>
            {
                d
            }
            _ => return None,
        };
        self.dec.as_ref()?.decode(bytes)
    }
    pub fn label(&self, n: f64) -> Option<&str> {
        self.options.get("table")?.get(n.to_string())?.as_str()
    }
    fn validate(&self) -> Result<(), String> {
        check(
            self.options
                .get("adapter")
                .is_none_or(|v| v.as_str() == Some("voltage")),
            "unknown adapter field",
        )?;
        check(
            [
                self.options.get("adapter").and_then(Value::as_str) == Some("voltage"),
                self.req.is_some(),
                !self.calc.is_empty(),
                !self.gps.is_empty(),
            ]
            .into_iter()
            .filter(|v| *v)
            .count()
                == 1,
            "expected one source",
        )?;
        check(
            self.req.is_some() == self.dec.is_some(),
            "missing or extra decoder",
        )?;
        if let (Some(q), Some(d)) = (&self.req, &self.dec) {
            let (_, r) = q.request()?;
            let max = match r {
                Request::Mode01 { pid } => crate::catalog::data_len(pid).unwrap_or(4093),
                Request::ReadDid { .. } => 4092,
                _ => 4093,
            };
            check(
                (1..=64).contains(&d.len)
                    && d.bix.saturating_add(d.len) <= max * 8
                    && d.if_bit.is_none_or(|b| b < 8)
                    && d.div != 0.0,
                "invalid decoder",
            )?;
            check(
                matches!(self.rate.as_str(), "row" | "slow" | "every_30s"),
                "invalid rate",
            )?;
        }
        check(
            matches!(self.gps.as_str(), "" | "latitude" | "longitude"),
            "bad GPS field",
        )?;
        let arity = match self.calc.as_str() {
            "" => 0,
            "scale" | "lookup" | "derivative" | "moving_average" => 1,
            "difference" | "power_ps" | "ratio" => 2,
            _ => return Err("unknown calculation".into()),
        };
        check(self.args.len() == arity, "bad calculation arguments")?;
        if self.calc == "lookup" {
            check(
                self.options
                    .get("table")
                    .and_then(Value::as_object)
                    .is_some_and(|m| m.values().all(Value::is_string)),
                "invalid lookup",
            )?;
        }
        if self.calc == "moving_average" {
            check(
                self.options
                    .get("window")
                    .and_then(Value::as_u64)
                    .is_some_and(|v| (1..=120).contains(&v)),
                "invalid window",
            )?;
        }
        Ok(())
    }
}

impl Profile {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        check(bytes.len() <= MAX_BYTES, "profile exceeds 256 KiB")?;
        let p: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        p.validate()?;
        Ok(p)
    }
    pub fn key(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }
    pub fn matches(&self, vin: &str) -> bool {
        self.matching.vins.iter().any(|v| v == vin)
    }
    pub fn header(&self) -> String {
        format!(
            "\u{feff}Time, {}\n",
            self.log
                .columns
                .iter()
                .map(|c| c.csv.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
    pub fn validate(&self) -> Result<(), String> {
        check(
            self.schema == 1
                && self.min_app <= 3
                && self.version > 0
                && self.adapter.protocol == "can11_500k",
            "unsupported schema, app version or adapter",
        )?;
        check(
            (1..=96).contains(&self.id.len())
                && self.id.starts_with(|c: char| c.is_ascii_alphanumeric())
                && self
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "bad profile id",
        )?;
        check(
            !self.matching.vins.is_empty() && self.matching.vins.iter().all(|v| valid_vin(v)),
            "invalid VIN assignment",
        )?;
        check(
            (1..=600).contains(&self.trip.end_after_s),
            "invalid trip timeout",
        )?;
        check(self.signals.len() <= 1024, "too many signals")?;
        let mut signals = BTreeMap::new();
        for s in &self.signals {
            check(
                !s.id.is_empty() && signals.insert(s.id.as_str(), s).is_none(),
                "duplicate or empty signal",
            )?;
            s.validate().map_err(|e| format!("{}: {e}", s.id))?;
        }
        fn depth<'a>(
            id: &'a str,
            signals: &BTreeMap<&str, &'a Signal>,
            cache: &mut BTreeMap<&'a str, usize>,
            level: usize,
        ) -> Result<usize, String> {
            check(level <= 8, "cyclic or deep dependency")?;
            if let Some(n) = cache.get(id) {
                return Ok(*n);
            }
            let mut n = 0;
            for dep in &signals
                .get(id)
                .ok_or_else(|| format!("unknown signal {id}"))?
                .args
            {
                n = n.max(1 + depth(dep, signals, cache, level + 1)?);
            }
            check(n <= 8, "deep dependency")?;
            cache.insert(id, n);
            Ok(n)
        }
        let mut cache = BTreeMap::new();
        for id in signals.keys() {
            depth(id, &signals, &mut cache, 0)?;
        }
        let known = |id: &str| signals.contains_key(id);
        check(known(&self.trip.running.signal), "missing trip signal")?;
        let mut names = BTreeSet::new();
        check(
            (1..=128).contains(&self.log.columns.len())
                && self.log.columns.iter().all(|c| {
                    known(&c.signal)
                        && !c.csv.trim().is_empty()
                        && c.csv.trim() == c.csv
                        && !c.csv.contains([',', '\n', '\r'])
                        && names.insert(&c.csv)
                }),
            "invalid log columns",
        )?;
        check(
            self.log.roles.iter().all(|(role, v)| {
                if role == "gear_code" {
                    known(v)
                } else {
                    self.log.columns.iter().any(|c| &c.signal == v)
                }
            }),
            "role not logged",
        )?;
        check(
            self.log.layout == "custom"
                || self.log.layout == "obd_fusion_ranger"
                    && self.header() == crate::row::csv_header(),
            "invalid CSV layout",
        )?;
        check(
            (1..=64).contains(&self.widgets.len())
                && (1..=16).contains(&self.grid.pages.len())
                && (1..=12).contains(&self.grid.columns),
            "invalid grid size",
        )?;
        let mut widgets = BTreeSet::new();
        for w in &self.widgets {
            check(
                w.series.len()
                    <= if matches!(w.kind.as_str(), "canvas" | "draw") {
                        7
                    } else {
                        3
                    }
                    && w.series.iter().all(|id| known(id) && id != &w.signal)
                    && w.series.iter().collect::<BTreeSet<_>>().len() == w.series.len(),
                "unknown or duplicate series",
            )?;
            if let Some(bg) = w.options.get("background") {
                check(
                    bg.as_str().and_then(crate::studio::rgb).is_some(),
                    "invalid widget background",
                )?;
            }
            match w.kind.as_str() {
                "draw" => {
                    check(self.min_app >= 3, "draw requires min_app 3")?;
                    crate::draw::Program::compile(w)?;
                }
                "canvas" => {
                    check(self.min_app >= 2, "canvas requires min_app 2")?;
                    crate::studio::layers(w)?;
                }
                "scatter" => check(w.series.len() == 1, "scatter needs one Y series")?,
                "multi_line" | "comparison" => {
                    check(!w.series.is_empty(), "missing comparison series")?
                }
                _ => check(w.series.is_empty(), "unexpected extra series")?,
            }
            if let Some(window) = w.options.get("window_s") {
                check(
                    window.as_u64().is_some_and(|v| (1..=120).contains(&v)),
                    "invalid widget history window",
                )?;
            }
            if let Some(bands) = w.options.get("bands") {
                check(
                    bands.as_array().is_some_and(|list| {
                        list.len() <= 16
                            && list.iter().all(|b| {
                                b.get("from").and_then(Value::as_f64).is_some()
                                    && matches!(
                                        b.get("color").and_then(Value::as_str),
                                        Some("amber" | "red" | "green")
                                    )
                            })
                    }),
                    "invalid bands",
                )?;
            }
            for key in ["min", "max", "target"] {
                check(
                    w.options.get(key).is_none_or(Value::is_number),
                    "invalid axis or target",
                )?;
            }

            if let (Some(lo), Some(hi)) = (
                w.options.get("min").and_then(Value::as_f64),
                w.options.get("max").and_then(Value::as_f64),
            ) {
                check(lo < hi, "invalid gauge range")?;
            }
            check(
                !w.id.is_empty()
                    && widgets.insert(&w.id)
                    && known(&w.signal)
                    && crate::layout::TYPES.contains(&w.kind.as_str()),
                "invalid widget",
            )?;
        }
        for (index, page) in self.grid.pages.iter().enumerate() {
            let mut occupied = BTreeSet::new();
            check(
                !page.cells.is_empty() && page.cells.len() <= 64,
                "invalid page",
            )?;
            let mut draw_count = 0;
            for c in &page.cells {
                if self
                    .widgets
                    .iter()
                    .any(|w| w.id == c.widget && w.kind == "draw")
                {
                    draw_count += 1;
                    check(
                        draw_count <= 4 && c.h <= 16,
                        "at most 4 draw widgets per page, each up to 16 rows",
                    )?;
                }
                check(
                    widgets.contains(&c.widget)
                        && c.w > 0
                        && c.h > 0
                        && c.x.saturating_add(c.w) <= self.grid.columns
                        && c.y.saturating_add(c.h) <= 64,
                    "invalid grid cell",
                )?;
                for x in c.x..c.x + c.w {
                    for y in c.y..c.y + c.h {
                        check(occupied.insert((x, y)), "overlapping cells")?;
                    }
                }
            }
            check(
                self.plan(index, true, true).len() <= 40,
                "too many requests per row",
            )?;
        }
        Ok(())
    }
}
