//! CarInsight: connects to the car's OBD adapter by itself, logs trips, shows them, and sends them to the server.
#![deny(unsafe_code)]

mod awake;
mod ble;
mod charts;
mod dash;
mod location;
mod logger;
mod model;
mod profiles;
mod studio;
mod draw_tile;
mod upload;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gui::Signal;
use shadcn::theme::BaseColor;
use shadcn::{Scheme, Theme, VEGA};

use logger::{Link, Model};

#[derive(Debug, Clone, Default, PartialEq)]
struct Screen {
    model: Model,
    queued: usize,
    last_ok: Option<Instant>,
    upload_error: Option<String>,
}

fn data_dir() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "ios") {
        home.join("Documents")
    } else {
        home.join("Library/Application Support/CarInsight")
    }
}

fn main() -> std::process::ExitCode {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    // CoreLocation wants the main thread's run loop; the UI below runs on its own thread.
    let (gps_tx, gps_rx) = std::sync::mpsc::channel();
    location::start(gps_tx);
    // Made here, not in the UI, so `main` can tell the logger the app is closing.
    let (ble_tx, ble_rx) = std::sync::mpsc::channel();
    let shutdown = ble_tx.clone();
    let result = gui::app::run_until_closed(
        "CarInsight",
        move || {
            // The builder may run again; the adapter and threads start on its first run only.
            let once = std::rc::Rc::new(std::cell::Cell::new(Some((dir, gps_rx, ble_tx, ble_rx))));
            move || screen(once.take())
        },
        gui::app::RunOptions::default(),
    );
    // Window closed: the logger resets the adapter (ATD, ATZ) before the process ends.
    let (ack_tx, ack_rx) = std::sync::mpsc::channel();
    if shutdown.send(ble::BleEvent::Shutdown(ack_tx)).is_ok() {
        let _ = ack_rx.recv_timeout(std::time::Duration::from_secs(5));
    }
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

type Start = (
    PathBuf,
    std::sync::mpsc::Receiver<location::Fix>,
    std::sync::mpsc::Sender<ble::BleEvent>,
    std::sync::mpsc::Receiver<ble::BleEvent>,
);

fn screen(start: Option<Start>) -> gui::Element {
    shadcn::install(Theme::new(BaseColor::Zinc).scheme(Scheme::Dark), VEGA);
    let state = Signal::new(Screen::default());
    // Ticks once a second so "… s ago" keeps counting between events.
    let now = Signal::new(Instant::now());
    let model_in = gui::mailbox(move |m: Model| {
        state.update(|s| {
            let connected = |m: &Model| matches!(m.link, Link::Connected);
            if connected(&m) != connected(&s.model) {
                awake::keep_screen_on(connected(&m));
            }
            s.model = m;
        });
    });
    let status_in = gui::mailbox(
        move |(queued, last_ok, error): (usize, Option<Instant>, Option<String>)| {
            state.update(|s| {
                s.queued = queued;
                s.last_ok = last_ok;
                s.upload_error = error;
            });
        },
    );
    let tick_in = gui::mailbox(move |at: Instant| now.set(at));
    // The page on screen tells the logger which values beyond the logged ones to read.
    let (need_tx, need_rx) = std::sync::mpsc::channel();
    if let Some((dir, gps_rx, ble_tx, rx)) = start {
        let ble = ble::start(ble_tx, dir.clone());
        let (up_tx, up_rx) = std::sync::mpsc::channel();
        let up_dir = dir.clone();
        std::thread::spawn(move || {
            upload::run(up_rx, &up_dir, move |s| {
                let _ = status_in.send((s.queued, s.last_ok, s.error));
            });
        });
        let logger = logger::Logger::new(
            rx,
            ble,
            Box::new(move |m| {
                let _ = model_in.send(m);
            }),
            up_tx,
            gps_rx,
            need_rx,
            &dir,
        );
        std::thread::spawn(move || logger.run());
        std::thread::spawn(move || {
            while tick_in.send(Instant::now()).is_ok() {
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }

    dash::view(state, now, need_tx)
}
