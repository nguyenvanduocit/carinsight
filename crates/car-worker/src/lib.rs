//! CarInsight server on Cloudflare's free plan.
//!
//! The Worker checks tokens, stores and relays. Each car has its own Durable Object for its live window and trip
//! index (`car` for the Ranger, as before; `vin:<VIN>` for any other), and its CSVs under `trips/<VIN>/` in R2.
//! Profiles, their VIN assignments and the per-VIN upload grants live in one more Durable Object, `profiles`. No
//! request parses a CSV, so each stays within 10 ms of CPU.
//!
//! Tokens: `UPLOAD_TOKEN` writes the Ranger through the legacy paths only; `APP_TOKEN` writes `/v1/cars/<VIN>/…` for
//! granted VINs and reads profiles; `READ_TOKEN` reads trips, live and MCP; `PROFILE_TOKEN` publishes profiles and
//! manages grants. None of them can do another's job.
#![forbid(unsafe_code)]

mod mcp;
mod profiles;
mod state;

use worker::{Env, Headers, Method, Request, RequestInit, Response, Result, event};

pub use profiles::ProfileStore;
pub use state::CarState;

/// The Ranger: the car the legacy paths, the `car` Durable Object and `UPLOAD_TOKEN` belong to.
pub(crate) fn legacy_vin(env: &Env) -> Option<String> {
    env.secret("LEGACY_VIN")
        .ok()
        .map(|s| s.to_string())
        .filter(|v| valid_vin(v))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Upload,
    Read,
    App,
    Profile,
}

/// What a request asks for, once its path is understood.
enum Route {
    Mcp,
    /// `/v1/trips…` or `/v1/live`: the Ranger, as before.
    Legacy {
        rest: String,
    },
    /// `/v1/cars/<vin>` + `rest` (`/trips…` or `/live`).
    Car {
        vin: String,
        rest: String,
    },
    Cars,
    /// `/v1/profiles…` and `/v1/grants…`, handled by the `profiles` Durable Object.
    Profiles,
}

fn route_of(path: &str) -> Option<Route> {
    if path == "/mcp" {
        return Some(Route::Mcp);
    }
    if path == "/v1/live" || path == "/v1/trips" || path.starts_with("/v1/trips/") {
        return Some(Route::Legacy {
            rest: path.trim_start_matches("/v1").to_owned(),
        });
    }
    if path == "/v1/cars" {
        return Some(Route::Cars);
    }
    if let Some(after) = path.strip_prefix("/v1/cars/") {
        let (vin, rest) = after.split_once('/').map_or((after, ""), |(v, r)| (v, r));
        let rest = format!("/{rest}");
        let known =
            rest == "/live" || rest == "/grant" || rest == "/trips" || rest.starts_with("/trips/");
        return (valid_vin(vin) && known).then(|| Route::Car {
            vin: vin.to_owned(),
            rest,
        });
    }
    let profiles = path == "/v1/profiles" || path.starts_with("/v1/profiles/");
    let grants = path == "/v1/grants" || path.starts_with("/v1/grants/");
    (profiles || grants).then_some(Route::Profiles)
}

/// The roles that may make this request; empty when none may.
fn roles_for(route: &Route, method: &Method, path: &str) -> &'static [Role] {
    let write = matches!(method, Method::Put | Method::Post | Method::Delete);
    match route {
        Route::Mcp => &[Role::Read],
        Route::Legacy { rest } => match (method, rest.as_str()) {
            (Method::Post, "/live") => &[Role::Upload],
            (Method::Put, r) if r.starts_with("/trips/") => &[Role::Upload],
            (Method::Get, _) => &[Role::Read],
            _ => &[],
        },
        Route::Car { rest, .. } => match (method, rest.as_str()) {
            (Method::Post, "/live") => &[Role::App],
            (Method::Put, r) if r.starts_with("/trips/") => &[Role::App],
            (Method::Get, "/grant") => &[Role::App],
            (Method::Get, _) => &[Role::Read],
            _ => &[],
        },
        Route::Cars => match method {
            Method::Get => &[Role::Read],
            _ => &[],
        },
        Route::Profiles => {
            let app_readable = path == "/v1/profiles/match"
                || path
                    .strip_prefix("/v1/profiles/")
                    .is_some_and(|r| r.split('/').count() == 2 && !r.starts_with("hints"));
            match method {
                Method::Get if app_readable => &[Role::App, Role::Profile],
                Method::Get => &[Role::Profile],
                _ if write => &[Role::Profile],
                _ => &[],
            }
        }
    }
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: worker::Context) -> Result<Response> {
    let path = req.path();
    let method = req.method();
    // MCP for clients that cannot send a bearer header (ChatGPT): the secret is the last path segment, checked against
    // MCP_URL_SECRET, a secret of its own so it can be rotated without touching the app or Claude Code.
    if let Some(given) = path.strip_prefix("/mcp/") {
        let ok = env
            .secret("MCP_URL_SECRET")
            .map(|s| s.to_string())
            .is_ok_and(|expected| {
                !expected.is_empty() && constant_time_eq(given.as_bytes(), expected.as_bytes())
            });
        if !ok {
            return Response::error("not found", 404);
        }
        return match method {
            Method::Post => mcp::handle(req, &env).await,
            _ => Response::error("method not allowed", 405),
        };
    }
    // MCP over streamable HTTP without a server-initiated stream: POST only, 405 for the rest (spec).
    if path == "/mcp" && method != Method::Post {
        return Response::error("method not allowed", 405);
    }
    let Some(route) = route_of(&path) else {
        return Response::error("not found", 404);
    };
    let allowed = roles_for(&route, &method, &path);
    if allowed.is_empty() {
        return Response::error("not found", 404);
    }
    if !allowed.iter().any(|&r| authorized(&req, &env, r)) {
        return Response::error("unauthorized", 401);
    }
    match route {
        Route::Mcp => mcp::handle(req, &env).await,
        Route::Legacy { rest } => match legacy_vin(&env) {
            Some(vin) => car(req, &env, &vin, &rest, &method).await,
            None => json_error("use a VIN-scoped endpoint", 404),
        },
        Route::Car { vin, rest } if rest == "/grant" => {
            // The app asks after a 403 whether it may write again, without sending data; no history in the answer.
            if granted(&env, &vin).await? {
                Response::from_json(&serde_json::json!({ "vin": vin, "granted": true }))
            } else {
                json_error("vin not granted", 403)
            }
        }
        Route::Car { vin, rest } => {
            if matches!(method, Method::Put | Method::Post) && !granted(&env, &vin).await? {
                return json_error("vin not granted", 403);
            }
            car(req, &env, &vin, &rest, &method).await
        }
        Route::Cars => {
            profiles::stub(&env)?
                .fetch_with_str("https://profiles/internal/cars")
                .await
        }
        Route::Profiles if method == Method::Post && path == "/v1/profiles/check-layout" => {
            let mut req = req;
            let input: serde_json::Value = match req.json().await {
                Ok(v) => v,
                Err(_) => return json_error("body must be JSON", 400),
            };
            match profiles::check_layout(&input) {
                Ok(report) => Response::from_json(&report),
                Err(e) => json_error(&e, 400),
            }
        }
        Route::Profiles => profiles::stub(&env)?.fetch_with_request(req).await,
    }
}

