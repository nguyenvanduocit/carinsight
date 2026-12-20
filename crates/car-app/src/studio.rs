//! Bounded native renderer for profile-defined instruments.
use crate::Screen;
use car_core::{
    layout,
    profile::{Cell, Profile, Widget},
    studio::{self, Layer, rgb},
};
use gui::{
    Color, Div, Figure, Path, Signal, component::dynamic_view, div, figures, prelude::*, text,
};

/// `row` is the page's current row height ([`layout::row_height`]).
pub fn tile(
    state: Signal<Screen>,
    widget: &Widget,
    cell: &Cell,
    profile: &Profile,
    row: impl Fn() -> f32 + Copy + 'static,
) -> Div {
    let ratio = f32::from(cell.w) / f32::from(profile.grid.columns);
    let rows = f32::from(cell.h);
    let height = move || (row() * rows - 2. * layout::GAP).max(1.);
    let bg = widget
        .options
        .get("background")
        .and_then(|v| v.as_str())
        .and_then(rgb)
        .unwrap_or(0x121b23);
    let seconds = widget
        .options
        .get("window_s")
        .and_then(|v| v.as_u64())
        .unwrap_or(120);
    let mut tile = div()
        .position(Position::Relative)
        .size(pct(100.))
        .background(Color::hex(bg))
        .radius(12.)
        .overflow(Overflow::Hidden);
    for l in studio::layers(widget).unwrap_or_default() {
        let id = if l.source == 0 {
            &widget.signal
        } else {
            widget.series.get(l.source - 1).unwrap_or(&widget.signal)
        }
        .clone();
        let signal = profile.signals.iter().find(|s| s.id == id).cloned();
        let plot = l.is_plot();
        let live = !l.bands.is_empty()
            || matches!(
                l.kind.as_str(),
                "value" | "status" | "ring" | "needle" | "segments" | "bar" | "tank"
            );
        let key = move || {
            let screen = gui::environment::window_size()
                .unwrap_or((390., 844.))
                .0
                .min(layout::MAX_WIDTH);
            let width = ((screen - 2. * layout::SIDE) * ratio - 2. * layout::GAP).max(1.);
            if !live && !plot {
                return ((width.to_bits(), height().to_bits()), None, Vec::new());
            }
            state.with(|s| {
                let values: Vec<_> = if plot {
                    s.model
                        .history
                        .get(&id)
                        .into_iter()
                        .flatten()
                        .filter(|(at, _)| at.elapsed().as_secs() <= seconds)
                        .map(|(_, v)| v.to_bits())
                        .collect()
                } else {
                    vec![]
                };
                (
                    (width.to_bits(), height().to_bits()),
                    s.model.values.get(&id).map(|n| n.to_bits()),
                    values,
                )
            })
        };
        let layer = div()
            .position(Position::Absolute)
            .left(pct(l.x))
            .top(pct(l.y))
            .width(pct(l.w))
            .height(pct(l.h))
            .overflow(Overflow::Hidden);
        tile = tile.child(layer.child(dynamic_view(
            key,
            move |((width, height), value, history)| {
                let w = f32::from_bits(*width) * l.w / 100.;
                let h = f32::from_bits(*height) * l.h / 100.;
                let n = value.map(f64::from_bits);
                let band = l
                    .bands
                    .iter()
                    .rev()
                    .find(|b| n.is_some_and(|v| v >= b.from));
                let color =
                    Color::hex(rgb(band.map_or(&l.color, |b| &b.color)).unwrap_or_default());
                let box_ = div()
                    .size(pct(100.))
                    .display(Display::Flex)
                    .align_items(Align::Center);
                if l.is_text() {
                    let label = match l.kind.as_str() {
                        "value" => n
                            .map(|v| {
                                signal
                                    .as_ref()
                                    .and_then(|s| s.label(v))
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| format!("{:.*}{}", l.decimals, v, l.suffix))
                            })
                            .unwrap_or_else(|| "–".into()),
                        "status" if n.is_none() => "–".into(),
                        "status" => band
                            .and_then(|b| b.text.clone())
                            .unwrap_or_else(|| l.text.clone()),
                        _ => l.text.clone(),
                    };
                    box_.justify_content(match l.align.as_str() {
                        "left" => Justify::Start,
                        "right" => Justify::End,
                        _ => Justify::Center,
                    })
                    .child(
                        text(label)
                            .text_size(l.size)
                            .font_weight(l.weight)
                            .text_color(color)
                            .truncate(true),
                    )
                } else {
                    box_.child(
                        figures(draw(&l, w, h, n, history, color))
                            .width(w)
                            .height(h),
                    )
                }
            },
        )));
    }
    tile
}

