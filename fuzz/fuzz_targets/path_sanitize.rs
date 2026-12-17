#![no_main]
//! Receiver path sanitization: accepted paths must only yield safe components.
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(s) = std::str::from_utf8(data) else { return };
    if let Ok(parts) = zenfy_proto::path::sanitize(s) {
        for p in parts {
            assert!(!p.is_empty() && p != "." && p != "..");
            assert!(!p.contains(['/', '\\', ':', '\0']));
            assert!(p.len() <= zenfy_proto::MAX_COMPONENT_LEN);
        }
    }
});
