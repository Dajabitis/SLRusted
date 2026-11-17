use mirror_proto::{NetworkReader, unpack};
use sl_game::announcements::{clear_packet, custom_tts_packet, tts_packet, wave_packet};
use sl_game::respawn::Wave;

const FROM_TRANSLATION_BACKGROUND: u8 = 130;
const NTF_ENTRANCE: u8 = 0;
const AWAIT_CONTAIN_SINGLE: u8 = 2;
const THREAT_REMAINS: u8 = 3;
const NTF_MINIWAVE_ENTRANCE: u8 = 28;
const CHAOS_ENTRANCE: u8 = 29;
const CHAOS_MINIWAVE_ENTRANCE: u8 = 30;

fn decode(packet: &[u8]) -> (String, Vec<(u8, Vec<String>)>) {
    let (_, payload) = unpack(packet).expect("valid message");
    let mut reader = NetworkReader::new(payload);
    let content = reader
        .read_string()
        .expect("CASSIE content")
        .expect("non-null content");
    assert_eq!(
        reader.read_u8().expect("subtitle mode"),
        FROM_TRANSLATION_BACKGROUND
    );
    let count = usize::from(reader.read_u8().expect("subtitle count"));
    let mut parts = Vec::with_capacity(count);
    for _ in 0..count {
        let data_count = reader.read_u8().expect("subtitle data count");
        let mut data = Vec::with_capacity(usize::from(data_count));
        for _ in 0..data_count {
            data.push(
                reader
                    .read_string()
                    .expect("subtitle value")
                    .expect("non-null subtitle value"),
            );
        }
        parts.push((reader.read_u8().expect("subtitle type"), data));
    }
    assert_eq!(reader.remaining(), 0);
    (content, parts)
}

#[test]
fn primary_ntf_uses_translated_callsign_and_scp_subtitle() {
    let (content, parts) = decode(&wave_packet(Wave::Ntf, Some("ALPHA-03"), 1, 6));
    assert_eq!(
        content,
        "MTFUNIT EPSILON 11 DESIGNATED NATO_A 03 HASENTERED ALLREMAINING AWAITINGRECONTAINMENT 1 SCPSUBJECT"
    );
    assert_eq!(
        parts,
        [
            (NTF_ENTRANCE, vec!["ALPHA-03".to_owned()]),
            (AWAIT_CONTAIN_SINGLE, vec![])
        ]
    );
}

#[test]
fn mini_ntf_and_chaos_announcements_match_native_lines_and_parts() {
    let (content, parts) = decode(&wave_packet(Wave::NtfMini, None, 0, 4));
    assert_eq!(content, "NINETAILEDFOXBACKUPUNIT HASENTERED NOSCPSLEFT");
    assert_eq!(
        parts,
        [(NTF_MINIWAVE_ENTRANCE, vec![]), (THREAT_REMAINS, vec![])]
    );

    let (content, parts) = decode(&wave_packet(Wave::Chaos, None, 2, 7));
    assert_eq!(
        content,
        "ATTENTIONALLPERSONNEL . DETECTED 7 CHAOSINSURGENCY FORCES AT GATE A . LETHALFORCEAUTHORIZED"
    );
    assert_eq!(parts, [(CHAOS_ENTRANCE, vec!["7".to_owned()])]);

    let (content, parts) = decode(&wave_packet(Wave::ChaosMini, None, 2, 3));
    assert_eq!(
        content,
        "ACQUIRED 3 ADDITIONAL HOSTILEFORCES AT GATE A . DEFENSEMODULEUPDATED"
    );
    assert_eq!(parts, [(CHAOS_MINIWAVE_ENTRANCE, vec!["3".to_owned()])]);
}

#[test]
fn announcement_commands_carry_their_subtitle_mode() {
    let packet = tts_packet("HELLO ", true, true);
    let (_, payload) = unpack(&packet).expect("valid message");
    let mut reader = NetworkReader::new(payload);
    assert_eq!(reader.read_string().unwrap().as_deref(), Some("HELLO "));
    assert_eq!(reader.read_u8().unwrap(), 128);
    assert_eq!(reader.remaining(), 0);

    let packet = tts_packet("HELLO ", false, false);
    let (_, payload) = unpack(&packet).expect("valid message");
    let mut reader = NetworkReader::new(payload);
    assert_eq!(reader.read_string().unwrap().as_deref(), Some("HELLO "));
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.remaining(), 0);

    let packet = custom_tts_packet("BYE ", "GOODBYE ", false);
    let (_, payload) = unpack(&packet).expect("valid message");
    let mut reader = NetworkReader::new(payload);
    assert_eq!(reader.read_string().unwrap().as_deref(), Some("BYE "));
    assert_eq!(reader.read_u8().unwrap(), 2);
    assert_eq!(reader.read_string().unwrap().as_deref(), Some("GOODBYE "));
    assert_eq!(reader.remaining(), 0);

    let packet = clear_packet();
    let (_, payload) = unpack(&packet).expect("valid message");
    let mut reader = NetworkReader::new(payload);
    assert_eq!(reader.read_string().unwrap().as_deref(), Some(""));
    assert_eq!(reader.read_u8().unwrap(), 2);
    assert_eq!(reader.read_string().unwrap().as_deref(), Some(""));
    assert_eq!(reader.remaining(), 0);
}
