// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! 256 words, one for each value of a byte, to read a fingerprint aloud.
//!
//! The list never changes: people compare what two programs show.

/// The words, in alphabetical order.
pub const WORDS: [&str; 256] = [
    "able", "acid", "actor", "agent", "alarm", "album", "amber", "angel", "apple", "april", "apron",
    "arch", "arrow", "atlas", "attic", "autumn", "baker", "bamboo", "banana", "barn", "basil",
    "basket", "beach", "beaver", "berry", "bird", "bishop", "blanket", "blossom", "boat", "border",
    "bottle", "branch", "bread", "brick", "bridge", "bronze", "brook", "brush", "bucket", "butter",
    "button", "cabin", "cactus", "camel", "camera", "canal", "candle", "canyon", "carbon", "carpet",
    "castle", "cello", "cement", "cherry", "chess", "chimney", "cider", "cinema", "circus", "clock",
    "cloud", "clover", "coast", "cobra", "coffee", "comet", "copper", "coral", "corner", "cotton",
    "cousin", "cradle", "crater", "cricket", "crown", "crystal", "curtain", "daisy", "dancer",
    "desert", "diamond", "doctor", "dolphin", "donkey", "dragon", "drum", "duck", "eagle", "earth",
    "echo", "elbow", "engine", "evening", "fabric", "falcon", "farmer", "feather", "fence", "ferry",
    "fiddle", "finger", "fire", "flute", "forest", "fossil", "fountain", "fox", "frost", "galaxy",
    "garden", "garlic", "ginger", "giraffe", "glacier", "glove", "goose", "gorilla", "granite",
    "grape", "guitar", "hammer", "harbor", "harvest", "helmet", "hermit", "hockey", "honey",
    "horizon", "hotel", "hunter", "iceberg", "igloo", "indigo", "iron", "island", "ivory", "jacket",
    "jaguar", "jasmine", "jelly", "jewel", "jungle", "kettle", "kingdom", "kitchen", "ladder",
    "lagoon", "lantern", "lava", "lemon", "leopard", "letter", "lion", "lizard", "lobster", "lotus",
    "lunar", "magnet", "mango", "maple", "marble", "market", "meadow", "melon", "mirror", "monkey",
    "morning", "motor", "mountain", "museum", "mustard", "napkin", "needle", "nickel", "north",
    "nutmeg", "oasis", "ocean", "olive", "onion", "opera", "orange", "orchid", "otter", "oxygen",
    "oyster", "paddle", "palace", "panda", "paper", "parrot", "pasta", "peach", "pebble", "pencil",
    "pepper", "piano", "pigeon", "pillow", "pilot", "pirate", "planet", "plum", "pocket", "poet",
    "pony", "potato", "prairie", "puzzle", "pyramid", "quartz", "rabbit", "raven", "ribbon",
    "river", "robin", "rocket", "ruby", "saddle", "salmon", "sandal", "saturn", "scarf", "shadow",
    "silver", "spider", "spoon", "squirrel", "summer", "sunset", "swan", "table", "tango", "temple",
    "thunder", "tiger", "timber", "tomato", "tower", "tractor", "trumpet", "tulip", "tunnel",
    "turtle", "umbrella", "valley", "velvet", "violin", "volcano", "walnut", "willow", "window",
    "winter", "yellow", "zebra",
];

/// The words of some bytes, joined by spaces.
pub fn spoken(bytes: &[u8]) -> String {
    let words: Vec<&str> = bytes
        .iter()
        .map(|&byte| WORDS[usize::from(byte)])
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_is_there_once_and_easy_to_say() {
        assert!(WORDS.is_sorted_by(|one, next| one < next));
        for word in WORDS {
            assert!((3..=8).contains(&word.len()), "{word}");
            assert!(word.bytes().all(|byte| byte.is_ascii_lowercase()), "{word}");
        }
    }

    #[test]
    fn a_byte_is_one_word() {
        assert_eq!(spoken(&[]), "");
        assert_eq!(spoken(&[0, 255]), format!("{} {}", WORDS[0], WORDS[255]));
    }
}
