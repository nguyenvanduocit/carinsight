//! Server-defined pages. Only the layout is remounted when the profile changes.
//! Values are reactive leaves, so live readings never reset a swipe or scroll position.
use crate::charts;
use crate::{
    Screen,
    logger::{Link, Need},
};
use car_core::layout;
use car_core::profile::{Profile, Widget};
use gui::component::dynamic_view;
use gui::prelude::*;
use gui::{Color, Div, Figure, Path, PathBuilder, Signal, div, figures, text, text_bound};
use shadcn::{CarouselProps, carousel, theme};
use std::time::{Duration, Instant};
const GREEN: u32 = 0x6ee7a0;
const RED: u32 = 0xef4444;
const AMBER: u32 = 0xf59e0b;
const TRACK: u32 = 0x303338;
const SWEEP_FROM: f32 = -0.75 * std::f32::consts::PI;
const SWEEP: f32 = 1.5 * std::f32::consts::PI;
// The home indicator occupies the middle of the bottom strip. Keep the pager above it.
fn bottom_clearance(bottom: f32) -> f32 {
    bottom.min(18.)
}
fn row() -> Div {
    div().display(Display::Flex).align_items(Align::Center)
}
fn column() -> Div {
    div()
        .display(Display::Flex)
        .flex_direction(FlexDirection::Column)
}

pub fn view(
    state: Signal<Screen>,
    now: Signal<Instant>,
    needs: std::sync::mpsc::Sender<Need>,
) -> gui::Element {
    view_at(state, now, needs, 0)
}

