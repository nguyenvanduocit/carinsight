//! Declarative instrument layers. Inputs are indexes into the validated widget dependencies.
use crate::profile::Widget;
use serde::Deserialize;
use serde_json::{Value, json};

pub const KINDS: &[&str] = &[
    "label", "value", "status", "rect", "dot", "bar", "tank", "segments", "ticks", "ring",
    "needle", "trace", "area", "columns", "step", "path", "grid",
];

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub from: f64,
    pub color: String,
    pub text: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Layer {
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub source: usize,
    pub min: f64,
    pub max: f64,
    pub color: String,
    pub track: String,
    pub text: String,
    pub sample: String,
    pub suffix: String,
    pub size: f32,
    pub weight: u16,
    pub align: String,
    pub decimals: usize,
    pub start: f32,
    pub sweep: f32,
    pub stroke: f32,
    pub count: usize,
    pub bands: Vec<Band>,
    pub points: Vec<[f32; 2]>,
    pub fill: bool,
}
impl Default for Layer {
    fn default() -> Self {
        Self {
            kind: String::new(),
            x: 0.,
            y: 0.,
            w: 100.,
            h: 100.,
            source: 0,
            min: 0.,
            max: 100.,
            color: "#72edbf".into(),
            track: "#273640".into(),
            text: String::new(),
            sample: String::new(),
            suffix: String::new(),
            size: 16.,
            weight: 600,
            align: "center".into(),
            decimals: 0,
            start: -135.,
            sweep: 270.,
            stroke: 3.,
            count: 12,
            bands: vec![],
            points: vec![],
            fill: false,
        }
    }
}
pub fn rgb(s: &str) -> Option<u32> {
    let hex = s.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(hex, 16).ok())?
}
impl Layer {
    pub fn is_text(&self) -> bool {
        matches!(self.kind.as_str(), "label" | "value" | "status")
    }
    pub fn is_plot(&self) -> bool {
        matches!(self.kind.as_str(), "trace" | "area" | "step" | "columns")
    }
    pub fn parse(v: &Value, extra: usize) -> Result<Self, String> {
        let l: Self = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
        if !KINDS.contains(&l.kind.as_str()) || l.source > extra {
            return Err("unknown layer kind or source index".into());
        }
        if !(l.x >= 0.
            && l.y >= 0.
            && l.w > 0.
            && l.h > 0.
            && l.x + l.w <= 100.
            && l.y + l.h <= 100.)
        {
            return Err("layer outside 0..100".into());
        }
        if !(l.min < l.max
            && (l.max - l.min).is_finite()
            && (1..=64).contains(&l.count)
            && (0.5..=48.).contains(&l.stroke)
            && l.start.abs() <= 360.
            && (1. ..=360.).contains(&l.sweep.abs()))
        {
            return Err("invalid scale, count, stroke or angles".into());
        }
        if !matches!(l.align.as_str(), "left" | "center" | "right")
            || !(8. ..=108.).contains(&l.size)
            || !(100..=900).contains(&l.weight)
            || l.decimals > 5
            || l.text.len() > 128
            || l.suffix.len() > 24
            || l.sample.len() > 128
        {
            return Err("invalid typography".into());
        }
        if rgb(&l.color).is_none()
            || rgb(&l.track).is_none()
            || l.bands.len() > 12
            || l.bands
                .iter()
                .any(|b| rgb(&b.color).is_none() || b.text.as_ref().is_some_and(|t| t.len() > 128))
            || !l.bands.is_sorted_by(|a, b| a.from < b.from)
        {
            return Err("expected #RRGGBB and ascending bands".into());
        }
        if l.points.len() > 64
            || (l.kind == "path" && l.points.len() < 2)
            || l.points.iter().flatten().any(|p| !(0. ..=100.).contains(p))
        {
            return Err("path needs 2..64 points in 0..100".into());
        }
        Ok(l)
    }
}
pub fn layers(w: &Widget) -> Result<Vec<Layer>, String> {
    let list = w
        .options
        .get("layers")
        .and_then(Value::as_array)
        .filter(|a| (1..=32).contains(&a.len()))
        .ok_or("canvas needs 1..32 layers")?;
    list.iter()
        .enumerate()
        .map(|(i, v)| {
            Layer::parse(v, w.series.len()).map_err(|e| format!("{} layer {i}: {e}", w.id))
        })
        .collect()
}

pub fn library(kind: Option<&str>) -> Value {
    let examples: Value = serde_json::from_str(include_str!("recipes.json")).unwrap_or_default();
    let recipes: Vec<_> = examples
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| kind.is_none_or(|k| w["type"] == k))
        .collect();
    json!({"types":crate::layout::TYPES,"recipes":recipes,"usage":"Copy a recipe into widgets. Give it a unique id, replace signal and series with profile IDs, then reference it in grid.pages[].cells by widget id. Run check_layout with the whole profile before publishing.",
 "draw":{"min_app":3,"usage":"draw is an array of 1..128 native calls in paint order, one key per call. Coordinates are 0..100 percent of width or height, radii percent of shorter side. Replace any coordinate or angle by [signalId,inMin,inMax,outMin,outMax] for a clamped linear map. Angles clockwise from top. Fonts, strokes and corner radii in points. Colors #RRGGBB or #RRGGBBAA. Bind IDs in signal or series. Call check_draw with sample data and history keyed by signal ID.",
 "calls":["line(x,y,x2,y2,color,stroke)","rect(x,y,w,h,color,corner)","circle(x,y,r,color,strokeOrZeroToFill)","arc(x,y,r,start,sweep,color,stroke)","path([[x,y],...],color,stroke)","polygon([[x,y],...],color)","text(label,x,y,size,color)","value(id,x,y,size,color,decimals,suffix)","trace(id,x,y,w,h,min,max,color,stroke)"]},
 "canvas":{"min_app":2,"layers":KINDS,"coordinates":"1..32 layers painted in array order. x,y,w,h are percentages of tile, defaults 0,0,100,100. Paths use local percentages in points [[x,y],...], fill optional. Overlap graphics freely. Text overlap warns.",
 "data":"source 0 = signal, 1..7 = series entries in order. min/max default 0/100. window_s 1..120 on widget. Sorted bands [{from,color,text?}] override color and status text at value >= from. Missing value displays dash.",
 "style":"Widget background and layer color,track use #RRGGBB. Text uses text, size 8..108 pt, weight 100..900, align left/center/right, decimals 0..5, suffix, sample for width check. Angles clockwise from top, start -135, sweep 270 (+/-360), stroke 0.5..48 pt, count 1..64.",
 "palettes":[["#101827","#60DCFF","#E8F5FF"],["#211B18","#FFAD5A","#FFF1D9"],["#102623","#77F6B6","#C6FFF0"],["#211A30","#C0A5FF","#FF92C8"]]}})
}
