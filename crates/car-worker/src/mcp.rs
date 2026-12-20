//! Read-only MCP over streamable HTTP, stateless: every POST carries one JSON-RPC message and gets a JSON reply.

use serde_json::{Value, json};
use worker::{Env, Method, Request, Response, Result};

use crate::{csv_key, legacy_vin, profiles, to_car, valid_trip_id, valid_vin};

const PROTOCOL: &str = "2025-06-18";

const SKILL_URI: &str = "carinsight://skills/carinsight-dashboard/SKILL.md";
const SKILL: &str = include_str!("../skills/carinsight-dashboard/SKILL.md");
const SKILL_DESCRIPTION: &str = "Design CarInsight dashboard widgets using supported drawing calls, signal bindings and phone layout checks. Includes a runnable example.";

pub async fn handle(mut req: Request, env: &Env) -> Result<Response> {
    let msg: Value = match req.json().await {
        Ok(v) => v,
        Err(_) => return Response::from_json(&error(Value::Null, -32700, "parse error")),
    };
    let id = msg.get("id").cloned();
    let method = msg
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(id) = id else {
        // A notification (e.g. notifications/initialized): accepted, no body.
        return Ok(Response::empty()?.with_status(202));
    };
    let reply = match method {
        "initialize" => {
            let version = msg
                .pointer("/params/protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL);
            ok(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {}, "resources": {}, "prompts": {} },
                    "serverInfo": { "name": "carinsight", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "For dashboard design, read dashboard_skill first, then choose dashboard_library for ready-made designs or widget_library for custom drawing. Verify with check_layout and check_draw. Data from the owner's cars. Without a vin, every tool answers for the configured legacy vehicle when available; list_cars shows the others. Start with list_trips; read get_trip_summary before downloading a CSV. live shows the last ~10 minutes while a car is driving."
                }),
            )
        }
        "ping" => ok(id, json!({})),
        "resources/list" => ok(
            id,
            json!({"resources":[{"uri":SKILL_URI,"name":"carinsight-dashboard","description":SKILL_DESCRIPTION,"mimeType":"text/markdown"}]}),
        ),
        "resources/templates/list" => ok(id, json!({"resourceTemplates":[]})),
        "resources/read" => match msg.pointer("/params/uri").and_then(Value::as_str) {
            Some(SKILL_URI) => ok(
                id,
                json!({"contents":[{"uri":SKILL_URI,"mimeType":"text/markdown","text":SKILL}]}),
            ),
            _ => error(id, -32002, "resource not found"),
        },
        "prompts/list" => ok(
            id,
            json!({"prompts":[{"name":"carinsight-dashboard","description":SKILL_DESCRIPTION}]}),
        ),
        "prompts/get" => match msg.pointer("/params/name").and_then(Value::as_str) {
            Some("carinsight-dashboard") => ok(
                id,
                json!({"description":SKILL_DESCRIPTION,"messages":[{"role":"user","content":{"type":"text","text":SKILL}}]}),
            ),
            _ => error(id, -32602, "unknown prompt"),
        },
        "tools/list" => ok(id, json!({ "tools": tools() })),
        "tools/call" => {
            let name = msg
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = msg
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or(json!({}));
            match call(name, &args, env).await {
                Ok(text) => ok(id, json!({ "content": [{ "type": "text", "text": text }] })),
                Err(e) => ok(
                    id,
                    json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
                ),
            }
        }
        _ => error(id, -32601, "method not found"),
    };
    Response::from_json(&reply)
}