pub fn view_at(
    state: Signal<Screen>,
    now: Signal<Instant>,
    needs: std::sync::mpsc::Sender<Need>,
    initial: usize,
) -> gui::Element {
    let t = theme();
    let inset = move || gui::environment::safe_area().unwrap_or_default();
    let page = Signal::new(initial);
    let key = move || state.with(|s| s.model.profile.as_ref().map(|p| p.key()));
    gui::watch(key, move |_, _| page.set(0));
    gui::watch(
        move || page.get(),
        move |p, _| {
            let _ = needs.send(Need { page: *p });
        },
    );
    let connected = move || state.with(|s| s.model.link == Link::Connected);
    let status = move || {
        state.with(|s| match s.model.link {
            Link::Connected if s.model.logging => "Recording".into(),
            Link::Lost(_) => "Disconnected".to_owned(),
            Link::Searching => "Looking for adapter".into(),
            Link::Connecting => "Checking vehicle".into(),
            Link::CarOff => "Waiting for ECU".into(),
            Link::Connected => "Connected".into(),
        })
    };
    div()
        .size(pct(100.))
        .background(Color::hex(0x080a0c))
        .text_color(t.foreground)
        .display(Display::Flex)
        .justify_content(Justify::Center)
        .child(
            column()
                .width(pct(100.))
                .height(pct(100.))
                .max_width(layout::MAX_WIDTH)
                .padding_top(move || inset().top)
                .child(
                    row()
                        .padding_x(9.)
                        .height(layout::TOP)
                        .flex_shrink(0.)
                        .gap(7.)
                        .child(
                            text_bound(move || {
                                state.with(|s| {
                                    s.model
                                        .profile
                                        .as_ref()
                                        .and_then(|p| p.grid.pages.get(page.get()))
                                        .map_or_else(
                                            || "Diagnostics".to_owned(),
                                            |pg| pg.title.clone(),
                                        )
                                })
                            })
                            .text_size(move || {
                                let width =
                                    gui::environment::window_size().unwrap_or((390., 844.)).0;
                                let len = state.with(|s| {
                                    s.model
                                        .profile
                                        .as_ref()
                                        .and_then(|p| p.grid.pages.get(page.get()))
                                        .map_or(11, |pg| pg.title.chars().count())
                                });
                                ((width - 178.) / (0.61 * len.max(1) as f32)).clamp(16., 26.)
                            })
                            .font_weight(800)
                            .truncate(true)
                            .flex(Flex::grow(1.))
                            .min_width(0.),
                        )
                        .child(
                            div()
                                .size(7.)
                                .flex_shrink(0.)
                                .radius(4.)
                                .background(move || {
                                    Color::hex(if connected() { GREEN } else { AMBER })
                                }),
                        )
                        .child(
                            text_bound(status)
                                .text_size(13.)
                                .flex_shrink(0.)
                                .text_color(t.muted_foreground),
                        ),
                )
                .child(
                    div()
                        .flex(Flex::grow(1.))
                        .min_height(0.)
                        .display(Display::Flex)
                        .child(dynamic_view(key, move |_| {
                            let Some(p) = state.with(|s| s.model.profile.clone()) else {
                                return column()
                                    .width(pct(100.))
                                    .overflow(Overflow::Scroll)
                                    .padding(4.)
                                    .padding_bottom(move || bottom_clearance(inset().bottom) + 4.)
                                    .child(diagnostics(state, now, None));
                            };
                            let count = p.grid.pages.len();
                            let slides = carousel(page, CarouselProps::default(), move |cx| {
                                let track = cx.content(
                                    |d| d.height(pct(100.)),
                                    |parts| {
                                        (0..=count)
                                            .map(|index| {
                                                let pg = p.grid.pages.get(index);
                                                parts.item(|slide| {
                                                    slide.display(Display::Flex).child(
                                                        column()
                                                            .flex(Flex::grow(1.))
                                                            .min_width(0.)
                                                            .min_height(0.)
                                                            .overflow(Overflow::Scroll)
                                                            .padding_x(layout::SIDE)
                                                            .child(match pg {
                                                                Some(pg) => {
                                                                    grid(state, &p, pg, page, index)
                                                                }
                                                                None => diagnostics(
                                                                    state,
                                                                    now,
                                                                    Some(&p),
                                                                ),
                                                            }),
                                                    )
                                                })
                                            })
                                            .collect()
                                    },
                                );
                                cx.region(
                                    |d| d.width(pct(100.)).height(pct(100.)).display(Display::Flex),
                                    [track],
                                )
                            });
                            column()
                                .width(pct(100.))
                                .height(pct(100.))
                                .child(
                                    div()
                                        .display(Display::Flex)
                                        .flex(Flex::grow(1.))
                                        .min_height(0.)
                                        .child(slides),
                                )
                                .child(
                                    // The bar runs under the home indicator to the screen edge; its controls stay
                                    // above it.
                                    div()
                                        .flex_shrink(0.)
                                        .background(Color::hex(0x111418))
                                        .padding_bottom(move || bottom_clearance(inset().bottom))
                                        .child(footer(state, page, count)),
                                )
                        })),
                ),
        )
        .into_element()
}

fn footer(state: Signal<Screen>, page: Signal<usize>, last: usize) -> Div {
    let nav = move |back: bool| {
        let delta = if back { -1. } else { 1. };
        row()
            .size(45.)
            .justify_content(Justify::Center)
            .on_click(move |_| {
                page.set(if back {
                    page.get().checked_sub(1).unwrap_or(last)
                } else {
                    (page.get() + 1) % (last + 1)
                })
            })
            .child(
                figures(vec![
                    Path::builder()
                        .move_to(10. - delta * 3., 4.)
                        .line_to(10. + delta * 3., 10.)
                        .line_to(10. - delta * 3., 16.)
                        .stroke(Color::hex(0xd1d6db), 2.4),
                ])
                .size(20.),
            )
    };
    let shortcut = move |index: usize, label: &'static str| {
        row()
            .height(45.)
            .flex(Flex::grow(1.))
            .min_width(0.)
            .justify_content(Justify::Center)
            .on_click(move |_| page.set(index))
            .child(
                text(label)
                    .text_size(15.)
                    .font_weight(650)
                    .text_color(move || {
                        Color::hex(if page.get() == index { GREEN } else { 0xb1b7bf })
                    }),
            )
    };
    let issue =
        move || state.with(|s| s.upload_error.is_some() || matches!(s.model.link, Link::Lost(_)));
    row()
        .height(layout::FOOTER)
        .flex_shrink(0.)
        .padding_x(2.)
        .child(shortcut(0, "Home"))
        .child(
            row()
                .height(38.)
                .radius(21.)
                .background(Color::hex(0x1b1e23))
                .child(nav(true))
                .child(
                    row().width(58.).justify_content(Justify::Center).child(
                        text_bound(move || format!("{} / {}", page.get() + 1, last + 1))
                            .text_size(15.)
                            .font_weight(700),
                    ),
                )
                .child(nav(false)),
        )
        .child(
            shortcut(last, "Health").child(
                div()
                    .margin_left(4.)
                    .size(6.)
                    .radius(3.)
                    .display(move || {
                        if issue() {
                            Display::Flex
                        } else {
                            Display::None
                        }
                    })
                    .background(Color::hex(AMBER)),
            ),
        )
}

