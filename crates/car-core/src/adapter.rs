//! One conversation with the ELM327 over a [`Port`]: header selection, Mode 01 batches that recover group by group,
//! and putting the adapter's settings back when it restarts on its own mid-session.
//!
//! The adapter can reboot while Bluetooth stays up (seen 2026-12-20 13:20:23): it comes back with echo on, spaces on
//! and headers off, and forgets `ATSH`/`ATCRA`. [`restarted`] spots that in the reply to any OBD request, and
//! [`Adapter::ask`] then restores the settings and the header before asking once more. Only [`Request`]s go to the
//! port, so this module adds no way to write to the car.
//!
//! No clock is read here: every call takes `now`, so the policy runs in tests against scripted replies.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::catalog::split_mode01;
use crate::elm::{AtCommand, EcuMessage, Header, Pids, ReplyError, Request, parse_reply};

/// Where requests go: the app's Bluetooth link, or a scripted adapter in tests.
pub trait Port {
    /// Sends `req` and waits for its reply (the text before the `>` prompt); `Ok(None)` when none came in time.
    fn exchange(&mut self, req: Request) -> Result<Option<String>, PortClosed>;
}

/// The link to the adapter is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortClosed;

/// The settings every session needs, sent after `ATZ` and again after the adapter restarts by itself.
pub const SETTINGS: [AtCommand; 6] = [
    AtCommand::EchoOff,
    AtCommand::LinefeedsOff,
    AtCommand::SpacesOff,
    AtCommand::HeadersOn,
    AtCommand::ProtocolCan11Bit500k,
    AtCommand::CanAutoFormatOn,
];

/// A Mode 01 batch is asked again at most this many times within one call when its reply is unreadable.
pub const BATCH_RETRIES: u32 = 1;
/// Calls in a row whose batch stayed unreadable before the batch rests.
pub const FAILURES_BEFORE_REST: u32 = 2;
/// How long a batch, or a PID asked alone, rests the first time; doubled each time it rests again, up to
/// [`REST_MAX`]. Short next to the 60 s without RPM that ends a trip.
pub const REST_FIRST: Duration = Duration::from_secs(5);
pub const REST_MAX: Duration = Duration::from_secs(30);
/// A second restore within this time is not attempted: the request just goes unanswered, so an adapter that keeps
/// rebooting cannot hold the logger in a loop of restores.
pub const RESTORE_GAP: Duration = Duration::from_secs(5);

/// What happened on the link, for the status line and the adapter log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The reply to `request` showed the adapter had restarted: `sign` says how.
    Restarted { request: String, sign: RestartSign },
    /// The settings and the header were sent again; `header_ok` is false when the adapter did not confirm the header.
    Restored { header_ok: bool },
    /// The adapter failed to confirm the settings. Keep requests paused until the next restore.
    RestoreSkipped,
    /// A Mode 01 batch stayed unreadable and is left out for `rest`.
    BatchResting { pids: Vec<u8>, rest: Duration },
    /// A PID the batch reply left out, asked alone, did not answer either; left out for `rest`.
    PidResting { pid: u8, rest: Duration },
}

/// The sign that gave a restart away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartSign {
    /// The `ELM327 …` start-up line.
    Banner,
    /// The reply begins with the request itself: echo is back on.
    Echo,
    /// A reply parsed without CAN identifiers: headers are off.
    NoHeaders,
}

/// How the adapter's reply to an OBD request shows it restarted since its settings were sent; `None` when it shows
/// no sign, and always for AT commands (whose replies legitimately carry the banner and, before `ATE0`, the echo).
#[must_use]
pub fn restarted(req: &Request, reply: &str) -> Option<RestartSign> {
    if matches!(req, Request::At(_)) {
        return None;
    }
    if reply.contains("ELM327") {
        return Some(RestartSign::Banner);
    }
    let wire = req.to_wire();
    let sent = wire.trim_end();
    let first = reply
        .split(['\r', '\n'])
        .map(str::trim)
        .find(|l| !l.is_empty());
    if first.is_some_and(|l| l.replace(' ', "").eq_ignore_ascii_case(sent)) {
        return Some(RestartSign::Echo);
    }
    match parse_reply(reply) {
        Ok(msgs) if msgs.iter().any(|m| m.header.is_none()) => Some(RestartSign::NoHeaders),
        _ => None,
    }
}

