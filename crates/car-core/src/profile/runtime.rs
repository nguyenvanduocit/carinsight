use super::*;
use crate::elm::{Header, Pids};
impl Profile {
    pub fn plan(&self, page: usize, slow: bool, rare: bool) -> Vec<(Header, Request)> {
        let seen = self.selected(page);
        let mut pids = Vec::new();
        let mut plan = Vec::new();
        for s in self.signals.iter().filter(|s| seen.contains(s.id.as_str())) {
            if s.rate == "slow" && !slow || s.rate == "every_30s" && !rare {
                continue;
            }
            let Some((h, r)) = s.req.as_ref().and_then(|q| q.request().ok()) else {
                continue;
            };
            let Some(header) = Header::new(h) else {
                continue;
            };
            if let Request::Mode01 { pid } = r
                && crate::catalog::data_len(pid).is_some()
            {
                if !pids.contains(&pid) {
                    pids.push(pid)
                }
            } else if !plan.contains(&(header, r)) {
                plan.push((header, r));
            }
        }

        plan.extend(
            pids.chunks(Pids::MAX)
                .filter_map(Pids::new)
                .map(|p| (Header::from_raw(0x7e0), Request::Mode01Many(p))),
        );
        plan.sort_by_key(|(h, _)| *h);
        plan
    }
}

use crate::row::Row;
use chrono::NaiveDateTime;
use std::collections::VecDeque;
pub type Values = BTreeMap<String, f64>;

/// Current readings plus bounded history for calculated channels. Reset when the profile or trip changes.
#[derive(Default)]
pub struct Runtime {
    pub values: Values,
    last: Option<NaiveDateTime>,
    windows: BTreeMap<String, VecDeque<f64>>,
}

impl Profile {
    pub fn selected(&self, page: usize) -> BTreeSet<&str> {
        let mut todo: Vec<_> = self.log.columns.iter().map(|c| c.signal.as_str()).collect();
        todo.push(&self.trip.running.signal);
        if let Some(p) = self.grid.pages.get(page) {
            for w in self
                .widgets
                .iter()
                .filter(|w| p.cells.iter().any(|c| c.widget == w.id))
            {
                todo.push(&w.signal);
                todo.extend(w.series.iter().map(String::as_str));
            }
        }
        if let Some(id) = self.log.roles.get("gear_code") {
            todo.push(id);
        }
        let mut seen = BTreeSet::new();
        while let Some(id) = todo.pop() {
            if seen.insert(id)
                && let Some(s) = self.signals.iter().find(|s| s.id == id)
            {
                todo.extend(s.args.iter().map(String::as_str));
            }
        }
        seen
    }
    pub fn ranger_layout(&self) -> bool {
        self.log.layout == "obd_fusion_ranger"
    }
    pub fn columns(&self) -> Vec<String> {
        if self.ranger_layout() {
            crate::catalog::CHANNELS
                .iter()
                .map(|s| s.column.to_owned())
                .collect()
        } else {
            self.log.columns.iter().map(|c| c.csv.clone()).collect()
        }
    }
    pub fn row(&self, time: NaiveDateTime, v: &Values) -> Row {
        let mut row = Row::empty(time);
        if !self.ranger_layout() {
            row.values.resize(self.log.columns.len(), None);
        }
        for (i, c) in self.log.columns.iter().enumerate() {
            let slot = if self.ranger_layout() {
                crate::catalog::LOG.get(i).copied().unwrap_or(i)
            } else {
                i
            };
            row.set(slot, v.get(&c.signal).copied());
        }
        row
    }
    pub fn format_row(&self, row: &Row) -> String {
        if self.ranger_layout() {
            return crate::row::format_row(row);
        }
        let mut csv = crate::row::format_time(row.time);
        for v in &row.values {
            csv.push(',');
            if let Some(n) = v {
                csv.push_str(&n.to_string());
            }
        }
        csv.push('\n');
        csv
    }
    pub fn parse_rows(&self, text: &str) -> Option<Vec<Row>> {
        if self.ranger_layout() {
            return crate::row::parse_csv(text).ok();
        }
        let mut lines = text.lines();
        if lines.next()? != self.header().trim_end() {
            return None;
        }
        lines
            .map(|line| {
                let mut fields = line.split(',');
                let time = crate::row::parse_time(fields.next()?)?;
                let values: Vec<_> = fields
                    .map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite()))
                    .collect();
                (values.len() == self.log.columns.len()).then_some(Row { time, values })
            })
            .collect()
    }
    pub fn summary(&self, id: &str, rows: &[Row]) -> Option<crate::summary::TripSummary> {
        if self.ranger_layout() {
            return crate::summary::summarize(id, rows);
        }
        let role = |key: &str| {
            self.log
                .roles
                .get(key)
                .and_then(|s| self.log.columns.iter().position(|c| &c.signal == s))
                .unwrap_or(usize::MAX)
        };
        crate::summary::summarize_columns(
            id,
            rows,
            &self.columns(),
            role("odometer"),
            role("latitude"),
            role("longitude"),
        )
    }
}

