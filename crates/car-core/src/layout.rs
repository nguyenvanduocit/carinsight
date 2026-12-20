//! Dashboard geometry in logical points. The caller supplies the safe content viewport, excluding device insets.
use crate::profile::{MAX_BYTES, Profile};
use serde_json::{Value, json};
pub const SIDE: f32 = 2.;
pub const GAP: f32 = 2.;
pub const PADDING: f32 = 9.;
pub const ROW: f32 = 146.;
pub const TOP: f32 = 40.;
pub const FOOTER: f32 = 45.;
pub const MAX_WIDTH: f32 = 520.;
/// Height of one grid row on a page `rows` rows tall: the page fills the space between header and footer of a
/// viewport `viewport_height` points tall, and never shrinks a row below [`ROW`] (taller pages scroll).
pub fn row_height(viewport_height: f32, rows: u16) -> f32 {
    let space = viewport_height - TOP - FOOTER;
    if rows == 0 {
        ROW
    } else {
        (space / f32::from(rows)).max(ROW)
    }
}
pub fn chart_width(wide: bool) -> f32 {
    if wide { 242. } else { 106. }
}
pub fn dial_width(wide: bool, h: u16) -> f32 {
    if h > 1 {
        if wide { 170. } else { 106. }
    } else {
        70.
    }
}
pub fn value_font(kind: &str, h: u16) -> f32 {
    if history(kind) || kind == "text" {
        26.
    } else if h > 1 {
        47.
    } else {
        34.
    }
}
pub const TYPES: &[&str] = &[
    "draw",
    "canvas",
    "number",
    "text",
    "bar",
    "dial",
    "spark",
    "map",
    "trip",
    "tyres",
    "line",
    "area",
    "step",
    "columns",
    "histogram",
    "scatter",
    "donut",
    "segments",
    "bullet",
    "thermometer",
    "multi_line",
    "comparison",
];