/// Repeated failures of one thing (a batch, or a PID asked alone) and the rest that follows them.
#[derive(Debug, Clone, Default)]
struct Health {
    failures: u32,
    rests: u32,
    rest_until: Option<Instant>,
}

impl Health {
    fn resting(&self, now: Instant) -> bool {
        self.rest_until.is_some_and(|t| now < t)
    }

    fn ok(&mut self) {
        *self = Health::default();
    }

    /// Counts a failure; returns the rest it starts, if this failure is the one that starts it.
    fn fail(&mut self, now: Instant) -> Option<Duration> {
        self.failures = self.failures.saturating_add(1);
        if self.failures < FAILURES_BEFORE_REST {
            return None;
        }
        let rest = REST_FIRST
            .saturating_mul(2u32.saturating_pow(self.rests))
            .min(REST_MAX);
        self.failures = 0;
        self.rests = self.rests.saturating_add(1);
        self.rest_until = now.checked_add(rest);
        Some(rest)
    }
}

/// How one batch reply turned out.
enum Batch {
    /// Every PID asked answered.
    Full(Vec<EcuMessage>),
    /// Some answered; `missing` did not.
    Partial(Vec<EcuMessage>, Vec<u8>),
    /// No answer, `NO DATA`, `STOPPED` or a bus error: the car is quiet, not confused.
    Silent,
    /// A reply that could not be read as answers to these PIDs.
    Unreadable,
}

fn classify(reply: Option<&str>, header: Header, pids: Pids) -> Batch {
    let Some(text) = reply else {
        return Batch::Silent;
    };
    let msgs = match parse_reply(text) {
        Ok(msgs) => msgs,
        Err(ReplyError::NoData | ReplyError::Stopped | ReplyError::CanError) => {
            return Batch::Silent;
        }
        Err(_) => return Batch::Unreadable,
    };
    let expected = header.response();
    let mut answers: Vec<EcuMessage> = Vec::new();
    for m in msgs
        .iter()
        .filter(|m| m.header.is_none_or(|h| h == expected))
    {
        match split_mode01(m, pids.as_slice()) {
            Some(split) => answers.extend(split),
            None => return Batch::Unreadable,
        }
    }
    let answered = |pid: &u8| answers.iter().any(|m| m.payload.get(1) == Some(pid));
    let missing: Vec<u8> = pids
        .as_slice()
        .iter()
        .copied()
        .filter(|p| !answered(p))
        .collect();
    if answers.is_empty() {
        Batch::Unreadable
    } else if missing.is_empty() {
        Batch::Full(answers)
    } else {
        Batch::Partial(answers, missing)
    }
}

/// The session's view of the adapter: which header it is set to and how each batch has been doing. Start a new one
/// for every connection.
#[derive(Debug, Default)]
pub struct Adapter {
    header: Option<Header>,
    batches: BTreeMap<(Header, Pids), Health>,
    alone: BTreeMap<(Header, u8), Health>,
    restored_at: Option<Instant>,
    needs_settings: bool,
    events: Vec<Event>,
}

fn confirmed(reply: Option<String>) -> bool {
    reply.is_some_and(|r| r.split(['\r', '\n']).any(|line| line.trim() == "OK"))
}

impl Adapter {
    /// Restarts the adapter (`ATZ`) and sends [`SETTINGS`].
    pub fn start<P: Port>(&mut self, port: &mut P) -> Result<(), PortClosed> {
        *self = Adapter::default();
        port.exchange(Request::At(AtCommand::Reset))?;
        for at in SETTINGS {
            if !confirmed(port.exchange(Request::At(at))?) {
                self.needs_settings = true;
                break;
            }
        }
        Ok(())
    }

