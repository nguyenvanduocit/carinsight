use crate::Screen;
use car_core::draw::{self, Op};
use car_core::{
    layout,
    profile::{Cell, Profile, Widget},
};
use gui::{
    Bounds, Color, Div, Path, Signal, component::dynamic_view, div, figures, prelude::*, text,
};
use serde_json::{Value, json};
fn color(c: &str) -> Color {
    let (rgb, a) = draw::rgba(c).unwrap_or((0xffffff, 1.));
    Color::hex(rgb).opacity(a)
}

fn paint(ops: &[Op], width: f32, height: f32) -> Div {
    let mut root = div().position(Position::Relative).size(pct(100.));
    let mut paths = vec![];
    let flush = |root: Div, paths: &mut Vec<gui::Figure>| {
        if paths.is_empty() {
            return root;
        }
        root.child(
            div()
                .position(Position::Absolute)
                .top(px(0.))
                .left(px(0.))
                .child(figures(std::mem::take(paths)).width(width).height(height)),
        )
    };
    for op in ops {
        match op {
            Op::Path {
                points,
                color: c,
                stroke,
                fill,
            } => {
                let mut p = Path::builder();
                for (i, &[x, y]) in points.iter().enumerate() {
                    p = if i == 0 {
                        p.move_to(x, y)
                    } else {
                        p.line_to(x, y)
                    };
                }
                paths.push(if *fill {
                    p.close().fill(color(c))
                } else {
                    p.stroke(color(c), *stroke)
                });
            }
            &Op::Rect {
                x,
                y,
                w,
                h,
                radius,
                color: ref c,
            } if w > 0. && h > 0. => paths.push(
                Path::rounded_rect(
                    Bounds {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    Corners::all(radius),
                )
                .fill(color(c)),
            ),
            &Op::Circle {
                x,
                y,
                r,
                color: ref c,
                stroke,
            } if r > 0. => {
                let p = Path::circle(x, y, r);
                paths.push(if stroke > 0. {
                    p.stroke(color(c), stroke)
                } else {
                    p.fill(color(c))
                });
            }
            &Op::Text {
                x,
                y,
                size,
                text: ref label,
                color: ref c,
                align: ref a,
                weight,
            } => {
                root = flush(root, &mut paths);
                let (left, justify) = match a.as_str() {
                    "left" => (x, Justify::Start),
                    "right" => (x - width, Justify::End),
                    _ => (x - width / 2., Justify::Center),
                };
                root = root.child(
                    div()
                        .position(Position::Absolute)
                        .left(px(left))
                        .top(px(y - size))
                        .width(width)
                        .height(size * 2.)
                        .display(Display::Flex)
                        .align_items(Align::Center)
                        .justify_content(justify)
                        .child(
                            text(label.clone())
                                .text_size(size)
                                .font_weight(weight)
                                .text_color(color(c))
                                .flex_shrink(0.)
                                .truncate(true),
                        ),
                );
            }
            _ => {}
        }
    }
    flush(root, &mut paths)
}

pub fn tile(
    state: Signal<Screen>,
    w: &Widget,
    c: &Cell,
    p: &Profile,
    page: Signal<usize>,
    index: usize,
    row: impl Fn() -> f32 + Copy + 'static,
) -> Div {
    let ratio = f32::from(c.w) / f32::from(p.grid.columns);
    let rows = f32::from(c.h);
    let bg = w
        .options
        .get("background")
        .and_then(Value::as_str)
        .unwrap_or("#101827");
    let seconds = w
        .options
        .get("window_s")
        .and_then(Value::as_u64)
        .unwrap_or(120);
    let ids: Vec<_> = std::iter::once(&w.signal)
        .chain(&w.series)
        .cloned()
        .collect();
    let Ok(program) = draw::Program::compile(w) else {
        return div().child(text("Invalid draw calls"));
    };
    let traced = program.traces();
    let program = std::rc::Rc::new(program);
    div()
        .size(pct(100.))
        .radius(12.)
        .background(color(bg))
        .overflow(Overflow::Hidden)
        .child(dynamic_view(
            move || page.get() == index,
            move |active| {
                if !active {
                    return div();
                }
                let ids = ids.clone();
                let program = program.clone();
                let program_history = traced.clone();
                div().size(pct(100.)).child(dynamic_view(
                    move || {
                        let screen = gui::environment::window_size()
                            .unwrap_or((390., 844.))
                            .0
                            .min(layout::MAX_WIDTH);
                        let width =
                            ((screen - 2. * layout::SIDE) * ratio - 2. * layout::GAP).max(1.);
                        state.with(|s| {
                            let mut data = json!({});
                            let mut history = json!({});
                            for id in &ids {
                                data[id] = json!(s.model.values.get(id));
                                if !program_history.iter().any(|s| s == id) {
                                    continue;
                                }
                                history[id] = Value::Array(
                                    s.model
                                        .history
                                        .get(id)
                                        .into_iter()
                                        .flatten()
                                        .filter(|(t, _)| t.elapsed().as_secs() <= seconds)
                                        .map(|(_, v)| json!(v))
                                        .collect(),
                                );
                            }
                            (
                                width.to_bits(),
                                (row() * rows - 2. * layout::GAP).to_bits(),
                                data,
                                history,
                            )
                        })
                    },
                    move |(width, h, data, history)| {
                        let height = f32::from_bits(*h);
                        let width = f32::from_bits(*width);
                        paint(&program.render(data, history, width, height), width, height)
                    },
                ))
            },
        ))
}
