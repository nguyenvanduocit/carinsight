mod common;

use car_core::elm::{
    AtCommand, Header, Pids, ReplyAssembler, ReplyError, Request, parse_reply, vin, volts,
};
use common::reply;

#[test]
fn to_wire_only_allowlisted() {
    assert_eq!(
        Request::At(AtCommand::ProtocolCan11Bit500k).to_wire(),
        "ATSP6\r"
    );
    assert_eq!(Request::ReadDid { did: 0x2813 }.to_wire(), "222813\r");
    assert_eq!(Request::Mode01 { pid: 0x0C }.to_wire(), "010C\r");
    assert_eq!(Request::Mode09 { pid: 0x02 }.to_wire(), "0902\r");
    assert_eq!(
        Request::Mode01Many(Pids::new(&[0x0C, 0x0D, 0x7A]).unwrap()).to_wire(),
        "010C0D7A\r"
    );
    assert!(Pids::new(&[]).is_none());
    assert!(Pids::new(&[1, 2, 3, 4, 5, 6, 7]).is_none());
    assert_eq!(volts("ATRV\r12.2V\r\r"), Some(12.2));
    assert_eq!(volts("?\r"), None);
    let h = Header::new(0x726).unwrap();
    assert_eq!(Request::At(AtCommand::SetHeader(h)).to_wire(), "ATSH726\r");
    assert_eq!(
        Request::At(AtCommand::ReceiveAddress(h.response())).to_wire(),
        "ATCRA72E\r"
    );
    assert_eq!(Request::At(AtCommand::Timeout(0x32)).to_wire(), "ATST32\r");
    assert!(Header::new(0x800).is_none());
}

#[test]
fn assembler_joins_fragments() {
    let mut a = ReplyAssembler::default();
    assert_eq!(a.push(b"41 0C 0C"), None);
    assert_eq!(a.push(b" E4 \r\r>").as_deref(), Some("41 0C 0C E4 \r\r"));
    assert_eq!(a.push(b"OK\r\r>").as_deref(), Some("OK\r\r"));
}

#[test]
fn parses_two_ecus_headers_on() {
    let msgs = parse_reply(&reply("E0 L0 S1 H1", "010D")).unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].header, Header::new(0x7E8));
    assert_eq!(msgs[1].header, Header::new(0x7E9));
    assert_eq!(msgs[0].payload, vec![0x41, 0x0D, 0x00]);
}

#[test]
fn parses_headers_off_with_searching() {
    let msgs = parse_reply(&reply("E0 L0 S1 H0", "0100")).unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0].header, None);
    assert_eq!(msgs[0].payload, vec![0x41, 0x00, 0x98, 0x3B, 0x00, 0x13]);
}

#[test]
fn parses_multiframe_headers_on_spaces_on() {
    let msgs = parse_reply(&reply("E0 L0 S1 H1 SH726 CRA72E", "22DE00")).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].payload.len(), 13);
    assert_eq!(&msgs[0].payload[..3], &[0x62, 0xDE, 0x00]);
}

#[test]
fn parses_multiframe_spaces_off() {
    let msgs = parse_reply(&reply("E0 L0 S0 H1 SH726 CRA72E", "22F190")).unwrap();
    assert_eq!(vin(&msgs).as_deref(), Some("DEM00000000000000"));
}

#[test]
fn parses_elm_multiline_vin() {
    let msgs = parse_reply(&reply("E0 L0 S1 H0", "0902")).unwrap();
    assert_eq!(vin(&msgs).as_deref(), Some("DEM00000000000000"));
}

#[test]
fn negative_reply() {
    let r = parse_reply(&reply("E0 L0 S0 H1 SH726 CRA72E", "22412A"));
    assert_eq!(
        r,
        Err(ReplyError::Negative {
            service: 0x22,
            code: 0x31
        })
    );
}

#[test]
fn noise() {
    assert_eq!(parse_reply("NO DATA\r\r"), Err(ReplyError::NoData));
    assert_eq!(parse_reply("STOPPED\r\r"), Err(ReplyError::Stopped));
    assert_eq!(parse_reply("CAN ERROR\r\r"), Err(ReplyError::CanError));
    assert_eq!(parse_reply("BUFFER FULL\r\r"), Err(ReplyError::BufferFull));
    assert_eq!(parse_reply("?\r\r"), Err(ReplyError::Unsupported));
    assert!(matches!(
        parse_reply("41 0C ZZ\r\r"),
        Err(ReplyError::Garbled(_))
    ));
}
