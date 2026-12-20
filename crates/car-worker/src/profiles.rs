//! The `profiles` Durable Object: published profiles, which VIN gets which profile, which VINs the app may upload
//! for, and which cars have sent data.
//!
//! A published profile is never changed: each `POST` is checked with [`Profile::parse`], gets the next version
//! number for its id, and is stored as `p:<id>:<version>` (the chunk count) plus `p:<id>:<version>:<n>` (the JSON in
//! [`CHUNK_BYTES`] pieces, so no stored value nears the Durable Object value limit). Allocating the number is a
//! storage read only, so the object's input gate keeps two publishes from getting the same version; the chunks, the
//! new latest version and the assignments are written in one storage transaction, which stores all of them or none.
//!
//! A VIN is assigned to a profile id by that id's latest version listing it in `match.vins`; `match?vin=` returns that
//! latest version. `match.hint_wmi` only feeds `hints?vin=` for the owner; nothing is assigned from it.

use std::collections::BTreeMap;

use car_core::profile::{MAX_BYTES, Profile};
use serde_json::{Value, json};
use worker::{Env, ListOptions, Method, Request, Response, Result, State, Stub, durable_object};

use crate::{json_error, legacy_vin, valid_vin};

const ASSIGN_KEY: &str = "assign";
const GRANTS_KEY: &str = "grants";
const CARS_KEY: &str = "cars";
const LATEST_PREFIX: &str = "latest:";
/// Size of one stored piece of a profile's JSON.
const CHUNK_BYTES: usize = 64 * 1024;

/// Id prefixes the app uses for profiles it builds itself.
const RESERVED_PREFIXES: [&str; 2] = ["bootstrap-", "generic-"];

/// `{profile, width?, height?, scale?}` → [`car_core::layout::report`] for that screen (default an iPhone 15 at
/// 390×844 points, scale 3). Reads the input only; the profile does not have to pass the validator.
pub(crate) fn check_layout(input: &Value) -> std::result::Result<Value, String> {
    let profile = input
        .get("profile")
        .filter(|p| p.is_object())
        .ok_or("profile must be an object")?;
    let points = |key: &str, default: u32| match input.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or(format!("{key} must be a whole number")),
    };
    let scale = match input.get("scale") {
        None => 3.0,
        Some(v) => v.as_f64().ok_or("scale must be a number")?,
    };
    Ok(car_core::layout::report(
        profile,
        points("width", 390)?,
        points("height", 844)?,
        scale,
    ))
}

pub fn stub(env: &Env) -> Result<Stub> {
    env.durable_object("PROFILES")?
        .id_from_name("profiles")?
        .get_stub()
}

fn profile_key(id: &str, version: u64) -> String {
    format!("p:{id}:{version}")
}

/// `text` cut into pieces of at most [`CHUNK_BYTES`], each ending on a character boundary.
fn chunks(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(CHUNK_BYTES);
        while !rest.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        let (head, tail) = rest.split_at(end);
        out.push(head);
        rest = tail;
    }
    out
}

#[durable_object]
pub struct ProfileStore {
    state: State,
    legacy: Option<String>,
}

impl worker::DurableObject for ProfileStore {
    fn new(state: State, env: Env) -> Self {
        Self {
            state,
            legacy: legacy_vin(&env),
        }
    }