    /// What happened since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Sends one request. When the reply shows the adapter restarted, the settings and the header in force are sent
    /// again and the request is asked once more; a reply that still shows a restart counts as no reply.
    pub fn ask<P: Port>(
        &mut self,
        port: &mut P,
        req: Request,
        now: Instant,
    ) -> Result<Option<String>, PortClosed> {
        if matches!(req, Request::At(_)) {
            return port.exchange(req);
        }
        if !self.ensure_settings(port, now)? {
            return Ok(None);
        }
        let reply = port.exchange(req)?;
        let Some(sign) = reply.as_deref().and_then(|r| restarted(&req, r)) else {
            return Ok(reply);
        };
        self.events.push(Event::Restarted {
            request: req.to_wire().trim_end().to_owned(),
            sign,
        });
        let want = self.header.take();
        self.needs_settings = true;
        if !self.ensure_settings(port, now)? {
            return Ok(None);
        }
        let header_ok = match want {
            Some(h) => self.select(port, h.raw(), now)?,
            None => true,
        };
        self.events.push(Event::Restored { header_ok });
        if !header_ok {
            return Ok(None);
        }
        let again = port.exchange(req)?;
        if again.as_deref().and_then(|r| restarted(&req, r)).is_some() {
            self.header = None;
            self.needs_settings = true;
            self.events.push(Event::RestoreSkipped);
            return Ok(None);
        }
        Ok(again)
    }

    /// Avoid a tight loop of empty CSV rows while waiting to restore the adapter.
    pub fn retry_after(&self, now: Instant) -> Option<Duration> {
        if !self.needs_settings {
            return None;
        }
        let remaining =
            RESTORE_GAP.saturating_sub(now.saturating_duration_since(self.restored_at?));
        (!remaining.is_zero()).then_some(remaining)
    }

    fn ensure_settings<P: Port>(&mut self, port: &mut P, now: Instant) -> Result<bool, PortClosed> {
        if !self.needs_settings {
            return Ok(true);
        }
        if self.retry_after(now).is_some() {
            return Ok(false);
        }
        self.restored_at = Some(now);
        for at in SETTINGS {
            if !confirmed(port.exchange(Request::At(at))?) {
                self.events.push(Event::RestoreSkipped);
                return Ok(false);
            }
        }
        self.needs_settings = false;
        Ok(true)
    }

    /// Points the adapter at `header` (`ATSH` + `ATCRA` for its answer). False when the adapter did not confirm
    /// both; the next call then tries again rather than trusting a header that may not be set.
    pub fn select<P: Port>(
        &mut self,
        port: &mut P,
        header: u16,
        now: Instant,
    ) -> Result<bool, PortClosed> {
        let Some(h) = Header::new(header) else {
            return Ok(false);
        };
        if !self.ensure_settings(port, now)? {
            return Ok(false);
        }
        if self.header == Some(h) {
            return Ok(true);
        }
        let set = confirmed(self.ask(port, Request::At(AtCommand::SetHeader(h)), now)?)
            && confirmed(self.ask(
                port,
                Request::At(AtCommand::ReceiveAddress(h.response())),
                now,
            )?);
        self.header = set.then_some(h);
        Ok(set)
    }

    /// One request to the module at `header`, parsed; empty when it did not answer or answered negatively.
    pub fn ask_module<P: Port>(
        &mut self,
        port: &mut P,
        header: u16,
        req: Request,
        now: Instant,
    ) -> Result<Vec<EcuMessage>, PortClosed> {
        if !self.select(port, header, now)? {
            return Ok(Vec::new());
        }
        Ok(self
            .ask(port, req, now)?
            .and_then(|r| parse_reply(&r).ok())
            .unwrap_or_default())
    }