pub struct Sample<'a> {
    pub page: usize,
    pub messages: &'a [EcuMessage],
    pub now: NaiveDateTime,
    pub gps: Option<(f64, f64)>,
    pub slow: bool,
    pub rare: bool,
    pub voltage: Option<f64>,
}
impl Runtime {
    pub fn sample(&mut self, p: &Profile, sample: Sample<'_>) {
        let Sample {
            page,
            messages,
            now,
            gps,
            slow,
            rare,
            voltage,
        } = sample;
        let selected = p.selected(page);
        let previous = std::mem::take(&mut self.values);
        let dt = self
            .last
            .map(|t| (now - t).num_milliseconds() as f64 / 1000.0);
        self.last = Some(now);
        let mut pending = Vec::new();
        for s in p
            .signals
            .iter()
            .filter(|s| selected.contains(s.id.as_str()))
        {
            if !s.calc.is_empty() {
                pending.push(s);
                continue;
            }
            let v = match s.gps.as_str() {
                _ if s.options.contains_key("adapter") => voltage,
                "latitude" => gps.map(|g| g.0),
                "longitude" => gps.map(|g| g.1),
                _ if (s.rate == "slow" && !slow) || (s.rate == "every_30s" && !rare) => {
                    previous.get(&s.id).copied()
                }
                _ => messages.iter().find_map(|m| s.decode(m)),
            };
            if let Some(v) = v {
                self.values.insert(s.id.clone(), v);
            }
        }
        for _ in 0..8 {
            let before = pending.len();
            pending.retain(|s| {
                let Some(a) = s.args.first().and_then(|k| self.values.get(k)).copied() else {
                    return true;
                };
                let b = s.args.get(1).and_then(|k| self.values.get(k)).copied();
                if s.args.len() == 2 && b.is_none() {
                    return true;
                }
                let opt = |key: &str| s.options.get(key).and_then(Value::as_f64);
                let k = opt("k").unwrap_or(1.);
                let v = match s.calc.as_str() {
                    "lookup" => Some(a),
                    "scale" => Some((a * k).max(opt("floor").unwrap_or(f64::NEG_INFINITY))),
                    "difference" => b.map(|b| a - b),
                    "ratio" => b.filter(|b| *b > 0.).map(|b| {
                        let f = 10f64.powf(opt("decimals").unwrap_or(2.).clamp(0., 10.));
                        (a / b * f).round() / f
                    }),
                    "power_ps" => b.map(|b| a * b / 7023.5),
                    "derivative" => dt
                        .filter(|d| *d > 0.)
                        .and_then(|d| Some((a - previous.get(s.args.first()?)?) * k / d)),
                    "moving_average" => {
                        let win = self.windows.entry(s.id.clone()).or_default();
                        win.push_back(a);
                        if win.len() > opt("window").unwrap_or(1.) as usize {
                            win.pop_front();
                        }
                        Some(win.iter().sum::<f64>() / win.len() as f64)
                    }
                    _ => None,
                };
                if let Some(v) = v.filter(|x| x.is_finite()) {
                    self.values.insert(s.id.clone(), v);
                }
                false
            });
            if pending.len() == before || pending.is_empty() {
                break;
            }
        }
    }
}
