//! Each VIN owns a durable archive queue. Live data is best effort and never retried.
use crate::profiles::atomic;
use car_core::{
    profile::{LEGACY_VIN, valid_vin},
    queue::{ArchiveQueue, UploadAction},
    row::file_name,
    wire::{LiveBatch, WireRow},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pin {
    pub vin: String,
    pub trip_id: String,
    pub profile: String,
}
impl Pin {
    pub fn valid(&self) -> bool {
        valid_vin(&self.vin)
            && self.trip_id.len() == 15
            && self.trip_id.bytes().enumerate().all(|(i, b)| {
                if i == 8 {
                    b == b'_'
                } else {
                    b.is_ascii_digit()
                }
            })
    }
    pub fn marker(&self, dir: &Path) -> PathBuf {
        dir.join(format!("open-{}", self.trip_id))
    }
}
pub enum UploadMsg {
    Live {
        pin: Pin,
        seq: u64,
        row: WireRow,
        columns: std::sync::Arc<Vec<String>>,
    },
    TripDone(Pin),
}
pub const SERVER: &str = match option_env!("CARINSIGHT_SERVER") {
    Some(s) => s,
    None => "",
};
pub const APP_TOKEN: &str = match option_env!("CARINSIGHT_APP_TOKEN") {
    Some(s) => s,
    None => "",
};
const LEGACY: &str = match option_env!("CARINSIGHT_UPLOAD_TOKEN") {
    Some(s) => s,
    None => "",
};
pub struct Status {
    pub queued: usize,
    pub last_ok: Option<Instant>,
    pub error: Option<String>,
}

fn endpoint(vin: &str) -> Option<(String, &'static str)> {
    if SERVER.is_empty() || !valid_vin(vin) {
        return None;
    }
    if !APP_TOKEN.is_empty() {
        Some((format!("{SERVER}/v1/cars/{vin}"), APP_TOKEN))
    } else if vin == LEGACY_VIN && !LEGACY.is_empty() {
        Some((format!("{SERVER}/v1"), LEGACY))
    } else {
        None
    }
}
struct Queue {
    dir: PathBuf,
    path: PathBuf,
    items: ArchiveQueue,
    next: Instant,
    backoff: u64,
    blocked: bool,
    error: Option<String>,
}
impl Queue {
    fn open(root: &Path, vin: &str) -> Self {
        let dir = root.join("CsvLogs").join(vin);
        let path = if vin == LEGACY_VIN {
            root.join("queue.json")
        } else {
            dir.join("queue.json")
        };
        let items = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            dir,
            path,
            items,
            next: Instant::now(),
            backoff: 5,
            blocked: false,
            error: None,
        }
    }
    fn save(&self) -> bool {
        serde_json::to_vec(&self.items).is_ok_and(|b| atomic(&self.path, &b).is_ok())
    }
    fn flush(&mut self, vin: &str, agent: &ureq::Agent) -> bool {
        if Instant::now() < self.next || self.items.is_empty() && !self.blocked {
            return false;
        }
        let Some((base, token)) = endpoint(vin) else {
            return false;
        };
        if self.blocked {
            self.next = Instant::now() + Duration::from_secs(300);
            if !agent
                .get(format!("{base}/grant"))
                .header("authorization", format!("Bearer {token}"))
                .call()
                .is_ok_and(|r| r.status().is_success())
            {
                return false;
            }
            self.blocked = false;
            self.next = Instant::now();
        }
        let Some(action) = self.items.next() else {
            return false;
        };
        let (url, file) = match &action {
            UploadAction::PutCsv(id) => (
                format!("{base}/trips/{id}.csv"),
                self.dir.join(file_name(id)),
            ),
            UploadAction::PutSummary(id) => (
                format!("{base}/trips/{id}/summary"),
                self.dir.join(format!("{id}.summary.json")),
            ),
        };
        let result = std::fs::read(file)
            .ok()
            .and_then(|bytes| {
                agent
                    .put(url)
                    .header("authorization", format!("Bearer {token}"))
                    .send(&bytes[..])
                    .ok()
            })
            .map(|r| r.status());
        if result.is_some_and(|s| s.is_success()) {
            self.error = None;
            self.items.done(&action);
            self.save();
            self.backoff = 5;
            true
        } else {
            self.error = Some(result.map_or_else(
                || "Retry pending".to_owned(),
                |s| format!("HTTP {}", s.as_u16()),
            ));
            self.blocked = result.is_some_and(|s| s.as_u16() == 403);
            self.next = Instant::now() + Duration::from_secs(self.backoff);
            self.backoff = (self.backoff * 2).min(300);
            false
        }
    }
}
struct Live {
    pin: Pin,
    batch: LiveBatch,
    columns: std::sync::Arc<Vec<String>>,
}
impl Live {
    fn post(self, agent: &ureq::Agent) -> Option<u16> {
        let (base, token) = endpoint(&self.pin.vin)?;
        let mut body = serde_json::to_value(&self.batch).ok()?;
        if !APP_TOKEN.is_empty() {
            let obj = body.as_object_mut()?;
            obj.insert("profile".into(), self.pin.profile.into());
            obj.insert("vin".into(), self.pin.vin.into());
            obj.insert("columns".into(), serde_json::to_value(&*self.columns).ok()?);
        }
        let bytes = serde_json::to_vec(&body).ok()?;
        agent
            .post(format!("{base}/live"))
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .send(&bytes[..])
            .ok()
            .map(|r| r.status().as_u16())
    }
}

