//! Bounded, in-memory series. The dashboard shares timestamps across channels, including paired X and Y samples.
use crate::Screen;
use car_core::profile::Widget;
use gui::{Color, Figure, Path};
use std::time::Instant;

pub const COLORS: [u32; 4] = [0x6ee7a0, 0x69baff, 0xffbe67, 0xd8a7ff];
pub fn palette(i: usize) -> Color {
    Color::hex(COLORS.get(i).copied().unwrap_or(0xffffff))
}
type Series = Vec<(Instant, u64)>;
pub fn readings(screen: &Screen, w: &Widget) -> Vec<Series> {
    let secs = w
        .options
        .get("window_s")
        .and_then(|v| v.as_u64())
        .unwrap_or(120);
    std::iter::once(&w.signal)
        .chain(&w.series)
        .map(|id| {
            screen
                .model
                .history
                .get(id)
                .into_iter()
                .flatten()
                .filter(|(at, _)| at.elapsed().as_secs() <= secs)
                .map(|(at, v)| (*at, v.to_bits()))
                .collect()
        })
        .collect()
}

fn bounds(points: impl Iterator<Item = f64>) -> (f64, f64) {
    let (a, b) = points.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    });
    if !a.is_finite() {
        return (0., 1.);
    }
    if a == b { (a - 0.5, b + 0.5) } else { (a, b) }
}
fn norm(v: f64, (a, b): (f64, f64)) -> f32 {
    ((v - a) / (b - a)).clamp(0., 1.) as f32
}

pub fn plot(w: &Widget, series: &[Series], width: f32, height: f32) -> Vec<Figure> {
    let mut out = Vec::new();
    let kind = w.kind.as_str();
    let Some(first) = series.first().filter(|s| !s.is_empty()) else {
        return out;
    };
    let mut limits = bounds(series.iter().flatten().map(|(_, v)| f64::from_bits(*v)));
    if let Some(lo) = w.options.get("min").and_then(|v| v.as_f64()) {
        limits.0 = lo
    }
    if let Some(hi) = w.options.get("max").and_then(|v| v.as_f64()) {
        limits.1 = hi
    }
    if limits.1 <= limits.0 {
        limits.1 = limits.0 + 1.
    }
    let width = width - 8.;
    let height = height - 8.;
    let y = |v| 4. + (1. - norm(v, limits)) * height;
    let green = palette(0);
    if kind != "spark" {
        for row in 0..3 {
            let top = 4. + row as f32 * height / 2.;
            out.push(Path::rect(4., top, width, 1.).fill(Color::hex(0x30363d)));
        }
    }
    match kind {
        "histogram" => {
            let mut bins = [0usize; 12];
            for &(_, v) in first {
                let i = ((norm(f64::from_bits(v), limits) * 12.) as usize).min(11);
                if let Some(count) = bins.get_mut(i) {
                    *count += 1;
                }
            }
            let peak = bins.iter().max().copied().unwrap_or(1).max(1) as f32;
            for (i, n) in bins.into_iter().enumerate() {
                let h = n as f32 / peak * height;
                if n > 0 {
                    out.push(
                        Path::rect(
                            4. + i as f32 * width / 12.,
                            height + 4. - h,
                            width / 12. - 2.,
                            h,
                        )
                        .fill(green),
                    );
                }
            }
        }
        "scatter" => {
            let Some(second) = series.get(1) else {
                return out;
            };
            let xs = bounds(first.iter().map(|(_, v)| f64::from_bits(*v)));
            let ys = bounds(second.iter().map(|(_, v)| f64::from_bits(*v)));
            for &(at, v) in first {
                if let Ok(i) = second.binary_search_by_key(&at, |p| p.0)
                    && let Some((_, s)) = second.get(i)
                {
                    out.push(
                        Path::circle(
                            4. + norm(f64::from_bits(v), xs) * width,
                            4. + (1. - norm(f64::from_bits(*s), ys)) * height,
                            2.6,
                        )
                        .fill(green),
                    );
                }
            }
        }
        "columns" => {
            let n = first.len().min(24);
            let stride = width / n as f32;
            let zero = y(0.);
            for (i, (_, v)) in first.iter().skip(first.len() - n).enumerate() {
                let top = y(f64::from_bits(*v));
                out.push(
                    Path::rect(
                        4. + i as f32 * stride,
                        zero.min(top),
                        stride - 1.5,
                        (zero - top).abs().max(1.),
                    )
                    .fill(green),
                );
            }
        }
        _ => {
            let Some(origin) = series.iter().flatten().map(|v| v.0).min() else {
                return out;
            };
            let elapsed = |at: Instant| at.saturating_duration_since(origin).as_secs_f32();
            let span = series
                .iter()
                .flatten()
                .map(|v| elapsed(v.0))
                .fold(0.001f32, f32::max);
            for (i, s) in series.iter().enumerate() {
                let mut path = Path::builder();
                let mut last = None;
                let mut start = 0.;
                for &(at, v) in s {
                    let x = 4. + elapsed(at) * width / span;
                    let top = y(f64::from_bits(v));
                    if let Some((_, prev)) = last {
                        if kind == "step" {
                            path = path.line_to(x, prev);
                        }
                        path = path.line_to(x, top);
                    } else {
                        start = x;
                        path = path.move_to(x, top);
                    }
                    last = Some((x, top));
                }
                if let Some((x, top)) = last {
                    if s.len() > 1 {
                        if kind == "area" {
                            out.push(
                                path.clone()
                                    .line_to(x, height + 4.)
                                    .line_to(start, height + 4.)
                                    .close()
                                    .fill(Color::hex(0x174632)),
                            );
                        }
                        out.push(path.stroke(palette(i), 2.));
                    }
                    out.push(Path::circle(x, top, 2.6).fill(palette(i)));
                }
            }
        }
    }
    out
}
