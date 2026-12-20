//! What the app may send to the ELM327 adapter, and how its text replies become ECU messages.
//!
//! The car is read-only by construction: [`Request`] has no variant for any service that changes state in a module,
//! and [`Request::to_wire`] is the only way to produce adapter input.

use std::collections::BTreeMap;

/// An 11-bit CAN identifier (`0x000`–`0x7FF`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Header(u16);

impl Header {
    pub fn new(raw: u16) -> Option<Header> {
        (raw <= 0x7FF).then_some(Header(raw))
    }

    /// For constant tables of known module addresses; masks to 11 bits.
    pub const fn from_raw(raw: u16) -> Header {
        Header(raw & 0x7FF)
    }

    /// The identifier a module answers on for a request sent to this one (ISO 15765-4: request + 8).
    pub fn response(self) -> Header {
        Header(self.0.saturating_add(8).min(0x7FF))
    }

    pub fn raw(self) -> u16 {
        self.0
    }
}

/// The AT commands the app uses. Each maps to exactly one adapter command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtCommand {
    Reset,
    Defaults,
    EchoOff,
    LinefeedsOff,
    SpacesOff,
    HeadersOn,
    /// `ATSP6`: ISO 15765-4 CAN, 11-bit IDs, 500 kbps, this car's protocol. A fixed protocol skips the adapter's
    /// search, which takes seconds after every reset and tries the other protocols on the port.
    ProtocolCan11Bit500k,
    CanAutoFormatOn,
    /// `ATST hh`: reply timeout in units of 4 ms.
    Timeout(u8),
    /// `ATAT n`: adaptive timing mode 0–2.
    AdaptiveTiming(u8),
    SetHeader(Header),
    ReceiveAddress(Header),
    ReadVoltage,
}

/// One to six Mode 01 PIDs for one request: on CAN, J1979 lets a tester ask up to six at once and the ECU answers
/// them in one message (`41 p1 data… p2 data…`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pids {
    list: [u8; 6],
    len: u8,
}

impl Pids {
    pub const MAX: usize = 6;

    /// `None` when `pids` is empty or longer than [`Pids::MAX`].
    pub fn new(pids: &[u8]) -> Option<Pids> {
        if pids.is_empty() {
            return None;
        }
        let mut list = [0; Pids::MAX];
        list.get_mut(..pids.len())?.copy_from_slice(pids);
        Some(Pids {
            list,
            len: u8::try_from(pids.len()).ok()?,
        })
    }

    pub fn as_slice(&self) -> &[u8] {
        self.list.get(..usize::from(self.len)).unwrap_or_default()
    }
}

/// Everything the app can ask the adapter. Only reads: AT commands, OBD Mode 01 and 09, UDS ReadDataByIdentifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    At(AtCommand),
    Mode01 {
        pid: u8,
    },
    /// Several Mode 01 PIDs in one request.
    Mode01Many(Pids),
    Mode09 {
        pid: u8,
    },
    /// UDS `22`, sent to the header set by the last [`AtCommand::SetHeader`].
    ReadDid {
        did: u16,
    },
}

impl Request {
    /// The exact bytes to write to the adapter, ending with `\r`.
    pub fn to_wire(&self) -> String {
        let body = match self {
            Request::At(at) => match at {
                AtCommand::Reset => "ATZ".to_owned(),
                AtCommand::Defaults => "ATD".to_owned(),
                AtCommand::EchoOff => "ATE0".to_owned(),
                AtCommand::LinefeedsOff => "ATL0".to_owned(),
                AtCommand::SpacesOff => "ATS0".to_owned(),
                AtCommand::HeadersOn => "ATH1".to_owned(),
                AtCommand::ProtocolCan11Bit500k => "ATSP6".to_owned(),
                AtCommand::CanAutoFormatOn => "ATCAF1".to_owned(),
                AtCommand::Timeout(t) => format!("ATST{t:02X}"),
                AtCommand::AdaptiveTiming(m) => format!("ATAT{}", m.min(&2)),
                AtCommand::SetHeader(h) => format!("ATSH{:03X}", h.0),
                AtCommand::ReceiveAddress(h) => format!("ATCRA{:03X}", h.0),
                AtCommand::ReadVoltage => "ATRV".to_owned(),
            },
            Request::Mode01 { pid } => format!("01{pid:02X}"),
            Request::Mode01Many(pids) => pids
                .as_slice()
                .iter()
                .fold("01".to_owned(), |s, p| s + &format!("{p:02X}")),
            Request::Mode09 { pid } => format!("09{pid:02X}"),
            Request::ReadDid { did } => format!("22{did:04X}"),
        };
        body + "\r"
    }
}

