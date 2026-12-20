use car_core::catalog::{CHANNELS, Source, decode, split_mode01};
use car_core::elm::parse_reply;

/// The PCM's single-PID answers, verbatim from the app's probe log of 2026-12-19 (headers on, spaces off).
const SINGLE: [(u8, &str); 5] = [
    (0x0C, "7E804410C0CE4"),
    (0x69, "7E81009416907434380\r7E821000000CCCCCCCC"),
    (0x71, "7E81008417107F5F500\r7E8210001CCCCCCCCCC"),
    (0x78, "7E8100B41780305A405\r7E8217876E476E4CCCC"),
    (0x7A, "7E81009417A06000000\r7E821140000CCCCCCCC"),
];

/// `payload` as the PCM sends it over ISO-TP: first frame, then consecutive frames, padded with `CC`.
fn iso_tp(payload: &[u8]) -> String {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
    let (first, rest) = payload.split_at_checked(6).unwrap_or((payload, &[]));
    let mut lines = vec![format!("7E810{:02X}{}", payload.len(), hex(first))];
    for (i, chunk) in rest.chunks(7).enumerate() {
        let mut frame = chunk.to_vec();
        frame.resize(7, 0xCC);
        lines.push(format!("7E82{:X}{}", (i + 1) % 16, hex(&frame)));
    }
    lines.join("\r") + "\r\r"
}

/// One multi-PID answer must decode to exactly what the five single-PID answers decode to.
#[test]
fn multi_pid_reply_decodes_like_single_replies() {
    let singles: Vec<_> = SINGLE
        .iter()
        .map(|(_, r)| parse_reply(r).unwrap().remove(0))
        .collect();
    let mut payload = vec![0x41];
    for m in &singles {
        payload.extend_from_slice(&m.payload[1..]);
    }
    let asked: Vec<u8> = SINGLE.iter().map(|(p, _)| *p).collect();
    let multi = parse_reply(&iso_tp(&payload)).unwrap();
    let split = split_mode01(&multi[0], &asked).unwrap();
    assert_eq!(split, singles);

    let mut checked = 0;
    for ch in CHANNELS
        .iter()
        .filter(|ch| matches!(ch.source, Source::Mode01 { pid } if asked.contains(&pid)))
    {
        let one = singles.iter().find_map(|m| decode(ch, m));
        assert_eq!(
            split.iter().find_map(|m| decode(ch, m)),
            one,
            "{}",
            ch.column
        );
        checked += usize::from(one.is_some());
    }
    // RPM, EGR A desired, VGT A commanded, EGT sensor 2, DPF inlet and outlet; the support bytes rule out the rest.
    assert_eq!(checked, 6);

    // A byte missing, or a PID that was not asked, would shift every value after it: the reply is dropped whole.
    let mut short = multi[0].clone();
    short.payload.pop();
    assert_eq!(split_mode01(&short, &asked), None);
    assert_eq!(split_mode01(&multi[0], &asked[..4]), None);
}
