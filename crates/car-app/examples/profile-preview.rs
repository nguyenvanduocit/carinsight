//! Render a profile with illustrative readings, without BLE, GPS, credentials or an upload thread.
#![allow(dead_code)]
#[path = "../src/charts.rs"]
mod charts;
#[path = "../src/dash.rs"]
mod dash;
#[path = "../src/draw_tile.rs"]
mod draw_tile;
#[path = "../src/studio.rs"]
mod studio;
use gui::Signal;
use std::time::Instant;
#[path = "../src/model.rs"]
mod model;
use model as logger;
#[derive(Debug, Clone, Default, PartialEq)]
struct Screen {
    model: logger::Model,
    queued: usize,
    last_ok: Option<Instant>,
    upload_error: Option<String>,
}
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let file = args.next().ok_or("profile-preview INPUT OUTPUT_DIR")?;
    let dir = std::path::PathBuf::from(args.next().ok_or("missing output directory")?);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let width = args
        .next()
        .unwrap_or_else(|| "390".into())
        .parse()
        .map_err(|_| "invalid width")?;
    let height = args
        .next()
        .unwrap_or_else(|| "844".into())
        .parse()
        .map_err(|_| "invalid height")?;
    let scale: f32 = args
        .next()
        .unwrap_or_else(|| "1".into())
        .parse()
        .map_err(|_| "invalid scale")?;
    if !(200..=2048).contains(&width)
        || !(200..=2048).contains(&height)
        || !(0.5..=4.).contains(&scale)
    {
        return Err("preview dimensions out of range".into());
    }
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let json = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let report = car_core::layout::report(&json, width, height, f64::from(scale));
    std::fs::write(dir.join("layout.json"), report.to_string()).map_err(|e| e.to_string())?;
    let p = car_core::profile::Profile::parse(&bytes)?;
    let mut model = logger::Model {
        link: if std::env::var_os("PREVIEW_SEARCHING").is_some() {
            logger::Link::Searching
        } else {
            logger::Link::Connected
        },
        status: "Sample readings".into(),
        voltage: Some("13.7 V".into()),
        trip: Some(("sample".into(), Some(12.3), 64)),
        ..Default::default()
    };
    let base = Instant::now();
    for s in &p.signals {
        let v = match s.id.as_str() {
            "target_boost" => 57.,
            "boost" => 48.,
            "rpm" => 2100.,
            "gear" => 6.,
            "speed" => 78.,
            "pedal" => 28.,
            "load" => 64.,
            "coolant" => 86.,
            "RANGER_TOT" => 71.,
            "RANGER_12V_V" => 13.7,
            "lat" => 10.77,
            "RANGER_FLI" => 67.,
            "RANGER_DTE_DISP" => 482.,
            "RANGER_12V_SOC" => 82.,
            "RANGER_EXT_TEMP" => 31.,
            "RANGER_TYRE_T" => 38.,
            "RANGER_VEH_BAT_CURRENT" => -4.2,
            "RANGER_PCM_ENG_OIL_LIFE_REM" => 74.,
            "RANGER_DIST_SINCE_OIL" => 3420.,
            "RANGER_PCM_A_C_REFRIG_P" => 1124.,
            "RANGER_DEF_LEVEL" => 11.2,
            "oil" => 97.,
            "intake" => 42.,
            "egt2" => 386.,
            "baro" => 101.,
            "map" => 149.,
            "maf" => 42.,
            "torque_nm" => 264.,
            "power" => 79.,
            "accel" => 0.75,
            "fuel_rate" => 3.7,
            "odometer" => 41982.,
            _ => 34.5,
        };
        model.values.insert(s.id.clone(), v);
        model.history.insert(
            s.id.clone(),
            (0..30)
                .map(|i| {
                    (
                        base - std::time::Duration::from_secs(30 - i),
                        (match s.id.as_str() {
                            "pedal" => ((i as f64 - 29.) * 0.43).sin(),
                            "load" => ((i as f64 - 29.) * 0.27).sin(),
                            _ => (i as f64 * 0.35 + v).sin(),
                        }) * match s.id.as_str() {
                            "pedal" => 18.,
                            "load" => 24.,
                            "speed" => 42.,
                            "rpm" => 880.,
                            "target_boost" | "boost" => 15.,
                            _ => 3.,
                        } + v,
                    )
                })
                .collect(),
        );
    }
    model
        .track
        .extend([(10.76, 106.78), (10.77, 106.79), (10.765, 106.80)]);
    model.profile_check = Some((base, "Downloaded".into()));
    model.adapter.requests = 326;
    model.adapter.latency_ms = 85;
    model.adapter.last_reply = Some(base);
    let count = p.grid.pages.len();
    model.profile = Some(std::sync::Arc::new(p));
    let frames = dir.join("frames");
    let mut ui = gui::app::Scenario::new(
        move || {
            shadcn::install(
                shadcn::Theme::new(shadcn::theme::BaseColor::Zinc).scheme(shadcn::Scheme::Dark),
                shadcn::VEGA,
            );
            let state = Signal::new(Screen {
                model,
                ..Default::default()
            });
            dash::view(
                state,
                Signal::new(Instant::now()),
                std::sync::mpsc::channel().0,
            )
        },
        &frames,
        width,
        height,
        scale,
    )
    .map_err(|e| format!("{e:?}"))?;
    // Scenario starts without logical window metrics until its first resize.
    ui.resize(width, height).map_err(|e| format!("{e:?}"))?;
    let capture = |ui: &mut gui::app::Scenario, step: usize, index: usize| -> Result<(), String> {
        ui.wait(std::time::Duration::from_millis(400));
        ui.frame("dashboard").map_err(|e| format!("{e:?}"))?;
        std::fs::copy(
            frames.join(format!("{step:02}-dashboard.png")),
            dir.join(format!("page-{index}.png")),
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    };
    capture(&mut ui, 1, 1)?;
    ui.click_text("Health").map_err(|e| format!("{e:?}"))?;
    capture(&mut ui, 2, count + 1)?;
    ui.click_text("Home").map_err(|e| format!("{e:?}"))?;
    capture(&mut ui, 3, 1)?;
    for index in 2..=count {
        ui.click(width as f32 / 2. + 52., height as f32 - 23.);
        capture(&mut ui, index + 2, index)?;
    }
    Ok(())
}