fn draw(l: &Layer, w: f32, h: f32, n: Option<f64>, history: &[u64], color: Color) -> Vec<Figure> {
    let mut out = vec![];
    let track = Color::hex(rgb(&l.track).unwrap_or_default());
    let norm = |v: f64| ((v - l.min) / (l.max - l.min)).clamp(0., 1.) as f32;
    let f = n.map_or(0., norm);
    let count = l.count as f32;
    let stroke = l.stroke.min(w.min(h) * 0.45);
    match l.kind.as_str() {
        "rect" => out.push(Path::rect(0., 0., w, h).fill(color)),
        "dot" => out.push(Path::circle(w / 2., h / 2., w.min(h) / 2.).fill(color)),
        "bar" | "tank" => {
            out.push(Path::rect(0., 0., w, h).fill(track));
            if f > 0. {
                out.push(
                    if l.kind == "tank" {
                        Path::rect(0., h * (1. - f), w, h * f)
                    } else {
                        Path::rect(0., 0., w * f, h)
                    }
                    .fill(color),
                );
            }
        }
        "segments" => {
            for i in 0..l.count {
                let step = w / count;
                out.push(Path::rect(i as f32 * step, 0., step * 0.79, h).fill(
                    if (i as f32 + 0.5) <= f * count {
                        color
                    } else {
                        track
                    },
                ));
            }
        }
        "grid" => {
            for i in 1..l.count {
                let t = i as f32 / count;
                out.push(Path::rect(w * t, 0., stroke, h).fill(color));
                out.push(Path::rect(0., h * t, w, stroke).fill(color));
            }
        }
        "ring" | "ticks" | "needle" => {
            let radius = (w.min(h) - stroke) * 0.5;
            let point = |t: f32, r: f32| {
                let a = (l.start + l.sweep * t).to_radians();
                (w / 2. + a.sin() * radius * r, h / 2. - a.cos() * radius * r)
            };
            let line = |t, r1, r2| {
                let (x, y) = point(t, r1);
                let (u, v) = point(t, r2);
                Path::builder()
                    .move_to(x, y)
                    .line_to(u, v)
                    .stroke(color, stroke)
            };
            if l.kind == "needle" {
                if n.is_some() {
                    out.push(line(f, 0., 1.));
                    out.push(Path::circle(w / 2., h / 2., (stroke * 1.6).min(radius)).fill(color));
                }
            } else if l.kind == "ticks" {
                for i in 0..=l.count {
                    out.push(line(
                        i as f32 / count,
                        if i % 5 == 0 { 0.85 } else { 0.93 },
                        1.,
                    ));
                }
            } else {
                let arc = |end: f32, c| {
                    let (x, y) = point(0., 1.);
                    let mut p = Path::builder().move_to(x, y);
                    let steps = (l.sweep.abs() * end / 3.).ceil().max(1.) as usize;
                    for i in 1..=steps {
                        let (x, y) = point(i as f32 * end / steps as f32, 1.);
                        p = p.line_to(x, y);
                    }
                    p.stroke(c, stroke)
                };
                out.push(arc(1., track));
                if f > 0. {
                    out.push(arc(f, color));
                }
            }
        }
        "path" => {
            let mut p = Path::builder();
            for (i, [x, y]) in l.points.iter().enumerate() {
                let (x, y) = (x * w / 100., y * h / 100.);
                p = if i == 0 {
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            }
            out.push(if l.fill {
                p.close().fill(color)
            } else {
                p.stroke(color, stroke)
            });
        }
        _ if l.is_plot() && history.len() >= 2 => {
            let mut p = Path::builder();
            let mut last = 0.;
            for (i, v) in history.iter().enumerate() {
                let x = w * i as f32 / (history.len() - 1) as f32;
                let y = h * (1. - norm(f64::from_bits(*v)));
                if l.kind == "columns" {
                    let step = w / history.len() as f32;
                    if y < h {
                        out.push(Path::rect(i as f32 * step, y, step * 0.8, h - y).fill(color));
                    }
                    continue;
                }
                p = if i == 0 {
                    p.move_to(x, y)
                } else if l.kind == "step" {
                    p.line_to(x, last).line_to(x, y)
                } else {
                    p.line_to(x, y)
                };
                last = y;
            }
            if l.kind == "area" {
                out.push(p.line_to(w, h).line_to(0., h).close().fill(color));
            } else if l.kind != "columns" {
                out.push(p.stroke(color, stroke));
            }
        }
        _ => {}
    }
    out
}