fn fact(
    state: Signal<Screen>,
    now: Signal<Instant>,
    label: &str,
    read: impl Fn(&Screen, Instant) -> String + 'static,
) -> Div {
    row()
        .gap(10.)
        .min_height(29.)
        .justify_content(Justify::Between)
        .child(
            text(label.to_owned())
                .text_size(15.)
                .text_color(Color::hex(0xaab1bb)),
        )
        .child(
            text_bound(move || state.with(|s| read(s, now.get())))
                .text_size(15.)
                .font_weight(600)
                .min_width(0.),
        )
}
fn card(title: &str) -> Div {
    column()
        .padding(10.)
        .radius(12.)
        .flex_shrink(0.)
        .background(Color::hex(0x171a1e))
        .child(
            text(title.to_owned())
                .text_size(19.)
                .font_weight(750)
                .text_color(Color::hex(GREEN))
                .margin_bottom(6.),
        )
}
fn diagnostics(state: Signal<Screen>, now: Signal<Instant>, p: Option<&Profile>) -> Div {
    let adapter = card("Adapter")
        .child(fact(state, now, "Bluetooth", |s, _| {
            match s.model.link {
                Link::Searching => "Scanning",
                Link::Connecting => "Connecting",
                Link::Connected => "Connected",
                Link::CarOff => "Waiting for ECU",
                Link::Lost(_) => "Disconnected",
            }
            .into()
        }))
        .child(fact(state, now, "Detail", |s, t| match s.model.link {
            Link::Lost(at) => format!("{} ago", ago(t.saturating_duration_since(at))),
            _ => s.model.status.clone(),
        }))
        .child(fact(state, now, "Voltage", |s, _| {
            s.model.voltage.clone().unwrap_or_else(|| "–".into())
        }))
        .child(fact(state, now, "Last reply", |s, t| {
            s.model.adapter.last_reply.map_or_else(
                || "No response yet".into(),
                |at| {
                    format!(
                        "{} ms · {} ago",
                        s.model.adapter.latency_ms,
                        ago(t.saturating_duration_since(at))
                    )
                },
            )
        }))
        .child(fact(state, now, "Requests / timeouts", |s, _| {
            format!(
                "{} / {}",
                s.model.adapter.requests, s.model.adapter.timeouts
            )
        }))
        .child(fact(state, now, "Resets / batch pauses", |s, _| {
            format!(
                "{} / {}",
                s.model.adapter.restarts, s.model.adapter.batch_rests
            )
        }));
    let server = card("Server")
        .child(fact(state, now, "Profile check", |s, t| {
            s.model.profile_check.as_ref().map_or_else(
                || "Not checked".into(),
                |(at, status)| format!("{status} · {} ago", ago(t.saturating_duration_since(*at))),
            )
        }))
        .child(fact(state, now, "Last upload", |s, t| {
            s.last_ok.map_or_else(
                || "None this session".into(),
                |at| format!("{} ago", ago(t.saturating_duration_since(at))),
            )
        }))
        .child(fact(state, now, "Upload queue", |s, _| {
            match &s.upload_error {
                Some(e) => format!("{} · {e}", s.queued),
                None if s.queued == 0 => "Empty".into(),
                None => format!("{} pending", s.queued),
            }
        }))
        .child(
            text(p.map_or_else(|| "No profile".into(), Profile::key))
                .text_size(13.)
                .text_color(Color::hex(0xaab1bb))
                .margin_top(6.),
        );
    let mut body = column().gap(4.).padding(2.).child(adapter).child(server);
    let Some(profile) = p else { return body };
    // Include dependencies of calculated CSV columns. Screen-only PIDs are intentionally absent.
    let mut ids = std::collections::BTreeSet::new();
    let mut todo: Vec<_> = profile
        .log
        .columns
        .iter()
        .map(|c| c.signal.as_str())
        .collect();
    while let Some(id) = todo.pop() {
        if ids.insert(id)
            && let Some(sig) = profile.signals.iter().find(|s| s.id == id)
        {
            todo.extend(sig.args.iter().map(String::as_str));
        }
    }
    let mut logged = Vec::new();
    for sig in profile
        .signals
        .iter()
        .filter(|s| ids.contains(s.id.as_str()))
    {
        let Some((header, request)) = sig.req.as_ref().and_then(|q| q.request().ok()) else {
            continue;
        };
        let wire = request.to_wire();
        let rate = match sig.rate.as_str() {
            "slow" => "10 s",
            "every_30s" => "30 s",
            _ => "row",
        };
        // A chart title may describe several PIDs. Keep diagnostics tied to the signal.
        let name = sig
            .options
            .get("name")
            .and_then(|s| s.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| match sig.id.as_str() {
                "rpm" => "Engine speed".into(),
                "speed" => "Vehicle speed".into(),
                "odometer" => "Odometer".into(),
                "torque_pct" => "Engine torque".into(),
                "RANGER_TOT" => "Transmission".into(),
                "map" => "Manifold pressure".into(),
                "baro" => "Barometric pressure".into(),
                "coolant" => "Coolant".into(),
                "oil" => "Engine oil".into(),
                "intake" => "Intake air".into(),
                "egt2" => "Exhaust gas".into(),
                "pedal" => "Accelerator pedal".into(),
                "load" => "Engine load".into(),
                "maf" => "Mass air flow".into(),
                "fuel_rate" => "Fuel rate".into(),
                _ => sig.id.replace('_', " "),
            });
        let id = sig.id.clone();
        let unit = sig.unit.clone();
        let tile = column()
            .padding_y(4.)
            .child(fact(state, now, &name, move |s, _| {
                if !matches!(s.model.link, Link::Connected) {
                    return "–".into();
                }
                s.model
                    .values
                    .get(&id)
                    .map_or_else(|| "–".into(), |v| format!("{v:.1} {unit}"))
            }))
            .child(
                text(format!("{header:03X}   ·   {}   ·   {rate}", wire.trim()))
                    .text_size(13.)
                    .text_color(Color::hex(0x8f99a6)),
            );
        logged.push(tile);
    }
    let count = logged.len();
    body = body.child(
        card(&format!("Log · {count} ECU signals"))
            .child(
                text(format!(
                    "{} CSV columns including derived values",
                    profile.log.columns.len()
                ))
                .text_size(13.)
                .text_color(Color::hex(0xaab1bb)),
            )
            .children(logged),
    );
    if let Some(gear) = profile
        .log
        .roles
        .get("gear_code")
        .and_then(|id| profile.signals.iter().find(|s| &s.id == id))
        && let Some((header, req)) = gear.req.as_ref().and_then(|q| q.request().ok())
    {
        body = body.child(
            card("Separate log").child(
                text(format!(
                    "Gear code   ·   {header:03X}   ·   {}",
                    req.to_wire().trim()
                ))
                .text_size(15.),
            ),
        );
    }
    body
}
fn grid(
    state: Signal<Screen>,
    p: &Profile,
    page: &car_core::profile::Page,
    active: Signal<usize>,
    index: usize,
) -> Div {
    let unit = 100. / f32::from(p.grid.columns);
    let rows = page.cells.iter().map(|c| c.y + c.h).max().unwrap_or(1);
    // Rows stretch so the page fills the screen down to the footer; the viewport matches car-core's layout report.
    let height = move || {
        let (_, window) = gui::environment::window_size().unwrap_or((390., 844.));
        let inset = gui::environment::safe_area().unwrap_or_default();
        layout::row_height(window - inset.top - bottom_clearance(inset.bottom), rows)
    };
    div()
        .position(Position::Relative)
        .height(move || height() * f32::from(rows))
        .flex_shrink(0.)
        .children(page.cells.iter().filter_map(|c| {
            let w = p.widgets.iter().find(|w| w.id == c.widget)?;
            let (cy, ch) = (c.y, c.h);
            Some(
                column()
                    .position(Position::Absolute)
                    .top(move || px(f32::from(cy) * height()))
                    .left(pct(f32::from(c.x) * unit))
                    .width(pct(f32::from(c.w) * unit))
                    .height(move || f32::from(ch) * height())
                    .padding(layout::GAP)
                    .child(if w.kind == "draw" {
                        crate::draw_tile::tile(state, w, c, p, active, index, height)
                    } else if w.kind == "canvas" {
                        crate::studio::tile(state, w, c, p, height)
                    } else {
                        tile(state, p, w, c.h, c.w == p.grid.columns)
                    }),
            )
        }))
}