pub fn history(kind: &str) -> bool {
    matches!(
        kind,
        "draw"
            | "canvas"
            | "spark"
            | "line"
            | "area"
            | "step"
            | "columns"
            | "histogram"
            | "scatter"
            | "multi_line"
    )
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
impl Rect {
    fn intersection(self, r: Self) -> Option<Self> {
        let x = self.x.max(r.x);
        let y = self.y.max(r.y);
        let w = (self.x + self.w).min(r.x + r.w) - x;
        let h = (self.y + self.h).min(r.y + r.h) - y;
        (w > 0.0001 && h > 0.0001).then_some(Self { x, y, w, h })
    }
    fn px(self, s: f64) -> Value {
        let left = (self.x * s).round() as i64;
        let top = (self.y * s).round() as i64;
        json!({"x":left,"y":top,"width":((self.x+self.w)*s).round() as i64-left,"height":((self.y+self.h)*s).round() as i64-top})
    }
}
fn metric(v: &Value, key: &str) -> Option<u32> {
    u32::try_from(v.get(key)?.as_u64()?).ok()
}

// Deliberately conservative: device font choice and live readings are unknown on the Worker.
fn text_estimate(s: &str, font: f64) -> f64 {
    s.chars()
        .map(|c| match c {
            ' ' | '.' | ',' | 'i' | 'l' | 'I' | '1' => 0.32,
            'W' | 'M' | '@' => 0.94,
            'A'..='Z' => 0.70,
            c if c.is_ascii() => 0.56,
            _ => 0.93,
        })
        .sum::<f64>()
        * font
}
pub fn report(input: &Value, width: u32, height: u32, scale: f64) -> Value {
    if !(200..=8192).contains(&width)
        || !(200..=8192).contains(&height)
        || !(0.5..=8.).contains(&scale)
    {
        return json!({"ok":false,"error":"expected 200–8192 points and scale 0.5–8"});
    }
    let Ok(bytes) = serde_json::to_vec(input) else {
        return json!({"ok":false,"error":"invalid JSON"});
    };
    if bytes.len() > MAX_BYTES {
        return json!({"ok":false,"error":"profile exceeds 256 KiB"});
    }
    let error = Profile::parse(&bytes).err();
    let Some(columns) = input
        .get("grid")
        .and_then(|v| metric(v, "columns"))
        .filter(|c| (1..=12).contains(c))
    else {
        return json!({"ok":false,"error":"grid.columns must be 1..12"});
    };
    let Some(pages) = input
        .pointer("/grid/pages")
        .and_then(Value::as_array)
        .filter(|v| v.len() <= 16)
    else {
        return json!({"ok":false,"error":"grid.pages must be an array of at most 16 pages"});
    };
    let widgets = input
        .get("widgets")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let canvas = f64::from(width).min(f64::from(MAX_WIDTH));
    let offset = (f64::from(width) - canvas) / 2.;
    let unit = (canvas - 2. * f64::from(SIDE)) / f64::from(columns);
    let gap = f64::from(GAP);
    let bottom = f64::from(height) - f64::from(FOOTER);
    let mut results = vec![];
    let mut errors = 0;
    let mut warnings = 0;
    for (page_idx, page) in pages.iter().enumerate() {
        let mut tiles = Vec::new();
        let mut issues = Vec::new();
        let mut occupied = Vec::new();
        let mut proposed = Vec::new();
        let mut end = 0f64;
        let Some(cells) = page
            .get("cells")
            .and_then(Value::as_array)
            .filter(|v| v.len() <= 64)
        else {
            return json!({"ok":false,"error":"expected at most 64 cells","page":page_idx});
        };
        let rows = cells
            .iter()
            .filter_map(|c| Some(metric(c, "y")?.saturating_add(metric(c, "h")?)))
            .max()
            .unwrap_or(1)
            .min(64);
        let row = f64::from(row_height(height as f32, u16::try_from(rows).unwrap_or(64)));
        let rect = |x: u32, y: u32, w: u32, h: u32| Rect {
            x: offset + f64::from(SIDE) + unit * f64::from(x) + gap,
            y: f64::from(TOP) + row * f64::from(y) + gap,
            w: unit * f64::from(w) - 2. * gap,
            h: row * f64::from(h) - 2. * gap,
        };
        for (i, c) in cells.iter().enumerate() {
            let id = c.get("widget").and_then(Value::as_str).unwrap_or_default();
            let path = format!("/grid/pages/{page_idx}/cells/{i}");
            let (Some(x), Some(y), Some(w), Some(h)) = (
                metric(c, "x"),
                metric(c, "y"),
                metric(c, "w"),
                metric(c, "h"),
            ) else {
                issues.push(json!({"code":"invalid_cell","path":path,"widget":id}));
                continue;
            };
            if w == 0 || h == 0 || w > columns || h > 64 {
                issues.push(json!({"code":"invalid_span","path":path,"widget":id}));
                continue;
            }
            let r = rect(x, y, w, h);
            end = end.max(r.y + r.h + gap);
            let mut conflicts = vec![];
            if x.saturating_add(w) > columns || y.saturating_add(h) > 64 {
                conflicts.push(json!({"code":"out_of_bounds","overflow_right_px":((r.x+r.w+gap+f64::from(SIDE)-offset-canvas).max(0.)*scale).round()}));
            }
            for &(other, prior) in &occupied {
                if let Some(overlap) = r.intersection(prior) {
                    conflicts.push(json!({"code":"overlap","with":other,"intersection_px":overlap.px(scale),"area_px2":(overlap.w*overlap.h*scale*scale).round()}));
                }
            }
            if !conflicts.is_empty() {
                let mut free = None;
                'search: for yy in 0..=64 - h {
                    for xx in 0..=columns - w {
                        let candidate = rect(xx, yy, w, h);
                        if proposed
                            .iter()
                            .all(|other| candidate.intersection(*other).is_none())
                            && cells
                                .iter()
                                .enumerate()
                                .filter(|(j, _)| *j != i)
                                .all(|(_, v)| {
                                    let Some((x, y)) = metric(v, "x").zip(metric(v, "y")) else {
                                        return true;
                                    };
                                    candidate
                                        .intersection(rect(
                                            x,
                                            y,
                                            metric(v, "w").unwrap_or(1),
                                            metric(v, "h").unwrap_or(1),
                                        ))
                                        .is_none()
                                })
                        {
                            proposed.push(candidate);
                            free = Some(json!({"x":xx,"y":yy,"w":w,"h":h}));
                            break 'search;
                        }
                    }
                }
                for mut item in conflicts {
                    if let Some(m) = item.as_object_mut() {
                        m.insert("widget".into(), json!(id));
                        m.insert("path".into(), json!(path));
                        m.insert("suggested_cell".into(), json!(free));
                    }
                    issues.push(item);
                }
            }
            occupied.push((id, r));
            let widget = widgets
                .iter()
                .find(|v| v.get("id").and_then(Value::as_str) == Some(id));
            let kind = widget
                .and_then(|v| v.get("type")?.as_str())
                .unwrap_or_default();
            let title = widget
                .and_then(|v| v.get("title")?.as_str())
                .unwrap_or_default();
            if widget.is_none() {
                issues.push(json!({"code":"missing_widget","path":path,"widget":id}));
            }
            if kind == "draw" {
                tiles.push(json!({"widget":id,"path":path,"rect_px":r.px(scale),"below_fold":r.y+r.h>bottom,"draw_viewport_pt":{"width":r.w,"height":r.h},"preflight":"Call check_draw with this viewport, widget, sample data and history"}));
                continue;
            }
            if let Some(widget) = widget.filter(|_| kind == "canvas") {
                let extra = widget["series"].as_array().map_or(0, Vec::len);
                let mut labels: Vec<(usize, Rect)> = vec![];
                let mut bounds = vec![];
                for (idx, v) in widget["layers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(32)
                    .enumerate()
                {
                    let l = match crate::studio::Layer::parse(v, extra) {
                        Ok(l) => l,
                        Err(reason) => {
                            issues.push(json!({"code":"invalid_layer","widget":id,"layer":idx,"reason":reason}));
                            continue;
                        }
                    };
                    let b = Rect {
                        x: r.x + r.w * f64::from(l.x) / 100.,
                        y: r.y + r.h * f64::from(l.y) / 100.,
                        w: r.w * f64::from(l.w) / 100.,
                        h: r.h * f64::from(l.h) / 100.,
                    };
                    bounds.push(json!({"layer":idx,"kind":l.kind,"rect_px":b.px(scale)}));
                    if !l.is_text() {
                        continue;
                    }
                    let font = f64::from(l.size);
                    let mut samples = vec![l.sample.clone(), l.text.clone()];
                    samples.extend(l.bands.iter().filter_map(|v| v.text.clone()));
                    if l.kind == "value" && l.sample.is_empty() {
                        for n in [l.min, l.max] {
                            samples.push(format!("{:.*}{}", l.decimals, n, l.suffix));
                        }
                    }
                    let need = samples
                        .iter()
                        .map(|s| text_estimate(s, font))
                        .fold(0., f64::max);
                    if need > b.w || font * 1.2 > b.h {
                        issues.push(json!({"code":"layer_text_may_clip","widget":id,"layer":idx,"severity":"warning","rect_px":b.px(scale),"required_px":[(need*scale).ceil(),(font*1.2*scale).ceil()],"suggested_size":(font*b.w/need.max(1.)).min(b.h/1.2).floor()}));
                    }
                    for (other, prev) in &labels {
                        if let Some(hit) = b.intersection(*prev) {
                            issues.push(json!({"code":"layer_text_overlap","widget":id,"layers":[other,idx],"severity":"warning","overlap_px":hit.px(scale)}));
                        }
                    }
                    labels.push((idx, b));
                }
                tiles.push(json!({"widget":id,"path":path,"rect_px":r.px(scale),"below_fold":r.y+r.h>bottom,"layers":bounds}));
                continue;
            }
            let available = r.w - 2. * f64::from(PADDING);
            let wide = w == columns;
            let required: f64 = match kind {
                "dial" | "donut" => f64::from(dial_width(wide, h as u16)),
                "comparison" => 230.,
                "map" | "multi_line" | "scatter" => f64::from(chart_width(wide)).max(170.),
                k if history(k) => f64::from(chart_width(wide)),
                _ => 72.,
            };
            if let Some(example) = widget.and_then(|w| w.get("sample_text")?.as_str()) {
                let size = match kind {
                    "dial" | "donut" => dial_width(wide, h as u16) * 0.23,
                    _ => value_font(kind, h as u16),
                };
                let needs = text_estimate(example, f64::from(size));
                if needs > available {
                    issues.push(json!({"code":"value_may_clip","severity":"warning","widget":id,"path":path,"available_px":(available*scale).round(),"estimate_px":(needs*scale).ceil(),"sample_text":example}));
                }
            }
            let title_width = text_estimate(title, 16.);
            let min_w = required.max(title_width);
            if available < min_w {
                issues.push(json!({"code":if title_width>available{"title_may_clip"}else{"widget_too_narrow"},"severity":"warning","widget":id,"path":path,"available_px":(available*scale).round(),"estimated_min_width_px":(min_w*scale).ceil(),"suggested_w":((min_w+2.*f64::from(PADDING)+2.*gap)/unit).ceil()}));
            }
            if matches!(kind, "multi_line" | "comparison" | "scatter") && h < 2 {
                issues.push(
                    json!({"code":"legend_may_clip","severity":"warning","widget":id,"path":path,"suggested_h":2}),
                );
            }
            tiles.push(json!({"widget":id,"path":path,"rect_px":r.px(scale),"below_fold":r.y+r.h>bottom,"content_width_px":(available*scale).round(),"min_content_width_px":(min_w*scale).ceil()}));
        }
        for i in &issues {
            if i.get("severity").is_some() {
                warnings += 1
            } else {
                errors += 1
            }
        }
        results.push(json!({"page":page_idx,"title":page.get("title"),"row_px":row*scale,"tiles":tiles,"issues":issues,"scroll_px":((end-bottom).max(0.)*scale).ceil()}));
    }
    json!({"ok":errors==0&&error.is_none(),"validation_error":error,"errors":if errors==0&&error.is_some(){1}else{errors},"warnings":warnings,
 "viewport":{"width":width,"height":height,"scale":scale,"units":"safe-area points","origin":"top left at scroll zero"},
 "geometry":{"column_px":unit*scale,"row_px":f64::from(ROW)*scale,"gutter_px":gap*2.*scale,"grid_top_px":f64::from(TOP)*scale,"canvas_width_px":canvas*scale,"canvas_left_px":offset*scale},
 "text_metrics":"estimated, verify with profile-preview","pages":results})
}