    async fn fetch(&self, mut req: Request) -> Result<Response> {
        let path = req.path();
        let url = req.url()?;
        let param = |k: &str| {
            url.query_pairs()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.into_owned())
        };
        let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        match (req.method(), segments.as_slice()) {
            (Method::Get, ["internal", "granted", vin]) => {
                if !self.grants().await?.iter().any(|g| g == vin) {
                    return json_error("vin not granted", 403);
                }
                self.seen(vin).await?;
                Response::ok("granted")
            }
            (Method::Get, ["internal", "cars"]) => {
                let mut cars: Vec<String> = self
                    .state
                    .storage()
                    .get(CARS_KEY)
                    .await?
                    .unwrap_or_default();
                if let Some(vin) = &self.legacy
                    && !cars.contains(vin)
                {
                    cars.push(vin.clone());
                }
                cars.sort();
                let list: Vec<Value> = cars
                    .iter()
                    .map(|v| json!({ "vin": v, "ranger": Some(v)==self.legacy.as_ref() }))
                    .collect();
                Response::from_json(&list)
            }
            (Method::Get, ["v1", "profiles", "match"]) => {
                let Some(vin) = param("vin").filter(|v| valid_vin(v)) else {
                    return json_error("vin must be a VIN", 400);
                };
                let assign = self.assignments().await?;
                let Some(id) = assign.get(&vin) else {
                    return json_error("no profile for vin", 404);
                };
                let Some(version) = self.latest(id).await? else {
                    return json_error("no profile for vin", 404);
                };
                self.serve(&req, id, version, "no-cache").await
            }
            (Method::Get, ["v1", "profiles", "hints"]) => {
                let Some(vin) = param("vin").filter(|v| valid_vin(v)) else {
                    return json_error("vin must be a VIN", 400);
                };
                let wmi = vin.get(..3).unwrap_or_default();
                let mut hints = Vec::new();
                for (id, version) in self.all_latest().await? {
                    let Some(text) = self.read_profile(&id, version).await? else {
                        continue;
                    };
                    let Ok(p) = serde_json::from_str::<Profile>(&text) else {
                        continue;
                    };
                    let listed = p
                        .matching
                        .hints
                        .get("hint_wmi")
                        .and_then(Value::as_array)
                        .is_some_and(|w| w.iter().any(|x| x.as_str() == Some(wmi)));
                    if listed {
                        hints.push(json!({ "id": id, "version": version, "assigned_vins": p.matching.vins }));
                    }
                }
                Response::from_json(&json!({ "vin": vin, "wmi": wmi, "hints": hints }))
            }
            (Method::Get, ["v1", "profiles", id, version]) => {
                let Ok(version) = version.parse::<u64>() else {
                    return json_error("no such profile", 404);
                };
                self.serve(&req, id, version, "private, max-age=31536000, immutable")
                    .await
            }
            (Method::Get, ["v1", "profiles"]) => {
                let profiles: Vec<Value> = self
                    .all_latest()
                    .await?
                    .into_iter()
                    .map(|(id, latest)| json!({ "id": id, "latest": latest, "versions": (1..=latest).collect::<Vec<_>>() }))
                    .collect();
                let mut assignments = BTreeMap::new();
                for (vin, id) in self.assignments().await? {
                    if let Some(v) = self.latest(&id).await? {
                        assignments.insert(vin, format!("{id}@{v}"));
                    }
                }
                Response::from_json(&json!({ "profiles": profiles, "assignments": assignments }))
            }
            (Method::Post, ["v1", "profiles"]) => {
                let reassign = param("reassign").is_some_and(|v| v == "1" || v == "true");
                let bytes = req.bytes().await?;
                self.publish(&bytes, reassign).await
            }
            (Method::Get, ["v1", "grants"]) => {
                Response::from_json(&json!({ "app": self.grants().await? }))
            }
            (method @ (Method::Put | Method::Delete), ["v1", "grants", vin]) => {
                if !valid_vin(vin) {
                    return json_error("vin must be a VIN", 400);
                }
                let mut grants = self.grants().await?;
                grants.retain(|g| g != vin);
                if method == Method::Put {
                    grants.push((*vin).to_owned());
                    grants.sort();
                }
                self.state.storage().put(GRANTS_KEY, &grants).await?;
                Response::from_json(&json!({ "app": grants }))
            }
            _ => json_error("not found", 404),
        }
    }
}

impl ProfileStore {
    /// Checks, numbers and stores one profile, then moves the VINs its `match.vins` lists to it.
    async fn publish(&self, bytes: &[u8], reassign: bool) -> Result<Response> {
        let mut profile = match Profile::parse(bytes) {
            Ok(p) => p,
            Err(e) => return json_error(&e, 422),
        };
        // The app builds its own bootstrap-* and generic-* profiles locally; the server never publishes those ids.
        if RESERVED_PREFIXES
            .iter()
            .any(|p| profile.id.to_ascii_lowercase().starts_with(p))
        {
            return json_error(
                "profile ids starting with bootstrap- or generic- are reserved for the app",
                422,
            );
        }
        let storage = self.state.storage();
        let mut assign = self.assignments().await?;
        let conflicts: Vec<Value> = profile
            .matching
            .vins
            .iter()
            .filter_map(|vin| {
                assign
                    .get(vin)
                    .filter(|id| **id != profile.id)
                    .map(|id| json!({ "vin": vin, "id": id }))
            })
            .collect();
        if !conflicts.is_empty() && !reassign {
            let body = json!({ "error": "vin assigned to another profile; publish with ?reassign=1 to move it", "conflicts": conflicts });
            return Ok(Response::from_json(&body)?.with_status(409));
        }
        let version = self
            .latest(&profile.id)
            .await?
            .unwrap_or(0)
            .saturating_add(1);
        profile.version = version;
        // Stored as the author wrote it with only `version` set: the app gets the JSON that was checked, without the
        // defaults serde would fill in.
        let mut stored: Value =
            serde_json::from_slice(bytes).map_err(|e| worker::Error::RustError(e.to_string()))?;
        if let Some(fields) = stored.as_object_mut() {
            fields.insert("version".to_owned(), Value::from(version));
        }
        let text = stored.to_string();
        let unassigned: Vec<String> = assign
            .iter()
            .filter(|(vin, id)| **id == profile.id && !profile.matches(vin))
            .map(|(vin, _)| vin.clone())
            .collect();
        for vin in &unassigned {
            assign.remove(vin);
        }
        for vin in &profile.matching.vins {
            assign.insert(vin.clone(), profile.id.clone());
        }
        // Parse checked the input size; the re-serialized profile is checked too, so nothing larger is ever served.
        if text.len() > MAX_BYTES {
            return json_error("profile exceeds 256 KiB once numbered", 422);
        }
        let key = profile_key(&profile.id, version);
        let pieces: Vec<String> = chunks(&text).into_iter().map(str::to_owned).collect();
        let latest_key = format!("{LATEST_PREFIX}{}", profile.id);
        storage
            .transaction(move |t| async move {
                for (n, piece) in pieces.iter().enumerate() {
                    t.put(&format!("{key}:{n}"), piece).await?;
                }
                t.put(&key, pieces.len()).await?;
                t.put(&latest_key, version).await?;
                t.put(ASSIGN_KEY, &assign).await
            })
            .await?;
        let body = json!({
            "id": profile.id,
            "version": version,
            "etag": etag(&profile.key()),
            "assigned": profile.matching.vins,
            "unassigned": unassigned,
        });
        Ok(Response::from_json(&body)?.with_status(201))
    }

