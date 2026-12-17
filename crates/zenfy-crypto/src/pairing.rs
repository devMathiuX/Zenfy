//! First-contact verification code with commit-then-reveal (ADR 0004).

use zenfy_proto::Fingerprint;

const COMMIT_CONTEXT: &str = "zenfy-pair-commit-v1";
const CODE_CONTEXT: &str = "zenfy-pair-code-v1";

/// 64 calm, easily distinguishable emoji for the optional emoji sequence.
const EMOJI: [&str; 64] = [
    "🌿", "🍃", "🌸", "🌊", "🌙", "⭐", "☀️", "🌈", "🍁", "🌵", "🌻", "🌷", "🍄", "🌲", "🪨", "🐚",
    "🐢", "🐟", "🐦", "🦋", "🐝", "🐞", "🦉", "🦊", "🐼", "🐨", "🐸", "🦔", "🐳", "🐙", "🦀", "🐌",
    "🍎", "🍋", "🍇", "🍒", "🍑", "🥝", "🥥", "🍵", "🍯", "🥨", "🧁", "🍪", "🫖", "🎈", "🎐", "🪁",
    "🔔", "🎵", "📚", "✏️", "🧭", "⏳", "🕯️", "🔑", "🧩", "🎨", "🪴", "⛵", "🚲", "🏔️", "🏝️", "🗻",
];

fn material(parts: &[&[u8]]) -> Vec<u8> {
    let mut m = Vec::with_capacity(parts.iter().map(|p| p.len()).sum());
    for p in parts {
        m.extend_from_slice(p);
    }
    m
}

/// The initiator's commitment `BLAKE3-derive-key("zenfy-pair-commit-v1", fA ‖ fB ‖ nA)`.
#[must_use]
pub fn commitment(
    initiator: &Fingerprint,
    responder: &Fingerprint,
    nonce_a: &[u8; 32],
) -> [u8; 32] {
    blake3::derive_key(
        COMMIT_CONTEXT,
        &material(&[&initiator.0, &responder.0, nonce_a]),
    )
}

/// Checks a revealed nonce against a commitment in constant time.
#[must_use]
pub fn verify_commitment(
    initiator: &Fingerprint,
    responder: &Fingerprint,
    nonce_a: &[u8; 32],
    commitment_value: &[u8; 32],
) -> bool {
    let expected = blake3::Hash::from(commitment(initiator, responder, nonce_a));
    expected == blake3::Hash::from(*commitment_value)
}

/// The code both users compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingCode {
    /// Six decimal digits, zero-padded.
    pub digits: String,
    /// Four emoji derived from the same hash.
    pub emoji: [&'static str; 4],
}

/// Derives the pairing code from both fingerprints and both nonces.
#[must_use]
pub fn pairing_code(
    initiator: &Fingerprint,
    responder: &Fingerprint,
    nonce_a: &[u8; 32],
    nonce_b: &[u8; 32],
) -> PairingCode {
    let h = blake3::derive_key(
        CODE_CONTEXT,
        &material(&[&initiator.0, &responder.0, nonce_a, nonce_b]),
    );
    let n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) % 1_000_000;
    let e = u32::from_be_bytes([h[4], h[5], h[6], h[7]]);
    let pick = |shift: u32| EMOJI[((e >> shift) & 0x3f) as usize];
    PairingCode {
        digits: format!("{n:06}"),
        emoji: [pick(0), pick(6), pick(12), pick(18)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const FA: Fingerprint = Fingerprint([0x11; 32]);
    const FB: Fingerprint = Fingerprint([0x22; 32]);

    #[test]
    fn commitment_verifies_only_the_committed_nonce() {
        let c = commitment(&FA, &FB, &[1; 32]);
        assert!(verify_commitment(&FA, &FB, &[1; 32], &c));
        assert!(!verify_commitment(&FA, &FB, &[2; 32], &c));
        assert!(!verify_commitment(&FB, &FA, &[1; 32], &c));
    }

    #[test]
    fn both_sides_compute_the_same_code() {
        let a = pairing_code(&FA, &FB, &[3; 32], &[4; 32]);
        let b = pairing_code(&FA, &FB, &[3; 32], &[4; 32]);
        assert_eq!(a, b);
        assert_eq!(a.digits.len(), 6);
    }

    /// Test vector, pinned so independent implementations can check themselves.
    /// Recorded in docs/PROTOCOL.md §6.2.
    #[test]
    fn test_vector() {
        let code = pairing_code(&FA, &FB, &[0xaa; 32], &[0xbb; 32]);
        let c = commitment(&FA, &FB, &[0xaa; 32]);
        assert_eq!(code.digits, VECTOR_DIGITS);
        assert_eq!(blake3::Hash::from(c).to_hex().as_str(), VECTOR_COMMIT);
    }

    const VECTOR_DIGITS: &str = "314674";
    const VECTOR_COMMIT: &str = "be387ae4b95e2f099e82a8547cf5bdd8559d02b9edfdca88af5cded6e8b4ed0a";

    #[test]
    fn emoji_table_has_no_duplicates() {
        let set: std::collections::HashSet<_> = EMOJI.iter().collect();
        assert_eq!(set.len(), EMOJI.len());
    }

    proptest! {
        #[test]
        fn digits_are_always_six(na in any::<[u8; 32]>(), nb in any::<[u8; 32]>()) {
            let c = pairing_code(&FA, &FB, &na, &nb);
            prop_assert_eq!(c.digits.len(), 6);
            prop_assert!(c.digits.chars().all(|ch| ch.is_ascii_digit()));
        }
    }
}
