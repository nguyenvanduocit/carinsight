//! Reusable profile fragments. The same catalog powers CLI and read-only MCP.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeMap<String, String>;

#[derive(Deserialize)]
struct Collection {
    themes: BTreeMap<String, Names>,
    units: Names,
    pages: Vec<Page>,
}
#[derive(Deserialize)]
struct Page {
    id: String,
    title: String,
    description: String,
    theme: String,
    tiles: Vec<Tile>,
}
#[derive(Deserialize)]
struct Tile {
    id: String,
    title: String,
    cell: [u16; 4],
    signals: Vec<String>,
    #[serde(flatten)]
    style: Value,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Request {
    id: Option<String>,
    kind: Option<String>,
    query: String,
    theme: Option<String>,
    signals: Option<BTreeSet<String>>,
    bindings: Names,
    prefix: String,
}

fn expand(v: &mut Value, palette: &Names, bindings: &Names) -> Result<(), String> {
    match v {
        Value::String(s) => {
            if let Some(name) = s.strip_prefix('#').and_then(|k| k.strip_prefix('@')) {
                *s = palette
                    .get(name)
                    .ok_or_else(|| format!("unknown color {name}"))?
                    .clone();
            } else if let Some(id) = s.strip_prefix('$') {
                *s = bindings.get(id).map_or(id, String::as_str).to_owned();
            }
        }
        Value::Array(list) => {
            for item in list {
                expand(item, palette, bindings)?;
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                expand(item, palette, bindings)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn fragment(
    page: &Page,
    tiles: &[Tile],
    req: &Request,
    library: &Collection,
    single: bool,
) -> Result<Value, String> {
    let theme = req.theme.as_ref().unwrap_or(&page.theme);
    let colors = library
        .themes
        .get(theme)
        .ok_or_else(|| format!("unknown theme {theme}"))?;
    let mut cells = vec![];
    let mut widgets = vec![];
    let mut required = BTreeMap::new();
    for tile in tiles {
        let mut widget = tile.style.clone();
        expand(&mut widget, colors, &req.bindings)?;
        let mut signals = vec![];
        for role in &tile.signals {
            let id = req.bindings.get(role).unwrap_or(role);
            let unit = library
                .units
                .get(role)
                .ok_or_else(|| format!("missing unit for {role}"))?;
            if signals.contains(&id) {
                return Err(format!("duplicate binding for {id}"));
            }
            required.insert(id, unit);
            signals.push(id);
        }
        let (signal, series) = signals.split_first().ok_or("empty signal list")?;
        let id = format!("{}{}", req.prefix, tile.id);
        widget["id"] = json!(id);
        widget["title"] = json!(tile.title);
        widget["signal"] = json!(signal);
        widget["series"] = json!(series);
        let [x, y, w, h] = tile.cell;
        cells
            .push(json!({"widget":id,"x":if single{0}else{x},"y":if single{0}else{y},"w":w,"h":h}));
        widgets.push(widget);
    }
    let title = if single {
        tiles.first().ok_or("missing tile")?.title.as_str()
    } else {
        &page.title
    };
    Ok(
        json!({"min_app":3,"theme":theme,"required_units":required,"widgets":widgets,
        "grid":{"columns":2,"pages":[{"title":title,"cells":cells}]}}),
    )
}

/// With no id, return only the compact index. An exact id returns a fully editable fragment.
pub fn library(input: &Value) -> Result<Value, String> {
    let req: Request = serde_json::from_value(input.clone()).map_err(|e| e.to_string())?;
    let lib: Collection =
        serde_json::from_str(include_str!("presets.json")).map_err(|e| e.to_string())?;
    if req.prefix.len() > 32
        || !req
            .prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("prefix needs 0..32 ASCII letters, digits or underscores".into());
    }
    if req
        .theme
        .as_ref()
        .is_some_and(|t| !lib.themes.contains_key(t))
    {
        return Err("unknown theme".into());
    }
    for (role, id) in &req.bindings {
        if !lib.units.contains_key(role) || id.is_empty() || id.len() > 128 {
            return Err(format!("invalid binding for {role}"));
        }
    }
    let kind = req.kind.as_deref().unwrap_or("all");
    if !matches!(kind, "all" | "page" | "widget" | "theme") {
        return Err("kind must be page, widget or theme".into());
    }
    if kind == "theme" {
        return match req.id {
            Some(id) => lib
                .themes
                .get(&id)
                .map(|colors| json!({"id":id,"colors":colors}))
                .ok_or("unknown theme".into()),
            None => Ok(json!({"themes":lib.themes})),
        };
    }
    let mut items = vec![];
    let query = req.query.to_lowercase();
    for page in &lib.pages {
        for tile in std::iter::once(None).chain(page.tiles.iter().map(Some)) {
            let (category, id, title, tiles) = match tile {
                None => ("page", &page.id, &page.title, page.tiles.as_slice()),
                Some(t) => ("widget", &t.id, &t.title, std::slice::from_ref(t)),
            };
            if kind != "all" && kind != category || req.id.as_ref().is_some_and(|key| key != id) {
                continue;
            }
            let roles: BTreeSet<_> = tiles.iter().flat_map(|t| t.signals.iter()).collect();
            let required: BTreeSet<_> = roles
                .iter()
                .map(|r| req.bindings.get(*r).unwrap_or(*r))
                .collect();
            if required.len() != roles.len() {
                if req.id.is_some() {
                    return Err("distinct signal roles need distinct IDs".into());
                }
                continue;
            }
            let missing: Vec<_> = required
                .iter()
                .filter(|id| req.signals.as_ref().is_some_and(|set| !set.contains(**id)))
                .collect();
            if !missing.is_empty() {
                if req.id.is_some() {
                    return Err(format!("missing signals: {missing:?}"));
                }
                continue;
            }
            if req.id.is_some() {
                return fragment(page, tiles, &req, &lib, tile.is_some());
            }
            let description = if tile.is_none() {
                &page.description
            } else {
                &page.title
            };
            if !query.is_empty()
                && !format!("{title} {id} {description} {required:?}")
                    .to_lowercase()
                    .contains(&query)
            {
                continue;
            }
            let mut item = json!({"id":id,"kind":category,"title":title,"signals":required,"theme":req.theme.as_ref().unwrap_or(&page.theme)});
            if let Some(t) = tile {
                let [_, _, w, h] = t.cell;
                item["span"] = json!([w, h]);
            } else {
                item["description"] = json!(description);
            }
            items.push(item);
        }
    }
    if req.id.is_some() {
        return Err("unknown preset id or kind".into());
    }
    Ok(
        json!({"items":items,"themes":lib.themes.keys().collect::<Vec<_>>(),"units":lib.units,
        "usage":"Select id to expand a page or widget. Optional theme, bindings (role to same-unit signal ID), prefix. Merge widgets and cells into a two-column grid, then run check_layout and check_draw."}),
    )
}
