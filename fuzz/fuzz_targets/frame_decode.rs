#![no_main]
//! Control frame decoder: length check, then body decode, then re-encode.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() >= 4 {
        let _ = zenfy_proto::frame_len([data[0], data[1], data[2], data[3]]);
    }
    if let Ok(Some(msg)) = zenfy_proto::decode_body(data) {
        // Anything we accept must re-encode and decode to the same message.
        let bytes = zenfy_proto::encode(&msg).expect("accepted message re-encodes");
        let again = zenfy_proto::decode_body(&bytes[4..]).expect("re-decodes").expect("known");
        assert_eq!(again, msg);
    }
});