/// One car's request: the CSV in R2, the rest in the car's Durable Object.
async fn car(
    mut req: Request,
    env: &Env,
    vin: &str,
    rest: &str,
    method: &Method,
) -> Result<Response> {
    if let Some(id) = rest
        .strip_prefix("/trips/")
        .and_then(|p| p.strip_suffix(".csv"))
    {
        if !valid_trip_id(id) {
            return Response::error("bad trip id", 400);
        }
        let bucket = env.bucket("TRIPS")?;
        return match method {
            Method::Put => {
                let body = req.bytes().await?;
                bucket.put(csv_key(vin, id), body).execute().await?;
                Response::ok("stored")
            }
            _ => match bucket.get(csv_key(vin, id)).execute().await? {
                Some(obj) => {
                    let bytes = match obj.body() {
                        Some(body) => body.bytes().await?,
                        None => Vec::new(),
                    };
                    let mut resp = Response::from_bytes(bytes)?;
                    resp.headers_mut()
                        .set("content-type", "text/csv; charset=utf-8")?;
                    Ok(resp)
                }
                None => Response::error("no such trip", 404),
            },
        };
    }
    if let Some(id) = rest
        .strip_prefix("/trips/")
        .and_then(|p| p.strip_suffix("/summary"))
        && !valid_trip_id(id)
    {
        return Response::error("bad trip id", 400);
    }
    let query = req
        .url()?
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let body = match method {
        Method::Put | Method::Post => Some(req.text().await?),
        _ => None,
    };
    to_car(env, vin, method.clone(), &format!("{rest}{query}"), body).await
}

/// Asks the car's Durable Object; `path` is `/live`, `/trips…` (with any query).
pub(crate) async fn to_car(
    env: &Env,
    vin: &str,
    method: Method,
    path: &str,
    body: Option<String>,
) -> Result<Response> {
    let headers = Headers::new();
    headers.set(state::VIN_HEADER, vin)?;
    let mut init = RequestInit::new();
    init.with_method(method).with_headers(headers);
    if let Some(body) = body {
        init.with_body(Some(wasm_bindgen::JsValue::from_str(&body)));
    }
    let req = Request::new_with_init(&format!("https://car{path}"), &init)?;
    state::stub(env, vin)?.fetch_with_request(req).await
}

async fn granted(env: &Env, vin: &str) -> Result<bool> {
    let resp = profiles::stub(env)?
        .fetch_with_str(&format!("https://profiles/internal/granted/{vin}"))
        .await?;
    Ok(resp.status_code() == 200)
}

pub(crate) fn json_error(message: &str, status: u16) -> Result<Response> {
    Ok(Response::from_json(&serde_json::json!({ "error": message }))?.with_status(status))
}

pub(crate) fn csv_key(vin: &str, trip_id: &str) -> String {
    format!("trips/{vin}/{trip_id}.csv")
}

/// `YYYYMMDD_HHMMSS`.
pub(crate) fn valid_trip_id(id: &str) -> bool {
    id.len() == 15
        && id
            .char_indices()
            .all(|(i, c)| if i == 8 { c == '_' } else { c.is_ascii_digit() })
}

/// 17 characters of the VIN alphabet: digits and capitals without I, O and Q.
pub(crate) fn valid_vin(vin: &str) -> bool {
    vin.len() == 17
        && vin.chars().all(|c| {
            c.is_ascii_digit() || (c.is_ascii_uppercase() && !matches!(c, 'I' | 'O' | 'Q'))
        })
}

fn authorized(req: &Request, env: &Env, role: Role) -> bool {
    let secret = match role {
        Role::Upload => "UPLOAD_TOKEN",
        Role::Read => "READ_TOKEN",
        Role::App => "APP_TOKEN",
        Role::Profile => "PROFILE_TOKEN",
    };
    let Ok(expected) = env.secret(secret).map(|s| s.to_string()) else {
        return false;
    };
    let given = req
        .headers()
        .get("authorization")
        .ok()
        .flatten()
        .and_then(|h| h.strip_prefix("Bearer ").map(str::to_owned))
        .unwrap_or_default();
    !expected.is_empty() && constant_time_eq(given.as_bytes(), expected.as_bytes())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
