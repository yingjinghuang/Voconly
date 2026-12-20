// Physical macOS virtual key codes. No text conversion, keyboard layout or character capture.
pub(crate) fn key(code: i64) -> &'static str {
    match code {
        0 => "KeyA",
        1 => "KeyS",
        2 => "KeyD",
        3 => "KeyF",
        4 => "KeyH",
        5 => "KeyG",
        6 => "KeyZ",
        7 => "KeyX",
        8 => "KeyC",
        9 => "KeyV",
        11 => "KeyB",
        12 => "KeyQ",
        13 => "KeyW",
        14 => "KeyE",
        15 => "KeyR",
        16 => "KeyY",
        17 => "KeyT",
        18 => "Digit1",
        19 => "Digit2",
        20 => "Digit3",
        21 => "Digit4",
        22 => "Digit6",
        23 => "Digit5",
        24 => "Equal",
        25 => "Digit9",
        26 => "Digit7",
        27 => "Minus",
        28 => "Digit8",
        29 => "Digit0",
        30 => "BracketRight",
        31 => "KeyO",
        32 => "KeyU",
        33 => "BracketLeft",
        34 => "KeyI",
        35 => "KeyP",
        36 => "Enter",
        37 => "KeyL",
        38 => "KeyJ",
        39 => "Quote",
        40 => "KeyK",
        41 => "Semicolon",
        42 => "Backslash",
        43 => "Comma",
        44 => "Slash",
        45 => "KeyN",
        46 => "KeyM",
        47 => "Period",
        48 => "Tab",
        49 => "Space",
        50 => "Backquote",
        51 => "Backspace",
        53 => "Escape",
        54 => "RightCmd",
        55 => "LeftCmd",
        56 => "LeftShift",
        58 => "LeftOption",
        59 => "LeftCtrl",
        60 => "RightShift",
        61 => "RightOption",
        62 => "RightCtrl",
        63 => "Fn",
        122 => "F1",
        120 => "F2",
        99 => "F3",
        118 => "F4",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        100 => "F8",
        101 => "F9",
        109 => "F10",
        103 => "F11",
        111 => "F12",
        115 => "Home",
        116 => "PageUp",
        117 => "Delete",
        119 => "End",
        121 => "PageDown",
        123 => "ArrowLeft",
        124 => "ArrowRight",
        125 => "ArrowDown",
        126 => "ArrowUp",
        _ => "Other",
    }
}

// NX_DEVICE* flags distinguish the two sides even when both are held.
pub(crate) fn modifier_down(code: i64, flags: u64) -> Option<bool> {
    let mask = match code {
        56 => 0x02,
        60 => 0x04,
        59 => 0x01,
        62 => 0x2000,
        58 => 0x20,
        61 => 0x40,
        55 => 0x08,
        54 => 0x10,
        63 => 0x800000,
        _ => return None,
    };
    Some(flags & mask != 0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_sides_and_releases() {
        for code in [54, 55, 56, 58, 59, 60, 61, 62, 63] {
            assert_eq!(modifier_down(code, 0), Some(false));
            assert_eq!(modifier_down(code, !0), Some(true));
        }
        assert_eq!(modifier_down(61, 0x20), Some(false));
        assert_eq!(modifier_down(58, 0x20), Some(true));
        assert_eq!(modifier_down(61, 0x40), Some(true));
        assert_eq!(modifier_down(57, 0), None);
    }
    #[test]
    fn every_letter_and_digit_has_a_distinct_physical_key() {
        for c in 'A'..='Z' {
            assert_eq!((0..127).filter(|n| key(*n) == format!("Key{c}")).count(), 1);
        }
        for c in 0..10 {
            assert_eq!(
                (0..127).filter(|n| key(*n) == format!("Digit{c}")).count(),
                1
            );
        }
        assert_eq!(
            [61, 56, 53, 44, 54].map(key),
            ["RightOption", "LeftShift", "Escape", "Slash", "RightCmd"]
        );
    }
}
