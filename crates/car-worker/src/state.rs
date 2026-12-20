//! One car's Durable Object: its live window and one summary per trip.
//!
//! The Ranger keeps the object named `car` it has always used; every other VIN gets `vin:<VIN>`. The Worker names
//! the VIN in [`VIN_HEADER`]; the object remembers the first VIN that writes to it and refuses any other, so a
//! routing mistake cannot mix two cars' data.

use car_core::live::LiveWindow;
use car_core::summary::TripSummary;
use car_core::wire::LiveBatch;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use worker::{Env, ListOptions, Method, Request, Response, Result, State, Stub, durable_object};

use crate::{json_error, legacy_vin};

/// About 10 minutes at one row per 2.5 s.
const LIVE_ROWS: usize = 240;
const LIVE_KEY: &str = "live";
const LAST_SEEN_KEY: &str = "live_at";
const LAYOUT_KEY: &str = "live_layout";
const OWNER_KEY: &str = "vin";
const TRIP_PREFIX: &str = "trip:";
pub(crate) const VIN_HEADER: &str = "x-car-vin";

pub fn stub(env: &Env, vin: &str) -> Result<Stub> {
    let name = if legacy_vin(env).as_deref() == Some(vin) {
        "car".to_owned()
    } else {
        format!("vin:{vin}")
    };
    env.durable_object("CAR_STATE")?
        .id_from_name(&name)?
        .get_stub()
}

/// What the live rows' values are: `columns` `None` is the Ranger's 41 catalog columns.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Layout {
    columns: Option<Vec<String>>,
    profile: Option<String>,
}

#[durable_object]
pub struct CarState {
    state: State,
    legacy: Option<String>,
}

impl worker::DurableObject for CarState {
    fn new(state: State, env: Env) -> Self {
        Self {
            state,
            legacy: legacy_vin(&env),
        }
    }

