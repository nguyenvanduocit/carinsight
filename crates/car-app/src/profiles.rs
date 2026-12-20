//! Offline-first profile storage. Only the logger owns activation; the network thread only returns candidates.
use crate::upload::{APP_TOKEN, SERVER};
use car_core::profile::{MAX_BYTES, Profile, valid_vin};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

pub fn starter() -> Result<Profile, String> {
    let mut p = Profile::parse(include_bytes!(env!("CARINSIGHT_BUNDLED_PROFILE")))?;
    p.id = "bootstrap-starter".into();
    Ok(p)
}

pub fn generic(vin: &str, pids: &[u8]) -> Result<Profile, String> {
    let mut signals = vec![];
    let mut cols = vec![];
    let mut widgets = vec![];
    let mut cells = vec![];
    for (pid, id, title, unit, len, div, add) in [
        (12, "rpm", "RPM", "rpm", 16, 4, 0),
        (13, "speed", "Speed", "km/h", 8, 1, 0),
        (5, "coolant", "Coolant", "°C", 8, 1, -40),
        (11, "map", "Manifold", "kPa", 8, 1, 0),
        (15, "intake", "Intake", "°C", 8, 1, -40),
        (16, "maf", "Air flow", "g/s", 16, 100, 0),
    ] {
        if !pids.contains(&pid) {
            continue;
        }
        let i = signals.len();
        signals.push(json!({"id":id,"req":{"svc":"01","pid":format!("{pid:02X}")},"rate":"row","unit":unit,"dec":{"len":len,"div":div,"add":add}}));
        cols.push(json!({"signal":id,"csv":format!("{title} ({unit})")}));
        widgets.push(json!({"id":id,"signal":id,"type":"number","title":title}));
        cells.push(json!({"widget":id,"x":i%2,"y":i/2,"w":1,"h":1}));
    }
    if signals.is_empty() {
        return Err("No supported standard PIDs".into());
    }
    let running = if pids.contains(&12) {
        "rpm"
    } else if pids.contains(&13) {
        "speed"
    } else {
        "voltage"
    };
    if running == "voltage" {
        signals.push(json!({"id":"voltage","adapter":"voltage","unit":"V"}));
    }
    let mask = pids
        .iter()
        .filter(|i| **i <= 32 && **i > 0)
        .fold(0u32, |a, i| a | (1u32 << (32 - i)));
    let profile = json!({"schema":1,"min_app":1,"version":1,"id":format!("generic-{mask:08x}"),"match":{"vins":[vin]},
 "adapter":{"protocol":"can11_500k"},"signals":signals,"log":{"layout":"custom","columns":cols},
 "widgets":widgets,"grid":{"columns":2,"pages":[{"title":"OBD II","cells":cells}]},
 "trip":{"running":{"signal":running,"above":if running=="voltage"{12.99}else{0.}},"end_after_s":60}});
    Profile::parse(profile.to_string().as_bytes())
}

pub fn atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("new");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}
pub struct Cache {
    dir: PathBuf,
    vin: String,
}
impl Cache {
    pub fn new(root: &Path, vin: &str) -> Self {
        Self {
            dir: root.join("profiles").join(vin),
            vin: vin.into(),
        }
    }
    pub fn read(&self, key: &str) -> Option<Profile> {
        if !valid_vin(&self.vin)
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-@".contains(&b))
            || !key.contains('@')
        {
            return None;
        }
        let p = Profile::parse(&std::fs::read(self.dir.join(format!("{key}.json"))).ok()?).ok()?;
        (p.key() == key && p.matches(&self.vin)).then_some(p)
    }
    pub fn current(&self, name: &str) -> Option<Profile> {
        if let Ok(key) = std::fs::read_to_string(self.dir.join(name))
            && let Some(p) = self.read(&key)
        {
            return Some(p);
        }
        if name != "active" || !valid_vin(&self.vin) {
            return None;
        }
        // Recover the last usable revision even if the active pointer or its file was damaged.
        let mut saved: Vec<_> = std::fs::read_dir(&self.dir)
            .ok()?
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .collect();
        saved.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
        saved
            .iter()
            .find_map(|e| self.read(e.path().file_stem()?.to_str()?))
    }
    pub fn stage(&self, p: &Profile) -> Result<(), String> {
        if !p.matches(&self.vin) || !valid_vin(&self.vin) {
            return Err("Wrong VIN".into());
        }
        if self
            .current("active")
            .is_some_and(|active| active.id == p.id && active.version > p.version)
        {
            return Err("Stale profile".into());
        }
        let key = p.key();
        let bytes = serde_json::to_vec(p).map_err(|e| e.to_string())?;
        Profile::parse(&bytes)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        if let Some(existing) = self.read(&key) {
            if existing != *p {
                return Err("Profile version collision".into());
            }
        } else {
            atomic(&self.dir.join(format!("{key}.json")), &bytes).map_err(|e| e.to_string())?;
        }
        atomic(&self.dir.join("pending"), key.as_bytes()).map_err(|e| e.to_string())
    }
    pub fn activate(&self) -> Option<Profile> {
        let p = self.current("pending")?;
        std::fs::rename(self.dir.join("pending"), self.dir.join("active")).ok()?;
        // Open trips and queued archives keep their own snapshots beside the CSV.
        let mut files: Vec<_> = std::fs::read_dir(&self.dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
            .collect();
        files.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
        for old in files.iter().skip(5) {
            if old.path() != self.dir.join(format!("{}.json", p.key())) {
                let _ = std::fs::remove_file(old.path());
            }
        }
        Some(p)
    }
}

pub type Fetch = Receiver<Result<Option<Profile>, String>>;
pub fn fetch(vin: String, key: Option<String>) -> Option<Fetch> {
    if APP_TOKEN.is_empty() || SERVER.is_empty() || !valid_vin(&vin) {
        return None;
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let load = || -> Result<Option<Profile>, String> {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(5)))
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .into();
            let mut req = agent
                .get(format!("{SERVER}/v1/profiles/match?vin={vin}"))
                .header("authorization", format!("Bearer {APP_TOKEN}"));
            if let Some(k) = key {
                req = req.header("if-none-match", format!("\"{k}\""));
            }
            let mut res = req.call().map_err(|_| "Profile offline")?;
            match res.status().as_u16() {
                204 | 304 | 404 => Ok(None),
                200 => {
                    let bytes = res
                        .body_mut()
                        .with_config()
                        .limit(MAX_BYTES as u64)
                        .read_to_vec()
                        .map_err(|_| "Profile download failed")?;
                    let p = Profile::parse(&bytes)?;
                    if !p.matches(&vin)
                        || p.id.starts_with("bootstrap-")
                        || p.id.starts_with("generic-")
                    {
                        return Err("Invalid profile assignment".into());
                    }
                    Ok(Some(p))
                }
                code => Err(format!("Profile HTTP {code}")),
            }
        };
        let _ = tx.send(load());
    });
    Some(rx)
}
