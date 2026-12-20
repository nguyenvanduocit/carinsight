//! Named drawing calls only. Numeric inputs are constants, PID values or clamped linear maps.
use crate::profile::Widget;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Op {
    Path {
        points: Vec<[f32; 2]>,
        color: String,
        stroke: f32,
        fill: bool,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: String,
        radius: f32,
    },
    Circle {
        x: f32,
        y: f32,
        r: f32,
        color: String,
        stroke: f32,
    },
    Text {
        x: f32,
        y: f32,
        size: f32,
        text: String,
        color: String,
        align: String,
        weight: u16,
    },
}
pub fn rgba(s: &str) -> Option<(u32, f32)> {
    let h = s.strip_prefix('#')?;
    if !matches!(h.len(), 6 | 8) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(if h.len() == 8 {
        (n >> 8, (n & 255) as f32 / 255.)
    } else {
        (n, 1.)
    })
}

pub fn report(ops: &[Op], w: f32, h: f32) -> Value {
    let mut labels = Vec::new();
    let mut issues = vec![];
    for (i, op) in ops.iter().enumerate() {
        let Op::Text {
            x,
            y,
            text,
            size,
            align,
            ..
        } = op
        else {
            continue;
        };
        let width = text
            .chars()
            .map(|c| if c.is_ascii() { 0.59 } else { 1.0 })
            .sum::<f32>()
            * size;
        let left = match align.as_str() {
            "left" => *x,
            "right" => x - width,
            _ => x - width / 2.,
        };
        let (top, right, bottom) = (y - size * 0.6, left + width, y + size * 0.6);
        if left < 0. || top < 0. || right > w || bottom > h {
            issues
                .push(json!({"code":"text_may_clip","command":i,"bounds":[left,top,right,bottom]}));
        }
        for &(j, l, t, r, b) in &labels {
            let overlap = (right.min(r) - left.max(l), bottom.min(b) - top.max(t));
            if overlap.0 > 0. && overlap.1 > 0. {
                issues.push(
                    json!({"code":"text_overlap","commands":[j,i],"intersection_pt":overlap}),
                );
            }
        }
        labels.push((i, left, top, right, bottom));
    }
    json!({"width":w,"height":h,"issues":issues,"commands":ops})
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
enum Num {
    Constant(f32),
    Map((String, f64, f64, f32, f32)),
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
enum Call {
    Line(Num, Num, Num, Num, String, f32),
    Rect(Num, Num, Num, Num, String, f32),
    Circle(Num, Num, Num, String, f32),
    Arc(Num, Num, Num, Num, Num, String, f32),
    Path(Vec<[Num; 2]>, String, f32),
    Polygon(Vec<[Num; 2]>, String),
    Text(String, Num, Num, f32, String),
    Value(String, Num, Num, f32, String, usize, String),
    Trace(String, Num, Num, Num, Num, f64, f64, String, f32),
}

#[derive(Debug)]
pub struct Program(Vec<Call>);
impl Program {
    pub fn traces(&self) -> Vec<String> {
        self.0
            .iter()
            .filter_map(|c| {
                if let Call::Trace(id, ..) = c {
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn compile(w: &Widget) -> Result<Self, String> {
        let list = w
            .options
            .get("draw")
            .and_then(Value::as_array)
            .filter(|a| (1..=128).contains(&a.len()))
            .ok_or("draw needs 1..128 calls")?;
        let known = |id: &str| id == w.signal || w.series.iter().any(|s| s == id);
        let mut calls = vec![];
        let mut budget = 0;
        for (i, item) in list.iter().enumerate() {
            let err = |s: &str| format!("{} draw[{i}]: {s}", w.id);
            let call: Call =
                serde_json::from_value(item.clone()).map_err(|e| err(&e.to_string()))?;
            // Validate every argument before an instruction can be mounted, including absent signals.
            let check = |a: &Num, lo: f32, hi: f32| {
                let valid = |v: f32| v >= lo && v <= hi;
                match a {
                    Num::Constant(v) => valid(*v),
                    Num::Map((id, l, h, a, b)) => {
                        known(id) && l < h && (h - l).is_finite() && valid(*a) && valid(*b)
                    }
                }
            };
            let pos = |a: &Num| check(a, 0., 100.);
            let width = |s: f32| (0.1..=64.).contains(&s);
            let label = |s: f32| (6. ..=160.).contains(&s);
            let (color, ok, cost) = match &call {
                Call::Line(x, y, u, v, c, s) => {
                    (c, pos(x) && pos(y) && pos(u) && pos(v) && width(*s), 2)
                }
                Call::Rect(x, y, w, h, c, r) => (
                    c,
                    pos(x) && pos(y) && pos(w) && pos(h) && (0. ..=128.).contains(r),
                    4,
                ),
                Call::Circle(x, y, r, c, s) => {
                    (c, pos(x) && pos(y) && pos(r) && (0. ..=64.).contains(s), 4)
                }
                Call::Arc(x, y, r, a, b, c, s) => (
                    c,
                    pos(x)
                        && pos(y)
                        && pos(r)
                        && check(a, -360., 360.)
                        && check(b, -360., 360.)
                        && width(*s),
                    121,
                ),
                Call::Path(p, c, s) => (
                    c,
                    (2..=240).contains(&p.len()) && p.iter().flatten().all(pos) && width(*s),
                    p.len(),
                ),
                Call::Polygon(p, c) => (
                    c,
                    (3..=240).contains(&p.len()) && p.iter().flatten().all(pos),
                    p.len(),
                ),
                Call::Text(t, x, y, s, c) => (
                    c,
                    pos(x) && pos(y) && label(*s) && t.len() <= 128 && !t.contains(['\r', '\n']),
                    1,
                ),
                Call::Value(id, x, y, s, c, d, suffix) => (
                    c,
                    known(id)
                        && pos(x)
                        && pos(y)
                        && label(*s)
                        && *d <= 5
                        && suffix.len() <= 32
                        && !suffix.contains(['\r', '\n']),
                    1,
                ),
                Call::Trace(id, x, y, w, h, lo, hi, c, s) => (
                    c,
                    known(id)
                        && pos(x)
                        && pos(y)
                        && pos(w)
                        && pos(h)
                        && lo < hi
                        && (hi - lo).is_finite()
                        && width(*s),
                    240,
                ),
            };
            if !ok || rgba(color).is_none() {
                return Err(err("invalid coordinates, signal, range or color"));
            }
            budget += cost;
            if budget > 4096 {
                return Err(err("over 4096 vertices"));
            }
            calls.push(call);
        }
        Ok(Self(calls))
    }

    pub fn render(&self, data: &Value, history: &Value, w: f32, h: f32) -> Vec<Op> {
        let mut ops = Vec::with_capacity(self.0.len());
        for call in &self.0 {
            if let Some(op) = call.paint(data, history, w, h) {
                ops.push(op)
            }
        }
        ops
    }
}

impl Call {
    fn paint(&self, data: &Value, history: &Value, w: f32, h: f32) -> Option<Op> {
        let read = |v: &Num| match v {
            Num::Constant(n) => Some(*n),
            Num::Map((id, l, h, a, b)) => {
                Some(a + (b - a) * ((data.get(id)?.as_f64()? - l) / (h - l)).clamp(0., 1.) as f32)
            }
        };
        let x = |v: &Num| read(v).map(|n| n * w / 100.);
        let y = |v: &Num| read(v).map(|n| n * h / 100.);
        let radius = |v: &Num| read(v).map(|n| n * w.min(h) / 100.);
        let line = |points, color: &str, stroke| Op::Path {
            points,
            color: color.into(),
            stroke,
            fill: false,
        };
        let text = |text, u, v, size, c: &str, weight| {
            Some(Op::Text {
                x: x(u)?,
                y: y(v)?,
                text,
                size,
                color: c.into(),
                weight,
                align: "center".into(),
            })
        };
        Some(match self {
            Self::Line(a, b, u, v, c, s) => line(vec![[x(a)?, y(b)?], [x(u)?, y(v)?]], c, *s),
            Self::Rect(a, b, u, v, c, r) => Op::Rect {
                x: x(a)?,
                y: y(b)?,
                w: x(u)?,
                h: y(v)?,
                color: c.clone(),
                radius: *r,
            },
            Self::Circle(a, b, r, c, s) => Op::Circle {
                x: x(a)?,
                y: y(b)?,
                r: radius(r)?,
                color: c.clone(),
                stroke: *s,
            },
            Self::Arc(a, b, r, start, sweep, c, s) => {
                let (cx, cy, r, start, sweep) =
                    (x(a)?, y(b)?, radius(r)?, read(start)?, read(sweep)?);
                if sweep == 0. || r == 0. {
                    return None;
                }
                let n = (sweep.abs() / 3.).ceil().max(2.) as usize;
                line(
                    (0..=n)
                        .map(|i| {
                            let t = (start + sweep * i as f32 / n as f32).to_radians();
                            [cx + r * t.sin(), cy - r * t.cos()]
                        })
                        .collect(),
                    c,
                    *s,
                )
            }
            Self::Path(p, c, _) | Self::Polygon(p, c) => {
                let points = p
                    .iter()
                    .map(|[a, b]| Some([x(a)?, y(b)?]))
                    .collect::<Option<Vec<_>>>()?;
                if let Self::Path(_, _, s) = self {
                    line(points, c, *s)
                } else {
                    Op::Path {
                        points,
                        fill: true,
                        color: c.clone(),
                        stroke: 1.,
                    }
                }
            }
            Self::Text(t, a, b, size, c) => return text(t.clone(), a, b, *size, c, 600),
            Self::Value(id, a, b, size, c, d, suffix) => {
                let t = data
                    .get(id)
                    .and_then(Value::as_f64)
                    .map_or_else(|| "–".into(), |n| format!("{n:.d$}{suffix}"));
                return text(t, a, b, *size, c, 800);
            }
            Self::Trace(id, a, b, u, v, lo, hi, c, s) => {
                let samples = history.get(id)?.as_array()?;
                let n = samples.len().min(240);
                if n < 2 {
                    return None;
                }
                let (left, top, width, height) = (x(a)?, y(b)?, x(u)?, y(v)?);
                line(
                    samples
                        .iter()
                        .skip(samples.len() - n)
                        .enumerate()
                        .map(|(i, v)| {
                            let f = ((v.as_f64()? - lo) / (hi - lo)).clamp(0., 1.) as f32;
                            Some([
                                left + width * i as f32 / (n - 1) as f32,
                                top + height * (1. - f),
                            ])
                        })
                        .collect::<Option<Vec<_>>>()?,
                    c,
                    *s,
                )
            }
        })
    }
}

pub fn check(input: &Value) -> Result<Value, String> {
    let widget: Widget =
        serde_json::from_value(input.get("widget").ok_or("missing widget")?.clone())
            .map_err(|e| e.to_string())?;
    let dim =
        |k: &str, default: f64| input.get(k).and_then(Value::as_f64).unwrap_or(default) as f32;
    let (w, h) = (dim("width", 356.), dim("height", 282.));
    if widget.kind != "draw" || !(1. ..=4096.).contains(&w) || !(1. ..=4096.).contains(&h) {
        return Err("expected a draw widget and valid dimensions".into());
    }
    let ops = Program::compile(&widget)?.render(&input["data"], &input["history"], w, h);
    Ok(report(&ops, w, h))
}