    /// One Mode 01 batch to the module at `header`, answered as one message per PID.
    ///
    /// - A full answer: done.
    /// - A partial answer: the PIDs left out are asked alone, each unless it is resting after failing alone.
    /// - Silence: nothing more is asked, so a quiet car costs one request per batch, not one per PID.
    /// - An unreadable reply: asked again up to [`BATCH_RETRIES`] times; after [`FAILURES_BEFORE_REST`] calls in a
    ///   row that stay unreadable the batch rests (see [`REST_FIRST`]), then is asked again. Other batches, and
    ///   later calls once the rest is over, still go out as batches. Read singles while the group rests.
    pub fn ask_mode01<P: Port>(
        &mut self,
        port: &mut P,
        header: u16,
        pids: Pids,
        now: Instant,
    ) -> Result<Vec<EcuMessage>, PortClosed> {
        let Some(h) = Header::new(header) else {
            return Ok(Vec::new());
        };
        if !self.select(port, header, now)? {
            return Ok(Vec::new());
        }
        if self.batch(h, pids).resting(now) {
            return self.fallback(port, h, pids, now);
        }
        let mut retries = 0;
        loop {
            let reply = self.ask(port, Request::Mode01Many(pids), now)?;
            match classify(reply.as_deref(), h, pids) {
                Batch::Full(answers) => {
                    self.batch(h, pids).ok();
                    return Ok(answers);
                }
                Batch::Partial(mut answers, missing) => {
                    self.batch(h, pids).ok();
                    self.read_missing(port, h, &missing, now, &mut answers)?;
                    return Ok(answers);
                }
                Batch::Silent => return Ok(Vec::new()),
                Batch::Unreadable if retries < BATCH_RETRIES => retries += 1,
                Batch::Unreadable => {
                    if let Some(rest) = self.batch(h, pids).fail(now) {
                        self.events.push(Event::BatchResting {
                            pids: pids.as_slice().to_vec(),
                            rest,
                        });
                    }
                    return self.fallback(port, h, pids, now);
                }
            }
        }
    }

    // A rejected batch must not hide RPM or the other working PIDs for the duration of the cooldown.
    fn fallback<P: Port>(
        &mut self,
        port: &mut P,
        header: Header,
        pids: Pids,
        now: Instant,
    ) -> Result<Vec<EcuMessage>, PortClosed> {
        let mut answers = Vec::new();
        if pids.as_slice().len() > 1 {
            self.read_missing(port, header, pids.as_slice(), now, &mut answers)?;
        }
        Ok(answers)
    }

    fn read_missing<P: Port>(
        &mut self,
        port: &mut P,
        header: Header,
        pids: &[u8],
        now: Instant,
        answers: &mut Vec<EcuMessage>,
    ) -> Result<(), PortClosed> {
        for &pid in pids {
            match self.ask_alone(port, header, pid, now)? {
                Alone::Answered(msgs) => answers.extend(msgs),
                Alone::Skipped | Alone::NotAnswered => {}
                Alone::Silent => break,
            }
        }
        Ok(())
    }

    fn ask_alone<P: Port>(
        &mut self,
        port: &mut P,
        header: Header,
        pid: u8,
        now: Instant,
    ) -> Result<Alone, PortClosed> {
        if self.alone(header, pid).resting(now) {
            return Ok(Alone::Skipped);
        }
        if !self.select(port, header.raw(), now)? {
            return Ok(Alone::Silent);
        }
        let reply = self.ask(port, Request::Mode01 { pid }, now)?;
        let Some(text) = reply else {
            return Ok(Alone::Silent);
        };
        let expected = header.response();
        let answer: Vec<EcuMessage> = match parse_reply(&text) {
            Ok(msgs) => msgs
                .into_iter()
                .filter(|m| {
                    m.header.is_none_or(|h| h == expected) && m.payload.starts_with(&[0x41, pid])
                })
                .collect(),
            Err(ReplyError::Stopped | ReplyError::CanError) => return Ok(Alone::Silent),
            Err(_) => Vec::new(),
        };
        if answer.is_empty() {
            if let Some(rest) = self.alone(header, pid).fail(now) {
                self.events.push(Event::PidResting { pid, rest });
            }
            return Ok(Alone::NotAnswered);
        }
        self.alone(header, pid).ok();
        Ok(Alone::Answered(answer))
    }

    fn batch(&mut self, header: Header, pids: Pids) -> &mut Health {
        self.batches.entry((header, pids)).or_default()
    }

    fn alone(&mut self, header: Header, pid: u8) -> &mut Health {
        self.alone.entry((header, pid)).or_default()
    }
}

enum Alone {
    Answered(Vec<EcuMessage>),
    NotAnswered,
    Skipped,
    Silent,
}