    async fn read_profile(&self, id: &str, version: u64) -> Result<Option<String>> {
        let storage = self.state.storage();
        let key = profile_key(id, version);
        let Some(count) = storage.get::<usize>(&key).await? else {
            return Ok(None);
        };
        let mut text = String::new();
        for n in 0..count {
            let Some(piece) = storage.get::<String>(&format!("{key}:{n}")).await? else {
                return Err(worker::Error::RustError(
                    "stored profile is missing a chunk".into(),
                ));
            };
            text.push_str(&piece);
        }
        Ok(Some(text))
    }

    /// One stored profile, byte for byte, with its ETag; 304 when the client already has it.
    async fn serve(&self, req: &Request, id: &str, version: u64, cache: &str) -> Result<Response> {
        let Some(text) = self.read_profile(id, version).await? else {
            return json_error("no such profile", 404);
        };
        let tag = etag(&format!("{id}@{version}"));
        let fresh = req.headers().get("if-none-match")?.is_some_and(|h| {
            h.split(',')
                .map(|t| t.trim().trim_start_matches("W/"))
                .any(|t| t == tag || t == "*")
        });
        let mut resp = if fresh {
            Response::empty()?.with_status(304)
        } else {
            Response::ok(text)?
        };
        let headers = resp.headers_mut();
        headers.set("etag", &tag)?;
        headers.set("cache-control", cache)?;
        if !fresh {
            headers.set("content-type", "application/json")?;
        }
        Ok(resp)
    }

    async fn latest(&self, id: &str) -> Result<Option<u64>> {
        self.state
            .storage()
            .get(&format!("{LATEST_PREFIX}{id}"))
            .await
    }

    async fn all_latest(&self) -> Result<Vec<(String, u64)>> {
        let all = self
            .state
            .storage()
            .list_with_options(ListOptions::new().prefix(LATEST_PREFIX))
            .await?;
        let mut out = Vec::new();
        for entry in all.entries() {
            let Ok(pair) = entry else { continue };
            let pair = js_pair(&pair);
            if let Some((key, version)) = pair {
                out.push((key.trim_start_matches(LATEST_PREFIX).to_owned(), version));
            }
        }
        out.sort();
        Ok(out)
    }

    async fn assignments(&self) -> Result<BTreeMap<String, String>> {
        Ok(self
            .state
            .storage()
            .get(ASSIGN_KEY)
            .await?
            .unwrap_or_default())
    }

    /// The VINs `APP_TOKEN` may upload for; the Ranger alone until the owner first changes the list.
    async fn grants(&self) -> Result<Vec<String>> {
        Ok(self
            .state
            .storage()
            .get(GRANTS_KEY)
            .await?
            .unwrap_or_else(|| self.legacy.iter().cloned().collect()))
    }

    async fn seen(&self, vin: &str) -> Result<()> {
        let storage = self.state.storage();
        let mut cars: Vec<String> = storage.get(CARS_KEY).await?.unwrap_or_default();
        if !cars.iter().any(|c| c == vin) {
            cars.push(vin.to_owned());
            storage.put(CARS_KEY, &cars).await?;
        }
        Ok(())
    }
}

/// A `[key, value]` entry of a storage listing, with a numeric value.
fn js_pair(entry: &worker::wasm_bindgen::JsValue) -> Option<(String, u64)> {
    let arr = worker::js_sys::Array::from(entry);
    let key = arr.get(0).as_string()?;
    let value = arr.get(1).as_f64()?;
    if !(value >= 1.0 && value.fract() == 0.0 && value < 9.0e15) {
        return None;
    }
    // Checked above: a whole number in u64's exact range.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((key, value as u64))
}

fn etag(key: &str) -> String {
    format!("\"{key}\"")
}
