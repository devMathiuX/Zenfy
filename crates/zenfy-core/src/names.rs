//! Calm default device names ("Quiet Maple", "Arce Sereno"), derived from the device ID.

use zenfy_proto::DeviceId;

/// UI language for generated names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    /// English.
    #[default]
    En,
    /// Spanish.
    Es,
}

const ADJ_EN: [&str; 16] = [
    "Quiet", "Still", "Gentle", "Calm", "Soft", "Bright", "Clear", "Silent", "Warm", "Light",
    "Slow", "Mellow", "Easy", "Kind", "Serene", "Steady",
];
const NOUN_EN: [&str; 16] = [
    "Maple", "River", "Stone", "Cedar", "Brook", "Meadow", "Pine", "Cloud", "Lake", "Fern",
    "Willow", "Moss", "Harbor", "Dune", "Reed", "Valley",
];
// Spanish: noun first, adjective agreeing in gender.
const NOUN_ES: [(&str, bool); 16] = [
    ("Arce", false),
    ("Río", false),
    ("Piedra", true),
    ("Cedro", false),
    ("Arroyo", false),
    ("Pradera", true),
    ("Pino", false),
    ("Nube", true),
    ("Lago", false),
    ("Helecho", false),
    ("Sauce", false),
    ("Musgo", false),
    ("Bahía", true),
    ("Duna", true),
    ("Junco", false),
    ("Valle", false),
];
const ADJ_ES: [(&str, &str); 16] = [
    ("Tranquilo", "Tranquila"),
    ("Quieto", "Quieta"),
    ("Suave", "Suave"),
    ("Sereno", "Serena"),
    ("Claro", "Clara"),
    ("Sutil", "Sutil"),
    ("Cálido", "Cálida"),
    ("Lento", "Lenta"),
    ("Leve", "Leve"),
    ("Sosegado", "Sosegada"),
    ("Amable", "Amable"),
    ("Firme", "Firme"),
    ("Callado", "Callada"),
    ("Luminoso", "Luminosa"),
    ("Templado", "Templada"),
    ("Plácido", "Plácida"),
];

/// Deterministic two-word name for a device ID.
#[must_use]
pub fn default_name(id: DeviceId, lang: Lang) -> String {
    let a = usize::from(id.0[0] & 0x0f);
    let n = usize::from(id.0[1] & 0x0f);
    match lang {
        Lang::En => format!("{} {}", ADJ_EN[a], NOUN_EN[n]),
        Lang::Es => {
            let (noun, feminine) = NOUN_ES[n];
            let (m, f) = ADJ_ES[a];
            format!("{noun} {}", if feminine { f } else { m })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_stable_and_localized() {
        let id = DeviceId([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(default_name(id, Lang::En), "Quiet Maple");
        assert_eq!(default_name(id, Lang::Es), "Arce Tranquilo");
        let id = DeviceId([3, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(default_name(id, Lang::Es), "Piedra Serena");
    }
}
