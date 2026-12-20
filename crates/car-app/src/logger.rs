//! The polling thread: waits for the adapter, initialises it, checks the VIN, then idles or logs trips.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::profiles::{self, Cache};
use car_core::adapter::{Adapter, Event, Port, PortClosed};
use car_core::catalog::{PCM, SLOW_EVERY};
use car_core::elm::{
    AtCommand, EcuMessage, Header, ReplyAssembler, Request, parse_reply, vin, volts,
};
use car_core::idle::{Idle, ask_car};
use car_core::profile::{LEGACY_VIN, Profile, Runtime, valid_vin};
use car_core::row::{Row, file_name};
use car_core::trip::{TripEvent, TripState, step_with_timeout};
use car_core::wire::WireRow;
use std::sync::Arc;

use crate::ble::{BleEvent, BleHandle};
use crate::location::Fix;
use crate::upload::{Pin, UploadMsg};
/// The adapter ends a reply with `>` within a few hundred ms (the protocol is fixed, so there is no search). The wait
/// only runs out when a BLE notification is lost, and then it is the whole stall.
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// `ATZ` restarts the adapter.
const RESET_TIMEOUT: Duration = Duration::from_secs(5);
const IDLE_EVERY: Duration = Duration::from_secs(10);

pub use crate::model::{Link, Model, Need};

struct Disconnected;

impl From<PortClosed> for Disconnected {
    fn from(_: PortClosed) -> Disconnected {
        Disconnected
    }
}

/// The Bluetooth side of the adapter: writes requests, collects notifications into replies.
struct BlePort {
    rx: Receiver<BleEvent>,
    ble: BleHandle,
    asm: ReplyAssembler,
    /// Set when `main` asked to close; answered once the adapter is reset.
    closing: Option<Sender<()>>,
    stats: crate::model::AdapterStats,
}

impl Port for BlePort {
    /// Sends one request and waits for its reply; `None` after the timeout, even while bytes keep arriving without
    /// the `>` prompt.
    fn exchange(&mut self, req: Request) -> Result<Option<String>, PortClosed> {
        // A reply that arrived after an earlier timeout must not be read as this request's answer.
        while let Ok(event) = self.rx.try_recv() {
            match event {
                BleEvent::Disconnected => return Err(PortClosed),
                BleEvent::Shutdown(ack) => {
                    self.closing = Some(ack);
                    return Err(PortClosed);
                }
                BleEvent::Data(_) | BleEvent::Connected | BleEvent::Status(_) => {}
            }
        }
        self.asm = ReplyAssembler::default();
        let started = Instant::now();
        self.stats.requests += 1;
        self.ble.write(req.to_wire().into_bytes());
        let wait = if req == Request::At(AtCommand::Reset) {
            RESET_TIMEOUT
        } else {
            REPLY_TIMEOUT
        };
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.stats.timeouts += 1;
                return Ok(None);
            }
            match self.rx.recv_timeout(left) {
                Ok(BleEvent::Data(bytes)) => {
                    if let Some(reply) = self.asm.push(&bytes) {
                        self.stats.last_reply = Some(Instant::now());
                        self.stats.latency_ms = started.elapsed().as_millis();
                        return Ok(Some(reply));
                    }
                }
                Ok(BleEvent::Disconnected) => return Err(PortClosed),
                Ok(BleEvent::Shutdown(ack)) => {
                    self.closing = Some(ack);
                    return Err(PortClosed);
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {
                    self.stats.timeouts += 1;
                    return Ok(None);
                }
                Err(RecvTimeoutError::Disconnected) => return Err(PortClosed),
            }
        }
    }
}

impl BlePort {
    /// Sleeps, but notices a disconnect.
    fn wait(&mut self, d: Duration) -> Result<(), PortClosed> {
        match self.rx.recv_timeout(d) {
            Ok(BleEvent::Disconnected) | Err(RecvTimeoutError::Disconnected) => Err(PortClosed),
            Ok(BleEvent::Shutdown(ack)) => {
                self.closing = Some(ack);
                Err(PortClosed)
            }
            _ => Ok(()),
        }
    }
}