fn tile(state: Signal<Screen>, p: &Profile, w: &Widget, h: u16, wide: bool) -> Div {
    let t = theme();
    let id = w.signal.clone();
    let source = p.signals.iter().find(|s| s.id == id).cloned();
    let unit = match source.as_ref().map(|s| s.unit.as_str()).unwrap_or_default() {
        "percent" => "%",
        "celsius" => "°C",
        "kilometers" => "km",
        "volts" => "V",
        "amperes" | "amps" => "A",
        "liters" => "L",
        "kilopascal" => "kPa",
        "scalar" => "",
        other => other,
    }
    .to_owned();
    let get = move || state.with(|s| s.model.values.get(&id).copied());
    let decimals = w
        .options
        .get("decimals")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(6) as usize;
    let read = get.clone();
    let value = move || {
        read()
            .map(|n| {
                source
                    .as_ref()
                    .and_then(|s| s.label(n))
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{n:.decimals$}"))
            })
            .unwrap_or_else(|| "–".into())
    };
    let low = w.options.get("min").and_then(|v| v.as_f64()).unwrap_or(0.);
    let high = w
        .options
        .get("max")
        .and_then(|v| v.as_f64())
        .unwrap_or(100.);
    let read = get.clone();
    let fraction =
        move || ((read().unwrap_or(low) - low) / (high - low).max(0.001)).clamp(0., 1.) as f32;
    let bands = w
        .options
        .get("bands")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let color = move || {
        let n = get().unwrap_or(f64::NEG_INFINITY);
        let band = bands.iter().rev().find(|b| {
            b.get("from")
                .and_then(|v| v.as_f64())
                .is_some_and(|f| n >= f)
        });
        Color::hex(match band.and_then(|b| b.get("color")?.as_str()) {
            Some("red") => RED,
            Some("amber") => AMBER,
            _ => GREEN,
        })
    };
    let tile = column()
        .size(pct(100.))
        .padding(layout::PADDING)
        .radius(12.)
        .background(Color::hex(
            w.options
                .get("background")
                .and_then(|v| v.as_str())
                .and_then(car_core::studio::rgb)
                .unwrap_or(0x171a1e),
        ))
        .overflow(Overflow::Hidden)
        .justify_content(Justify::Between)
        .child(
            text(w.title.clone())
                .text_size(16.)
                .font_weight(600)
                .text_color(t.muted_foreground),
        );
    let size = layout::value_font(&w.kind, h);
    let number = text_bound(value)
        .text_size(size)
        .font_weight(800)
        .text_color(color.clone());
    match w.kind.as_str() {
        "dial" | "donut" => {
            let donut = w.kind == "donut";
            let size = layout::dial_width(wide, h);
            let center = size / 2.;
            let lit = move || (fraction() * 36.).round() as usize;
            tile.child(
                row().justify_content(Justify::Center).child(
                    div()
                        .position(Position::Relative)
                        .size(size)
                        .child(dynamic_view(lit, move |&n| {
                            figures(if donut {
                                let mut circles = vec![
                                    Path::circle(center, center, center - 6.)
                                        .stroke(Color::hex(TRACK), 9.),
                                ];
                                if n > 0 {
                                    circles.push(
                                        arc(
                                            Path::builder().move_to(center, 6.),
                                            center,
                                            center - 6.,
                                            0.,
                                            std::f32::consts::TAU * n as f32 / 36.,
                                        )
                                        .stroke(color(), 9.),
                                    );
                                }
                                circles
                            } else {
                                (0..36)
                                    .map(|i| {
                                        arc_stroke(
                                            center,
                                            center - 5.,
                                            i as f32 / 36.,
                                            (i as f32 + 0.78) / 36.,
                                            if i < n { color() } else { Color::hex(TRACK) },
                                            7.,
                                        )
                                    })
                                    .collect()
                            })
                            .width(size)
                            .height(size)
                        }))
                        .child(
                            column()
                                .position(Position::Absolute)
                                .top(px(0.))
                                .left(px(0.))
                                .size(size)
                                .justify_content(Justify::Center)
                                .align_items(Align::Center)
                                .child(number.text_size(size * 0.23)),
                        ),
                ),
            )
            .child(text(unit).text_size(14.))
        }
        "bar" => tile
            .child(number)
            .child(bar(fraction, color, 9.))
            .child(text(unit).text_size(14.)),
        "segments" => tile
            .child(number)
            .child(row().gap(2.).children((0..14).map(|i| {
                let f = fraction.clone();
                let paint = color.clone();
                div()
                    .flex(Flex::grow(1.))
                    .height(16.)
                    .radius(2.)
                    .background(move || {
                        if f() * 14. > i as f32 {
                            paint()
                        } else {
                            Color::hex(TRACK)
                        }
                    })
            })))
            .child(text(unit).text_size(13.)),
        "bullet" => {
            let target = w
                .options
                .get("target")
                .and_then(|v| v.as_f64())
                .unwrap_or(high);
            let pos = ((target - low) / (high - low).max(0.001)).clamp(0., 1.) as f32;
            tile.child(number)
                .child(
                    div()
                        .position(Position::Relative)
                        .height(16.)
                        .padding_top(4.)
                        .child(bar(fraction, color, 8.))
                        .child(
                            div()
                                .position(Position::Absolute)
                                .top(px(0.))
                                .left(pct(pos * 99.))
                                .height(16.)
                                .width(2.)
                                .background(Color::hex(0xffffff)),
                        ),
                )
                .child(text(format!("Target {target} {unit}")).text_size(13.))
        }
        "thermometer" => {
            let height = if h > 1 { 140. } else { 57. };
            tile.child(
                row()
                    .gap(10.)
                    .child(
                        div()
                            .position(Position::Relative)
                            .width(14.)
                            .height(height)
                            .radius(7.)
                            .background(Color::hex(TRACK))
                            .child(
                                div()
                                    .position(Position::Absolute)
                                    .bottom(px(0.))
                                    .width(14.)
                                    .height(move || pct(fraction() * 100.))
                                    .radius(7.)
                                    .background(color),
                            ),
                    )
                    .child(number.text_size(32.)),
            )
            .child(text(unit).text_size(14.))
        }
        "comparison" => {
            let mut list = column().gap(10.);
            for (i, id) in std::iter::once(&w.signal).chain(&w.series).enumerate() {
                let key = id.clone();
                let key2 = key.clone();
                let name = p
                    .widgets
                    .iter()
                    .find(|q| q.signal == key && q.id != w.id)
                    .map(|q| q.title.clone())
                    .unwrap_or_else(|| key.clone());
                list = list.child(
                    column()
                        .gap(4.)
                        .child(
                            row()
                                .justify_content(Justify::Between)
                                .child(text(name).text_size(14.))
                                .child(
                                    text_bound(move || {
                                        state.with(|s| {
                                            s.model
                                                .values
                                                .get(&key)
                                                .map(|v| format!("{v:.1}"))
                                                .unwrap_or_else(|| "–".into())
                                        })
                                    })
                                    .text_size(15.)
                                    .text_color(charts::palette(i)),
                                ),
                        )
                        .child(bar(
                            move || {
                                state.with(|s| {
                                    s.model.values.get(&key2).map_or(0., |v| {
                                        ((v - low) / (high - low).max(0.001)).clamp(0., 1.) as f32
                                    })
                                })
                            },
                            move || charts::palette(i),
                            6.,
                        )),
                );
            }
            tile.child(list).child(text(unit).text_size(14.))
        }
        kind if layout::history(kind) => {
            let data = w.clone();
            let style = w.clone();
            let width = layout::chart_width(wide);
            let height = if h > 1 { 116. } else { 36. };
            let chart = dynamic_view(
                move || state.with(|s| charts::readings(s, &data)),
                move |series| {
                    figures(charts::plot(&style, series, width, height))
                        .width(width)
                        .height(height)
                },
            );
            let mut result = tile
                .child(row().gap(6.).child(number).child(text(unit).text_size(13.)))
                .child(chart);
            if h > 1 {
                let secs = w
                    .options
                    .get("window_s")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(120);
                let caption = match kind {
                    "scatter" => format!(
                        "X · {}   /   Y · {}",
                        w.options
                            .get("labels")
                            .and_then(|v| v.get(0)?.as_str())
                            .unwrap_or(&w.signal),
                        w.options
                            .get("labels")
                            .and_then(|v| v.get(1)?.as_str())
                            .or_else(|| w.series.first().map(String::as_str))
                            .unwrap_or("")
                    ),
                    "histogram" => format!("{low:.0} – {high:.0}   ·   12 bins   ·   {secs}s"),
                    _ => format!("Last {secs}s"),
                };
                result = result.child(text(caption).text_size(12.).text_color(t.muted_foreground));
            }
            if !w.series.is_empty() {
                result = result.child(
                    row().gap(9.).children(
                        std::iter::once(&w.signal)
                            .chain(&w.series)
                            .enumerate()
                            .map(|(i, k)| {
                                let key = k.clone();
                                let label = w
                                    .options
                                    .get("labels")
                                    .and_then(|v| v.get(i))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(k)
                                    .to_owned();
                                text_bound(move || {
                                    state.with(|s| {
                                        format!(
                                            "{label} {}",
                                            s.model
                                                .values
                                                .get(&key)
                                                .map_or_else(|| "–".into(), |v| format!("{v:.0}"))
                                        )
                                    })
                                })
                                .text_size(13.)
                                .text_color(charts::palette(i))
                            }),
                    ),
                );
            }
            result
        }
        "trip" => tile
            .child(
                text_bound(move || {
                    state.with(|s| {
                        s.model
                            .trip
                            .as_ref()
                            .and_then(|t| t.1)
                            .map(|km| format!("{km:.1} km"))
                            .unwrap_or_else(|| "– km".into())
                    })
                })
                .text_size(30.)
                .font_weight(700),
            )
            .child(text_bound(move || {
                state.with(|s| {
                    s.model
                        .trip
                        .as_ref()
                        .map_or_else(|| "Waiting".into(), |t| format!("{} samples", t.2))
                })
            })),
        "map" => {
            let points = move || {
                state.with(|s| {
                    s.model
                        .track
                        .iter()
                        .map(|(a, b)| ((b * 1e6) as i64, (a * 1e6) as i64))
                        .collect::<Vec<_>>()
                })
            };
            tile.child(
                text_bound(move || {
                    state.with(|s| {
                        s.model.track.back().map_or_else(
                            || "Waiting for GPS".to_owned(),
                            |(a, b)| format!("{a:.4}, {b:.4}"),
                        )
                    })
                })
                .text_size(15.),
            )
            .child(dynamic_view(points, move |points| {
                let mut shapes = vec![];
                let (mut minx, mut maxx, mut miny, mut maxy) = (
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                );
                for &(x, y) in points {
                    minx = minx.min(x as f32);
                    maxx = maxx.max(x as f32);
                    miny = miny.min(y as f32);
                    maxy = maxy.max(y as f32);
                }
                let height = if h > 1 { 130. } else { 38. };
                let width = layout::chart_width(wide);
                let mut path = Path::builder();
                for (i, &(x, y)) in points.iter().enumerate() {
                    let x = 2. + (x as f32 - minx) * (width - 4.) / (maxx - minx).max(1.);
                    let y = height - 2. - (y as f32 - miny) * (height - 4.) / (maxy - miny).max(1.);
                    path = if i == 0 {
                        path.move_to(x, y)
                    } else {
                        path.line_to(x, y)
                    };
                }
                if points.len() > 1 {
                    shapes.push(path.stroke(Color::hex(GREEN), 2.));
                }
                figures(shapes).width(width).height(height)
            }))
        }
        "tyres" => tile
            .child(
                row()
                    .gap(10.)
                    .child(div().width(14.).height(38.).radius(6.).background(color))
                    .child(number),
            )
            .child(text(unit).text_size(16.)),
        _ => tile
            .child(number)
            .child(text(unit).text_size(16.).text_color(t.muted_foreground)),
    }
}
fn bar(fill: impl Fn() -> f32 + 'static, color: impl Fn() -> Color + 'static, height: f32) -> Div {
    div()
        .position(Position::Relative)
        .height(height)
        .radius(height / 2.0)
        .background(Color::hex(TRACK))
        .overflow(Overflow::Hidden)
        .child(
            div()
                .position(Position::Absolute)
                .top(px(0.0))
                .left(px(0.0))
                .height(height)
                .radius(height / 2.0)
                .background(color)
                .width(move || pct(fill() * 100.0)),
        )
}
fn arc_stroke(c: f32, r: f32, from: f32, to: f32, color: Color, width: f32) -> Figure {
    let (a0, a1) = (SWEEP_FROM + from * SWEEP, SWEEP_FROM + to * SWEEP);
    arc(
        Path::builder().move_to(c + r * a0.sin(), c - r * a0.cos()),
        c,
        r,
        a0,
        a1,
    )
    .stroke(color, width)
}

/// Appends the circular arc about (`c`, `c`) from angle `from` to `to`, in cubic pieces of at most a quarter turn.
fn arc(mut shape: PathBuilder, c: f32, r: f32, from: f32, to: f32) -> PathBuilder {
    let point = |a: f32| (c + r * a.sin(), c - r * a.cos());
    let mut at = from;
    for _ in 0..8 {
        let step = (to - at).clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
        if step.abs() < 1e-4 {
            break;
        }
        let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
        let (p0, p1) = (point(at), point(at + step));
        shape = shape.cubic_to(
            p0.0 + k * at.cos(),
            p0.1 + k * at.sin(),
            p1.0 - k * (at + step).cos(),
            p1.1 - k * (at + step).sin(),
            p1.0,
            p1.1,
        );
        at += step;
    }
    shape
}
fn ago(d: Duration) -> String {
    match d.as_secs() {
        s @ 0..60 => format!("{s}s"),
        s @ 60..3600 => format!("{}m {}s", s / 60, s % 60),
        s => format!("{}h {}m", s / 3600, s % 3600 / 60),
    }
}