/// The voltage at the OBD port from an `ATRV` reply (`12.4V`).
pub fn volts(reply: &str) -> Option<f64> {
    reply
        .split(['\r', '\n'])
        .rev()
        .find_map(|l| l.trim().strip_suffix('V')?.parse().ok())
}

/// Collects BLE notifications until the adapter's `>` prompt ends a reply.
#[derive(Debug, Default)]
pub struct ReplyAssembler {
    buf: Vec<u8>,
}

impl ReplyAssembler {
    /// Adds bytes; returns the reply text (without the prompt) once a `>` arrives. Bytes after it are kept.
    pub fn push(&mut self, bytes: &[u8]) -> Option<String> {
        self.buf.extend_from_slice(bytes);
        let end = self.buf.iter().position(|&b| b == b'>')?;
        let rest = self.buf.split_off(end);
        let reply = String::from_utf8_lossy(&self.buf).into_owned();
        self.buf = rest.get(1..).map(<[u8]>::to_vec).unwrap_or_default();
        Some(reply)
    }
}

/// One module's answer. `payload` starts at the service byte (`41`, `49`, `62`, `7F`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcuMessage {
    /// `None` when the adapter's headers are off.
    pub header: Option<Header>,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReplyError {
    #[error("no data")]
    NoData,
    #[error("stopped")]
    Stopped,
    #[error("CAN error")]
    CanError,
    #[error("buffer full")]
    BufferFull,
    #[error("adapter did not understand the command")]
    Unsupported,
    #[error("negative response to service {service:02X}: {code:02X}")]
    Negative { service: u8, code: u8 },
    #[error("unreadable reply: {0}")]
    Garbled(String),
}

/// Parses one reply (the text before the `>` prompt) into one message per answering module.
///
/// Handles spaces on and off, headers on and off, ISO-TP first and consecutive frames, the adapter's own
/// multi-line form (`014` / `0: …`) and a leading `SEARCHING...`. A reply where every module answered `7F` is
/// [`ReplyError::Negative`].
pub fn parse_reply(text: &str) -> Result<Vec<EcuMessage>, ReplyError> {
    let lines: Vec<&str> = text
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "SEARCHING...")
        .collect();
    if let Some(err) = lines.iter().find_map(|l| status_error(l)) {
        return Err(err);
    }
    if lines.is_empty() {
        return Err(ReplyError::NoData);
    }

    let messages = if lines.first().is_some_and(|l| is_byte_count(l)) {
        vec![multiline(&lines)?]
    } else {
        frames(&lines)?
    };

    let (negative, positive): (Vec<_>, Vec<_>) = messages
        .into_iter()
        .partition(|m| m.payload.first() == Some(&0x7F));
    if positive.is_empty() {
        return match negative
            .first()
            .map(|m| (m.payload.get(1), m.payload.get(2)))
        {
            Some((Some(&service), Some(&code))) => Err(ReplyError::Negative { service, code }),
            _ => Err(ReplyError::Garbled(text.to_owned())),
        };
    }
    Ok(positive)
}

/// The VIN from a Mode 09 PID 02 reply or a UDS `22 F190` reply.
pub fn vin(messages: &[EcuMessage]) -> Option<String> {
    messages.iter().find_map(|m| {
        let data = match m.payload.as_slice() {
            [0x49, 0x02, 0x01, rest @ ..] | [0x62, 0xF1, 0x90, rest @ ..] => rest,
            _ => return None,
        };
        let s: String = data
            .iter()
            .filter(|b| b.is_ascii_alphanumeric())
            .map(|&b| char::from(b))
            .collect();
        (s.len() == 17).then_some(s)
    })
}

fn status_error(line: &str) -> Option<ReplyError> {
    match line {
        "NO DATA" | "UNABLE TO CONNECT" => Some(ReplyError::NoData),
        "STOPPED" => Some(ReplyError::Stopped),
        "CAN ERROR" | "BUS ERROR" | "BUS INIT: ...ERROR" => Some(ReplyError::CanError),
        "BUFFER FULL" => Some(ReplyError::BufferFull),
        "?" => Some(ReplyError::Unsupported),
        _ => None,
    }
}