pub struct Logger {
    port: BlePort,
    /// The current connection's adapter state: header in force, batch health, restores.
    adapter: Adapter,
    ui: Box<dyn Fn(Model) + Send>,
    upload: Sender<UploadMsg>,
    csv_dir: PathBuf,
    model: Model,
    gps: Receiver<Fix>,
    fix: Option<(Fix, Instant)>,
    root: PathBuf,
    need_rx: Receiver<Need>,
}

/// How often fuel, tyres, battery, oil, DPF and AdBlue are read while shown; the gear is read with every row.
const VEHICLE_EVERY: Duration = Duration::from_secs(30);

/// A GPS fix older than this is left out of the row rather than repeated.
const FIX_FRESH: Duration = Duration::from_secs(10);

impl Logger {
    pub fn new(
        rx: Receiver<BleEvent>,
        ble: BleHandle,
        ui: Box<dyn Fn(Model) + Send>,
        upload: Sender<UploadMsg>,
        gps: Receiver<Fix>,
        need_rx: Receiver<Need>,
        data_dir: &Path,
    ) -> Logger {
        let port = BlePort {
            rx,
            ble,
            asm: ReplyAssembler::default(),
            closing: None,
            stats: Default::default(),
        };
        Logger {
            port,
            adapter: Adapter::default(),
            ui,
            upload,
            csv_dir: data_dir.join("CsvLogs"),
            root: data_dir.into(),
            model: Model::default(),
            gps,
            fix: None,
            need_rx,
        }
    }