    async fn fetch(&self, mut req: Request) -> Result<Response> {
        let path = req.path();
        let method = req.method();
        let storage = self.state.storage();
        let Some(vin) = req
            .headers()
            .get(VIN_HEADER)?
            .filter(|v| crate::valid_vin(v))
        else {
            return json_error("no vin", 400);
        };
        let owner: Option<String> = storage.get(OWNER_KEY).await?;
        if owner.as_deref().is_some_and(|o| o != vin) {
            return json_error("this store belongs to another vin", 409);
        }
        let write = matches!(method, Method::Put | Method::Post);
        if write && owner.is_none() {
            storage.put(OWNER_KEY, &vin).await?;
        }
        match (method, path.as_str()) {
            (Method::Post, "/live") => {
                let body: Value = match req.json().await {
                    Ok(v) => v,
                    Err(_) => return json_error("live batch is not JSON", 400),
                };
                if let Some(e) = body_vin_error(&body, &vin, self.legacy.as_deref()) {
                    return json_error(e, 400);
                }
                let Ok(batch) = serde_json::from_value::<LiveBatch>(body.clone()) else {
                    return json_error("not a live batch", 400);
                };
                let columns = match body.get("columns") {
                    None | Some(Value::Null) => None,
                    Some(c) => match serde_json::from_value::<Vec<String>>(c.clone()) {
                        Ok(c) => Some(c),
                        Err(_) => return json_error("columns must be a list of strings", 400),
                    },
                };
                let layout = Layout {
                    columns,
                    profile: body
                        .get("profile")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                };
                let same_columns = storage
                    .get::<Layout>(LAYOUT_KEY)
                    .await?
                    .is_some_and(|l| l.columns == layout.columns);
                let mut window: LiveWindow = match storage.get(LIVE_KEY).await? {
                    Some(w) if same_columns => w,
                    _ => LiveWindow::new(LIVE_ROWS),
                };
                window.apply(batch);
                storage.put(LIVE_KEY, &window).await?;
                storage.put(LAYOUT_KEY, &layout).await?;
                storage
                    .put(LAST_SEEN_KEY, worker::Date::now().as_millis())
                    .await?;
                Response::ok("ok")
            }
            (Method::Get, "/live") => {
                let window: LiveWindow = storage
                    .get(LIVE_KEY)
                    .await?
                    .unwrap_or_else(|| LiveWindow::new(LIVE_ROWS));
                let last: Option<u64> = storage.get(LAST_SEEN_KEY).await?;
                let layout: Layout = storage.get(LAYOUT_KEY).await?.unwrap_or_default();
                let columns = layout.columns.unwrap_or_else(|| {
                    car_core::catalog::CHANNELS
                        .iter()
                        .map(|c| c.column.to_owned())
                        .collect()
                });
                Response::from_json(&serde_json::json!({
                    "vin": vin,
                    "profile": layout.profile,
                    "last_received_ms": last,
                    "columns": columns,
                    "rows": window.rows().collect::<Vec<_>>(),
                }))
            }
            (Method::Get, "/trips") => {
                let url = req.url()?;
                let param = |k: &str| {
                    url.query_pairs()
                        .find(|(n, _)| n == k)
                        .map(|(_, v)| v.into_owned())
                };
                let (from, to) = (param("from"), param("to"));
                let all = storage
                    .list_with_options(ListOptions::new().prefix(TRIP_PREFIX))
                    .await?;
                let mut trips: Vec<Value> = all
                    .values()
                    .into_iter()
                    .filter_map(|v| v.ok().and_then(|v| v.as_string()))
                    .filter_map(|s| serde_json::from_str::<Value>(&s).ok())
                    .filter(|t| {
                        let id = t.get("trip_id").and_then(Value::as_str).unwrap_or_default();
                        from.as_deref().is_none_or(|f| id >= f)
                            && to.as_deref().is_none_or(|e| id <= e)
                    })
                    .collect();
                let key = |t: &Value| {
                    t.get("trip_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                trips.sort_by_key(key);
                Response::from_json(&trips)
            }
            (Method::Get, p) if p.starts_with("/trips/") && p.ends_with("/summary") => {
                let id = p.trim_start_matches("/trips/").trim_end_matches("/summary");
                match storage.get::<String>(&format!("{TRIP_PREFIX}{id}")).await? {
                    Some(s) => {
                        let mut resp = Response::ok(s)?;
                        resp.headers_mut().set("content-type", "application/json")?;
                        Ok(resp)
                    }
                    None => Response::error("no such trip", 404),
                }
            }
            (Method::Put, p) if p.starts_with("/trips/") && p.ends_with("/summary") => {
                let id = p
                    .trim_start_matches("/trips/")
                    .trim_end_matches("/summary")
                    .to_owned();
                let body: Value = match req.json().await {
                    Ok(v) => v,
                    Err(_) => return json_error("summary is not JSON", 400),
                };
                if let Some(e) = body_vin_error(&body, &vin, self.legacy.as_deref()) {
                    return json_error(e, 400);
                }
                // Checked against the summary type, but stored as sent so `vin` and `profile` are kept.
                let Ok(summary) = serde_json::from_value::<TripSummary>(body.clone()) else {
                    return json_error("not a trip summary", 400);
                };
                if summary.trip_id != id {
                    return json_error("trip id in body does not match the path", 400);
                }
                if Some(vin.as_str()) != self.legacy.as_deref()
                    && !body
                        .get("profile")
                        .and_then(Value::as_str)
                        .is_some_and(valid_profile_ref)
                {
                    return json_error("summary needs profile \"id@version\"", 400);
                }
                let json = serde_json::to_string(&body)
                    .map_err(|e| worker::Error::RustError(e.to_string()))?;
                storage.put(&format!("{TRIP_PREFIX}{id}"), json).await?;
                Response::ok("stored")
            }
            _ => Response::error("not found", 404),
        }
    }
}

/// A body naming a VIN must name this store's. Bodies for other cars must name it; the Ranger's legacy bodies may
/// leave it out.
fn body_vin_error(body: &Value, vin: &str, legacy: Option<&str>) -> Option<&'static str> {
    match body.get("vin") {
        Some(Value::String(v)) if v == vin => None,
        Some(Value::String(_)) => Some("vin in body does not match the path"),
        None | Some(Value::Null) if Some(vin) == legacy => None,
        None | Some(Value::Null) => Some("body needs vin"),
        Some(_) => Some("vin must be a string"),
    }
}

/// `id@version`, version a positive integer.
pub(crate) fn valid_profile_ref(r: &str) -> bool {
    r.rsplit_once('@')
        .is_some_and(|(id, v)| !id.is_empty() && v.parse::<u64>().is_ok_and(|v| v > 0))
}