fn tools() -> Value {
    let vin = json!({ "type": "string", "description": "17-character VIN; omit only with a configured legacy vehicle" });
    let trip_id = json!({ "type": "object", "properties": { "trip_id": { "type": "string", "description": "YYYYMMDD_HHMMSS, local time (UTC+7)" }, "vin": vin }, "required": ["trip_id"] });
    json!([
        { "name": "list_cars", "description": "The cars with data on this server, by VIN.", "inputSchema": { "type": "object", "properties": {} } },
        { "name": "live", "description": "Rows logged in the last ~10 minutes while driving, with column names and when the last row arrived.", "inputSchema": { "type": "object", "properties": { "vin": vin } } },
        { "name": "list_trips", "description": "Summaries of trips (start, end, km, duration, per-channel min/max/mean), optionally between two trip ids.", "inputSchema": { "type": "object", "properties": { "from": { "type": "string", "description": "trip id, inclusive" }, "to": { "type": "string", "description": "trip id, inclusive" }, "vin": vin } } },
        { "name": "get_trip_summary", "description": "One trip's summary.", "inputSchema": trip_id },
        { "name":"dashboard_library","description":"Find complete pages, individual widgets and color themes. Start with kind page and available signal IDs. Select an id for editable JSON. Bind same-unit signals by role and add a unique prefix before combining designs.","inputSchema":{"type":"object","additionalProperties":false,"properties":{
          "kind":{"type":"string","enum":["page","widget","theme"]},"id":{"type":"string"},"theme":{"type":"string"},"query":{"type":"string","description":"Search names, descriptions and required signal IDs"},
          "signals":{"type":"array","items":{"type":"string"},"description":"Keep only presets supported by all of these available signal IDs after mapping."},
          "bindings":{"type":"object","additionalProperties":{"type":"string"},"description":"Map role names such as speed to IDs in the target profile. Units must agree."},
          "prefix":{"type":"string","pattern":"^[a-zA-Z0-9_]{0,32}$"}
        }} },
        { "name":"dashboard_skill","description":SKILL_DESCRIPTION,"inputSchema":{"type":"object","properties":{},"additionalProperties":false} },
        { "name":"check_draw","description":"Run a draw widget against sample data and history using the native drawing calls. Returns geometry, estimated text overlaps and clipping in points.","inputSchema":{"type":"object","properties":{"widget":{"type":"object"},"data":{"type":"object"},"history":{"type":"object"},"width":{"type":"number"},"height":{"type":"number"}},"required":["widget"]} },
        { "name":"widget_library","description":"Discover dashboard components and copy ready-to-edit JSON recipes. Use type draw for native drawing calls or canvas for freeform multi-PID instruments, charts, conditional labels and paths. Follow with check_layout.","inputSchema":{"type":"object","properties":{"type":{"type":"string","enum":car_core::layout::TYPES}}} },
        { "name": "check_layout", "description": "Pixel layout report for a profile's dashboard pages on a phone screen of the given size. Analyses the given JSON only; stores and publishes nothing. The profile does not have to pass validation.", "inputSchema": { "type": "object", "properties": { "profile": { "type": "object", "description": "the profile JSON" }, "width": { "type": "integer", "description": "screen width in points, default 390" }, "height": { "type": "integer", "description": "screen height in points, default 844" }, "scale": { "type": "number", "description": "pixels per point, default 3" } }, "required": ["profile"] } },
        { "name": "get_trip_csv", "description": "One trip's full CSV (the Ranger's has OBD Fusion's columns; another car's has its profile's).", "inputSchema": trip_id },
    ])
}

async fn call(name: &str, args: &Value, env: &Env) -> std::result::Result<String, String> {
    let arg = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_owned);
    let vin = match arg("vin") {
        None if matches!(
            name,
            "live" | "list_trips" | "get_trip_csv" | "get_trip_summary"
        ) =>
        {
            legacy_vin(env).ok_or("specify vin from list_cars")?
        }
        None => String::new(),
        Some(v) if valid_vin(&v) => v,
        Some(_) => return Err("vin must be a 17-character VIN".to_owned()),
    };
    let get = |path: String| {
        let vin = vin.clone();
        async move {
            let mut resp = to_car(env, &vin, Method::Get, &path, None)
                .await
                .map_err(|e| e.to_string())?;
            resp.text().await.map_err(|e| e.to_string())
        }
    };
    match name {
        "list_cars" => {
            let mut resp = profiles::stub(env)
                .map_err(|e| e.to_string())?
                .fetch_with_str("https://profiles/internal/cars")
                .await
                .map_err(|e| e.to_string())?;
            resp.text().await.map_err(|e| e.to_string())
        }
        "live" => get("/live".to_owned()).await,
        "dashboard_library" => car_core::presets::library(args).map(|value| value.to_string()),
        "dashboard_skill" => Ok(SKILL.to_owned()),
        "check_draw" => car_core::draw::check(args).map(|r| r.to_string()),
        "widget_library" => {
            Ok(car_core::studio::library(args.get("type").and_then(|v| v.as_str())).to_string())
        }
        "check_layout" => profiles::check_layout(args).map(|report| report.to_string()),
        "list_trips" => {
            let mut q = Vec::new();
            if let Some(f) = arg("from") {
                q.push(format!("from={f}"))
            }
            if let Some(t) = arg("to") {
                q.push(format!("to={t}"))
            }
            get(format!("/trips?{}", q.join("&"))).await
        }
        "get_trip_summary" | "get_trip_csv" => {
            let id = arg("trip_id")
                .filter(|i| valid_trip_id(i))
                .ok_or("trip_id must be YYYYMMDD_HHMMSS")?;
            if name == "get_trip_summary" {
                return get(format!("/trips/{id}/summary")).await;
            }
            let obj = env
                .bucket("TRIPS")
                .map_err(|e| e.to_string())?
                .get(csv_key(&vin, &id))
                .execute()
                .await
                .map_err(|e| e.to_string())?;
            let obj = obj.ok_or_else(|| format!("no CSV for trip {id}"))?;
            let body = obj.body().ok_or_else(|| format!("no CSV for trip {id}"))?;
            body.text().await.map_err(|e| e.to_string())
        }
        _ => Err(format!("unknown tool {name}")),
    }
}

fn ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