    pub fn run(mut self) {
        self.recover();
        let starter = profiles::starter().ok();
        let preview = std::fs::read_to_string(self.root.join("last-vin"))
            .ok()
            .filter(|s| valid_vin(s))
            .or_else(|| valid_vin(LEGACY_VIN).then(|| LEGACY_VIN.to_owned()))
            .or_else(|| starter.as_ref()?.matching.vins.first().cloned())
            .unwrap_or_default();
        let cache = Cache::new(&self.root, &preview);
        let current = cache.activate().or_else(|| cache.current("active"));
        let mut startup = profiles::fetch(preview.clone(), current.as_ref().map(Profile::key));
        self.display(current.or(starter).map(Arc::new), None);
        loop {
            if let Some(result) = startup.as_ref().and_then(|rx| rx.try_recv().ok()) {
                startup = None;
                self.note_fetch(&result);
                if let Ok(Some(p)) = result
                    && cache.stage(&p).is_ok()
                {
                    self.display(cache.activate().map(Arc::new), None);
                }
            }
            self.show(|m| m.logging = false);
            match self.port.rx.recv_timeout(Duration::from_secs(1)) {
                Ok(BleEvent::Connected) => {
                    startup = None;
                    self.show(|m| {
                        m.link = Link::Connecting;
                        m.vin = None;
                        m.values.clear();
                        m.history.clear();
                        m.track.clear();
                    });
                    if self.session().is_err() {
                        self.show(|m| {
                            m.link = Link::Lost(Instant::now());
                            m.status = "adapter disconnected".into();
                        });
                    }
                    // A trip the session left open (the adapter dropped mid-drive) is closed and queued now.
                    crate::location::set_active(false);
                    self.recover();
                    if let Some(ack) = self.port.closing.take() {
                        self.reset_adapter();
                        let _ = ack.send(());
                        return;
                    }
                }
                Ok(BleEvent::Status(s)) => self.show(|m| m.status = s),
                Ok(BleEvent::Shutdown(ack)) => {
                    let _ = ack.send(());
                    return;
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn show(&mut self, f: impl FnOnce(&mut Model)) {
        self.model.adapter = self.port.stats.clone();
        f(&mut self.model);
        (self.ui)(self.model.clone());
    }

    fn display(&mut self, profile: Option<Arc<Profile>>, vin: Option<String>) {
        self.show(|m| {
            m.profile = profile;
            m.vin = vin;
            m.values.clear();
            m.history.clear();
            m.track.clear();
            m.trip = None;
        });
    }

    fn note_fetch(&mut self, result: &Result<Option<Profile>, String>) {
        let detail = match result {
            Ok(Some(_)) => "Downloaded".to_owned(),
            Ok(None) => "Checked".to_owned(),
            Err(e) => e.clone(),
        };
        self.show(|m| m.profile_check = Some((Instant::now(), detail)));
    }

    fn voltage(&mut self) -> Result<Option<f64>, Disconnected> {
        let v = self
            .ask(Request::At(AtCommand::ReadVoltage))?
            .as_deref()
            .and_then(volts);
        self.show(|m| m.voltage = v.map(|n| format!("{n:.1} V")));
        Ok(v)
    }

    fn supported(&mut self) -> Result<Vec<u8>, Disconnected> {
        let msgs = self.ask_module(PCM, Request::Mode01 { pid: 0 })?;
        let mut supported = vec![];
        for msg in msgs {
            if let [0x41, 0, a, b, c, d, ..] = msg.payload.as_slice() {
                let mask = u32::from_be_bytes([*a, *b, *c, *d]);
                supported.extend((1..=32u8).filter(|i| mask & (1u32 << (32 - i)) != 0));
            }
        }
        Ok(supported)
    }

    fn observe(
        &mut self,
        p: &Profile,
        runtime: &mut Runtime,
        page: usize,
        slow: bool,
        rare: bool,
        voltage: Option<f64>,
    ) -> Result<f64, Disconnected> {
        let mut msgs = Vec::new();
        let plan = p.plan(page, slow, rare);
        if plan.is_empty() {
            self.port.wait(Duration::from_millis(200))?;
        }
        for (header, req) in plan {
            msgs.extend(self.ask_row_request(header, req)?);
        }
        while let Ok(f) = self.gps.try_recv() {
            self.fix = Some((f, Instant::now()));
        }
        let gps = self
            .fix
            .filter(|(_, at)| at.elapsed() < FIX_FRESH)
            .map(|(g, _)| g);
        let time = chrono::Local::now().naive_local();
        runtime.sample(
            p,
            car_core::profile::Sample {
                page,
                messages: &msgs,
                now: time,
                gps,
                slow,
                rare,
                voltage,
            },
        );

        let running = &p.trip.running;
        let mut reading = runtime
            .values
            .get(&running.signal)
            .copied()
            .unwrap_or_default()
            - running.above;
        if p.id.starts_with("generic-")
            && running.signal == "speed"
            && !voltage.is_some_and(|v| v >= 13.)
        {
            reading = 0.;
        }
        self.show(|m| {
            m.values = runtime.values.clone();
            if let Some(pt) = gps
                && m.track.back() != Some(&pt)
            {
                m.track.push_back(pt);
                if m.track.len() > 500 {
                    m.track.pop_front();
                }
            }
            let now = Instant::now();
            for signal in p
                .widgets
                .iter()
                .filter(|w| car_core::layout::history(&w.kind))
                .flat_map(|w| std::iter::once(&w.signal).chain(&w.series))
            {
                if let Some(value) = m.values.get(signal) {
                    let history = m.history.entry(signal.clone()).or_default();
                    if history
                        .back()
                        .is_none_or(|(at, _)| at.elapsed() >= Duration::from_millis(500))
                    {
                        history.push_back((now, *value));
                        if history.len() > 240 {
                            history.pop_front();
                        }
                    }
                }
            }
        });
        Ok(reading)
    }

    fn session(&mut self) -> Result<(), Disconnected> {
        self.port.stats = Default::default();
        self.adapter.start(&mut self.port)?;
        self.fix = None;
        let mut idle = Idle {
            volts: None,
            prev_volts: None,
            answered: false,
            since_ask: None,
        };
        let mut last_ask: Option<Instant> = None;
        // A remembered VIN is only a preview. Never issue a manufacturer request until this connection identifies itself.
        let vin = loop {
            idle.prev_volts = idle.volts;
            idle.volts = self.voltage()?;
            idle.since_ask = last_ask.map(|t| t.elapsed());
            if ask_car(idle) {
                last_ask = Some(Instant::now());
                if let Some(v) = self
                    .ask(Request::Mode09 { pid: 2 })?
                    .and_then(|r| parse_reply(&r).ok())
                    .and_then(|m| vin(&m))
                    .filter(|s| valid_vin(s))
                {
                    break v;
                }
                let supported = self.supported()?;
                idle.answered = !supported.is_empty();
                if let Ok(p) = profiles::generic("DEM00000000000000", &supported) {
                    let p = Arc::new(p);
                    self.display(Some(p.clone()), None);
                    self.observe(&p, &mut Runtime::default(), 0, true, true, idle.volts)?;
                }
            }
            self.show(|m| {
                m.link = Link::CarOff;
                m.status = "Waiting for VIN · preview only".into()
            });
            self.port.wait(IDLE_EVERY)?;
        };
        self.csv_dir = self.root.join("CsvLogs").join(&vin);
        let _ = std::fs::create_dir_all(&self.csv_dir);
        let _ = profiles::atomic(&self.root.join("last-vin"), vin.as_bytes());
        let cache = Cache::new(&self.root, &vin);
        let mut active = cache.activate().or_else(|| cache.current("active"));
        let mut fetch = profiles::fetch(vin.clone(), active.as_ref().map(Profile::key));
        if active.is_none() {
            active = profiles::starter().ok().filter(|p| p.matches(&vin));
        }
        let mut profile = active.map(Arc::new);
        self.display(profile.clone(), Some(vin.clone()));
        self.show(|m| {
            m.status = "Connected".into();
            m.link = Link::Connected;
        });
        let mut trip: Option<Trip> = None;
        let mut state = TripState::Idle;
        let started = Instant::now();
        let mut next_fetch = started + Duration::from_secs(300);
        let mut runtime = Runtime::default();
        let mut page = 0;
        let mut slow_at = None::<Instant>;
        let mut rare_at = None::<Instant>;
        idle.answered = true;
        loop {
            if let Some(delay) = self.adapter.retry_after(Instant::now()) {
                self.port.wait(delay)?;
                continue;
            }
            if let Some(result) = fetch.as_ref().and_then(|rx| rx.try_recv().ok()) {
                fetch = None;
                self.note_fetch(&result);
                match result.and_then(|p| p.map_or(Ok(()), |p| cache.stage(&p))) {
                    Err(e) => self.show(|m| m.status = e),
                    Ok(()) => {
                        if trip.is_some() && cache.current("pending").is_some() {
                            self.show(|m| m.status = "Profile ready for next trip".into());
                        }
                    }
                }
            }
            if trip.is_none()
                && let Some(p) = cache.activate()
            {
                profile = Some(Arc::new(p));
                self.display(profile.clone(), Some(vin.clone()));
                self.show(|m| m.status = "Updated profile".into());
                runtime = Runtime::default();
                slow_at = None;
                rare_at = None;
                page = 0;
            }
            if Instant::now() >= next_fetch {
                fetch = profiles::fetch(vin.clone(), cache.current("active").map(|p| p.key()));
                next_fetch = Instant::now() + Duration::from_secs(300);
            }
            if trip.is_none() {
                idle.prev_volts = idle.volts;
                idle.volts = self.voltage()?;
                idle.since_ask = last_ask.map(|t| t.elapsed());
                if !ask_car(idle) {
                    self.port.wait(IDLE_EVERY)?;
                    continue;
                }
                last_ask = Some(Instant::now());
                // A sleeping PCM must not cause a full page of requests to other modules.
                if let Some(p) = &profile
                    && let Some(s) = p.signals.iter().find(|s| s.id == p.trip.running.signal)
                    && let Some((header, request)) = s.req.as_ref().and_then(|q| q.request().ok())
                {
                    let answers = self.ask_module(header, request)?;
                    idle.answered = answers.iter().any(|m| s.decode(m).is_some());
                    if !idle.answered {
                        self.port.wait(IDLE_EVERY)?;
                        continue;
                    }
                }
            }
            if profile.is_none() {
                match profiles::generic(&vin, &self.supported()?) {
                    Ok(p) => {
                        profile = Some(Arc::new(p));
                        self.display(profile.clone(), Some(vin.clone()));
                    }
                    Err(e) => {
                        idle.answered = false;
                        self.show(|m| m.status = e);
                        self.port.wait(IDLE_EVERY)?;
                        continue;
                    }
                }
            }
            let Some(p) = profile.as_ref() else { continue };
            while let Ok(need) = self.need_rx.try_recv() {
                if need.page != page && need.page <= p.grid.pages.len() {
                    page = need.page;
                    slow_at = None;
                    rare_at = None;
                }
            }
            let slow = slow_at.is_none_or(|t| t.elapsed() >= SLOW_EVERY);
            let rare = rare_at.is_none_or(|t| t.elapsed() >= VEHICLE_EVERY);
            if slow {
                slow_at = Some(Instant::now())
            }
            if rare {
                rare_at = Some(Instant::now())
            }
            let voltage = if trip.is_some()
                && (p.id.starts_with("generic-") && p.trip.running.signal != "rpm"
                    || p.signals.iter().any(|s| s.options.contains_key("adapter")))
            {
                self.voltage()?
            } else {
                idle.volts
            };
            let reading = self.observe(p, &mut runtime, page, slow, rare, voltage)?;
            idle.answered = runtime.values.contains_key(&p.trip.running.signal);
            if let Some(t) = trip.as_mut() {
                let row = p.row(chrono::Local::now().naive_local(), &runtime.values);
                if let Some(key) = p.log.roles.get("gear_code")
                    && let Some(code) = runtime.values.get(key)
                {
                    use std::io::Write;
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(self.csv_dir.join(format!("gear-{}.txt", t.pin.trip_id)))
                    {
                        let _ = writeln!(f, "{} {code}", row.time.format("%H:%M:%S%.3f"));
                    }
                }
                if let Err(e) = t.append(row, &self.upload) {
                    self.show(|m| m.status = format!("CSV: {e}"));
                }
                let info = (t.pin.trip_id.clone(), t.km(), t.rows.len());
                self.show(|m| m.trip = Some(info));
            }
            self.report_adapter(trip.as_ref().map(|t| t.pin.trip_id.as_str()));
            let (next, event) = step_with_timeout(
                state,
                Some(reading),
                started.elapsed(),
                chrono::Local::now().naive_local(),
                Duration::from_secs(p.trip.end_after_s),
            );
            state = next;
            match event {
                Some(TripEvent::Started { trip_id }) => {
                    match Trip::open(
                        &self.csv_dir,
                        Pin {
                            vin: vin.clone(),
                            trip_id,
                            profile: p.key(),
                        },
                        p.clone(),
                    ) {
                        Ok(t) => {
                            trip = Some(t);
                            runtime = Runtime::default();
                            slow_at = None;
                            rare_at = None;
                            crate::location::set_active(true);
                            self.show(|m| m.logging = true);
                        }
                        Err(e) => {
                            state = TripState::Idle;
                            self.show(|m| m.status = format!("Trip open: {e}"));
                        }
                    }
                }
                Some(TripEvent::Ended { .. }) => {
                    if let Some(t) = trip.take() {
                        t.close(&self.upload);
                    }
                    crate::location::set_active(false);
                    self.show(|m| m.logging = false);
                }
                None => {}
            }
            if trip.is_none() {
                self.port.wait(IDLE_EVERY)?;
            }
        }
    }
    /// Puts the adapter back as found for other apps: defaults (`ATD`), then reset (`ATZ`).
    fn reset_adapter(&mut self) {
        for at in [AtCommand::Defaults, AtCommand::Reset] {
            if self.ask(Request::At(at)).is_err() {
                return;
            }
        }
    }

    /// The answers to one poll-plan request; a Mode 01 batch comes back as one message per PID (see
    /// [`Adapter::ask_mode01`] for how a batch that fails is handled).
    fn ask_row_request(
        &mut self,
        header: Header,
        req: Request,
    ) -> Result<Vec<EcuMessage>, Disconnected> {
        match req {
            Request::Mode01Many(pids) => {
                Ok(self
                    .adapter
                    .ask_mode01(&mut self.port, header.raw(), pids, Instant::now())?)
            }
            _ => self.ask_module(header.raw(), req),
        }
    }

    fn ask_module(&mut self, header: u16, req: Request) -> Result<Vec<EcuMessage>, Disconnected> {
        Ok(self
            .adapter
            .ask_module(&mut self.port, header, req, Instant::now())?)
    }

    /// Sends one request and waits for its reply; `None` after a timeout. A reply showing the adapter restarted
    /// itself is handled by [`Adapter::ask`].
    fn ask(&mut self, req: Request) -> Result<Option<String>, Disconnected> {
        Ok(self.adapter.ask(&mut self.port, req, Instant::now())?)
    }

    /// Shows what happened on the adapter link and appends it to `adapter-events.txt`, with the trip it happened in.
    fn report_adapter(&mut self, trip_id: Option<&str>) {
        use std::io::Write;
        let events = self.adapter.take_events();
        for e in &events {
            match e {
                Event::Restarted { .. } => self.port.stats.restarts += 1,
                Event::BatchResting { .. } => self.port.stats.batch_rests += 1,
                _ => {}
            }
        }
        let Some(last) = events.last() else { return };
        let status = match last {
            Event::Restarted { .. } => "adapter restarted, waiting to restore settings".to_owned(),
            Event::Restored { header_ok: true } => {
                "adapter restarted itself; settings restored".to_owned()
            }
            Event::Restored { header_ok: false } => {
                "adapter restarted itself; header not confirmed yet".to_owned()
            }
            Event::RestoreSkipped => "adapter settings unconfirmed, retry pending".to_owned(),
            Event::BatchResting { pids, rest } => {
                format!(
                    "PIDs {pids:02X?} batch failed, retry in {}s",
                    rest.as_secs()
                )
            }
            Event::PidResting { pid, rest } => {
                format!("PID {pid:02X} not answered; resting {}s", rest.as_secs())
            }
        };
        self.show(|m| m.status = status);
        let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let trip = trip_id.unwrap_or("-");
        let lines: String = events
            .iter()
            .map(|e| format!("{time} {trip} {e:?}\n"))
            .collect();
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.csv_dir.join("adapter-events.txt"))
        {
            let _ = f.write_all(lines.as_bytes());
        }
    }

    fn recover(&self) {
        for e in std::fs::read_dir(self.root.join("CsvLogs"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let vin = e.file_name().to_string_lossy().into_owned();
            if !valid_vin(&vin) {
                continue;
            }
            let dir = e.path();
            for marker in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let name = marker.file_name().to_string_lossy().into_owned();
                if !name.starts_with("open-") {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(marker.path()) else {
                    continue;
                };
                let (pin, profile) = if name == "open-trip" && vin == LEGACY_VIN {
                    let Ok(p) = profiles::starter() else { continue };
                    (
                        Pin {
                            vin: vin.clone(),
                            trip_id: raw.trim().to_string(),
                            profile: "legacy".into(),
                        },
                        p,
                    )
                } else {
                    let Ok(pin) = serde_json::from_str::<Pin>(&raw) else {
                        continue;
                    };
                    if !pin.valid() || pin.vin != vin || pin.marker(&dir) != marker.path() {
                        continue;
                    }
                    let Some(p) = std::fs::read(dir.join(format!("{}.profile.json", pin.trip_id)))
                        .ok()
                        .and_then(|b| Profile::parse(&b).ok())
                    else {
                        continue;
                    };
                    if p.key() != pin.profile || !p.matches(&vin) {
                        continue;
                    }
                    (pin, p)
                };
                if !pin.valid() {
                    continue;
                }
                let path = dir.join(file_name(&pin.trip_id));
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Some(end) = text.rfind('\n').map(|i| i + 1) else {
                    continue;
                };
                let Some(complete) = text.get(..end) else {
                    continue;
                };
                let Some(rows) = profile.parse_rows(complete) else {
                    continue;
                };
                if end < text.len() && profiles::atomic(&path, complete.as_bytes()).is_err() {
                    continue;
                }
                if rows.is_empty() {
                    let _ = std::fs::remove_file(marker.path());
                    let _ = std::fs::remove_file(path);
                    continue;
                }
                finish(&dir, &pin, &profile, &rows, &self.upload);
            }
        }
    }
}

fn finish(dir: &Path, pin: &Pin, p: &Profile, rows: &[Row], upload: &Sender<UploadMsg>) {
    if let Some(summary) = p.summary(&pin.trip_id, rows)
        && let Ok(serde_json::Value::Object(mut json)) = serde_json::to_value(summary)
    {
        json.insert("vin".into(), pin.vin.clone().into());
        json.insert("profile".into(), pin.profile.clone().into());
        if let Ok(bytes) = serde_json::to_vec(&json)
            && profiles::atomic(&dir.join(format!("{}.summary.json", pin.trip_id)), &bytes).is_ok()
        {
            let _ = upload.send(UploadMsg::TripDone(pin.clone()));
        }
    }
}

struct Trip {
    pin: Pin,
    dir: PathBuf,
    file: std::fs::File,
    rows: Vec<Row>,
    profile: Arc<Profile>,
    columns: Arc<Vec<String>>,
}

impl Trip {
    fn open(dir: &Path, pin: Pin, profile: Arc<Profile>) -> std::io::Result<Self> {
        use std::io::Write;
        let mut file = std::fs::File::create_new(dir.join(file_name(&pin.trip_id)))?;
        file.write_all(profile.header().as_bytes())?;
        profiles::atomic(
            &dir.join(format!("{}.profile.json", pin.trip_id)),
            &serde_json::to_vec(&*profile)?,
        )?;
        profiles::atomic(&pin.marker(dir), &serde_json::to_vec(&pin)?)?;
        Ok(Self {
            pin,
            dir: dir.into(),
            file,
            rows: Vec::new(),
            columns: Arc::new(profile.columns()),
            profile,
        })
    }
    fn append(&mut self, row: Row, upload: &Sender<UploadMsg>) -> std::io::Result<()> {
        use std::io::Write;
        self.file
            .write_all(self.profile.format_row(&row).as_bytes())?;
        self.file.flush()?;
        let _ = upload.send(UploadMsg::Live {
            pin: self.pin.clone(),
            seq: self.rows.len() as u64,
            row: WireRow::from(&row),
            columns: self.columns.clone(),
        });
        self.rows.push(row);
        Ok(())
    }
    fn km(&self) -> Option<f64> {
        let index = if self.profile.ranger_layout() {
            car_core::catalog::col::ODOMETER
        } else {
            let id = self.profile.log.roles.get("odometer")?;
            self.profile
                .log
                .columns
                .iter()
                .position(|c| &c.signal == id)?
        };
        let mut readings = self
            .rows
            .iter()
            .filter_map(|r| r.get(index))
            .filter(|v| *v > 0.);
        let start = readings.next()?;
        Some(readings.next_back().unwrap_or(start) - start)
    }
    fn close(self, upload: &Sender<UploadMsg>) {
        if self.rows.is_empty() {
            let _ = std::fs::remove_file(self.pin.marker(&self.dir));
            let _ = std::fs::remove_file(self.dir.join(file_name(&self.pin.trip_id)));
            return;
        }
        finish(&self.dir, &self.pin, &self.profile, &self.rows, upload)
    }
}