/// The adapter's multi-line form starts with the total byte count as three hex digits (`014`).
fn is_byte_count(line: &str) -> bool {
    line.len() == 3 && line.chars().all(|c| c.is_ascii_hexdigit())
}

fn multiline(lines: &[&str]) -> Result<EcuMessage, ReplyError> {
    let mut iter = lines.iter();
    let count = iter
        .next()
        .and_then(|l| usize::from_str_radix(l, 16).ok())
        .ok_or_else(|| ReplyError::Garbled(lines.join("\r")))?;
    let mut payload = Vec::with_capacity(count);
    for line in iter {
        let (_, bytes) = line
            .split_once(':')
            .ok_or_else(|| ReplyError::Garbled((*line).to_owned()))?;
        payload.extend(hex_bytes(bytes)?);
    }
    payload.truncate(count);
    Ok(EcuMessage {
        header: None,
        payload,
    })
}

/// Lines of CAN frames. With headers on, each line is `<3-digit id> <PCI> <data…>`; with headers off, the adapter
/// has already removed the PCI byte of single frames.
fn frames(lines: &[&str]) -> Result<Vec<EcuMessage>, ReplyError> {
    struct Partial {
        expected: usize,
        payload: Vec<u8>,
    }
    let mut order: Vec<Option<Header>> = Vec::new();
    let mut partial: BTreeMap<Option<u16>, Partial> = BTreeMap::new();
    let mut headerless: Vec<EcuMessage> = Vec::new();

    for line in lines {
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        let has_header = !compact.len().is_multiple_of(2);
        let (header, bytes) = if has_header {
            let (id, rest) = compact.split_at(3);
            let raw =
                u16::from_str_radix(id, 16).map_err(|_| ReplyError::Garbled((*line).to_owned()))?;
            (Header::new(raw), hex_bytes(rest)?)
        } else {
            (None, hex_bytes(&compact)?)
        };
        if !has_header {
            // Headers off: one complete message per line, PCI already removed.
            headerless.push(EcuMessage {
                header: None,
                payload: bytes,
            });
            continue;
        }
        let key = header.map(Header::raw);
        if !order.contains(&header) {
            order.push(header);
        }
        let pci = *bytes
            .first()
            .ok_or_else(|| ReplyError::Garbled((*line).to_owned()))?;
        let data = bytes.get(1..).unwrap_or_default();
        match pci >> 4 {
            0 => {
                let len = usize::from(pci & 0x0F);
                let mut payload = data.to_vec();
                payload.truncate(len);
                partial.insert(
                    key,
                    Partial {
                        expected: len,
                        payload,
                    },
                );
            }
            1 => {
                let len = (usize::from(pci & 0x0F) << 8) | usize::from(*data.first().unwrap_or(&0));
                let payload = data.get(1..).unwrap_or_default().to_vec();
                partial.insert(
                    key,
                    Partial {
                        expected: len,
                        payload,
                    },
                );
            }
            2 => {
                let p = partial
                    .get_mut(&key)
                    .ok_or_else(|| ReplyError::Garbled((*line).to_owned()))?;
                p.payload.extend_from_slice(data);
            }
            _ => return Err(ReplyError::Garbled((*line).to_owned())),
        }
    }

    let with_header: Result<Vec<EcuMessage>, ReplyError> = order
        .into_iter()
        .map(|header| {
            let p = partial
                .remove(&header.map(Header::raw))
                .ok_or_else(|| ReplyError::Garbled(lines.join("\r")))?;
            if p.payload.len() < p.expected {
                return Err(ReplyError::Garbled(lines.join("\r")));
            }
            let mut payload = p.payload;
            payload.truncate(p.expected);
            Ok(EcuMessage { header, payload })
        })
        .collect();
    headerless.extend(with_header?);
    Ok(headerless)
}

fn hex_bytes(s: &str) -> Result<Vec<u8>, ReplyError> {
    let compact: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !compact.len().is_multiple_of(2) {
        return Err(ReplyError::Garbled(s.to_owned()));
    }
    compact
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or_else(|| ReplyError::Garbled(s.to_owned()))
        })
        .collect()
}
