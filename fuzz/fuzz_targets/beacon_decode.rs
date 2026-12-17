#![no_main]
//! Multicast beacon parser (untrusted LAN input).
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = zenfy_discovery::beacon::decode(data, 1_800_000_000);
});