pub fn run(rx: Receiver<UploadMsg>, root: &Path, status: impl Fn(Status)) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut queues = BTreeMap::new();
    if valid_vin(LEGACY_VIN) {
        queues.insert(LEGACY_VIN.to_owned(), Queue::open(root, LEGACY_VIN));
    }
    for e in std::fs::read_dir(root.join("CsvLogs"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let vin = e.file_name().to_string_lossy().into_owned();
        if valid_vin(&vin) {
            queues.insert(vin.clone(), Queue::open(root, &vin));
        }
    }
    let mut live: Option<Live> = None;
    let mut last_live = Instant::now();
    let mut last_ok = None;
    loop {
        let mut send = None;
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(UploadMsg::Live {
                pin,
                seq,
                row,
                columns,
            }) if pin.valid() => {
                if let Some(b) = live.as_mut()
                    && b.pin == pin
                {
                    b.batch.rows.push(row)
                } else {
                    let batch = LiveBatch {
                        trip_id: pin.trip_id.clone(),
                        seq,
                        rows: vec![row],
                    };
                    send = live.replace(Live {
                        pin,
                        batch,
                        columns,
                    });
                }
            }
            Ok(UploadMsg::TripDone(pin)) if pin.valid() => {
                let q = queues
                    .entry(pin.vin.clone())
                    .or_insert_with(|| Queue::open(root, &pin.vin));
                q.items
                    .push_profile(pin.trip_id.clone(), pin.vin.clone(), pin.profile.clone());
                if q.save() {
                    let _ = std::fs::remove_file(pin.marker(&q.dir));
                    if pin.profile == "legacy" {
                        let _ = std::fs::remove_file(q.dir.join("open-trip"));
                    }
                }
                if live.as_ref().is_some_and(|b| b.pin == pin) {
                    send = live.take();
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
            _ => {}
        }
        if send.is_none() && last_live.elapsed() >= Duration::from_secs(10) {
            send = live.take();
            last_live = Instant::now();
        }
        if let Some(batch) = send {
            let q = queues
                .entry(batch.pin.vin.clone())
                .or_insert_with(|| Queue::open(root, &batch.pin.vin));
            if !q.blocked {
                match batch.post(&agent) {
                    Some(200..=299) => {
                        q.error = None;
                        last_ok = Some(Instant::now());
                    }
                    Some(403) => q.blocked = true,
                    Some(code) => q.error = Some(format!("HTTP {code}")),
                    None => q.error = Some("Upload unavailable".into()),
                }
            }
        }
        for (vin, q) in &mut queues {
            if q.flush(vin, &agent) {
                last_ok = Some(Instant::now());
            }
        }
        status(Status {
            queued: queues.values().map(|q| q.items.len()).sum(),
            last_ok,
            error: if queues.values().any(|q| q.blocked) {
                Some("Grant required".into())
            } else {
                queues.values().find_map(|q| q.error.clone())
            },
        });
    }
}
