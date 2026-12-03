//! Linux evdev keycode table and name/number parser.

pub const KEY_MAX: usize = 767;

struct KeyEntry {
    name: &'static str,
    code: u16,
}

const KEY_TABLE: &[KeyEntry] = &[
    KeyEntry { name: "ESC", code: 1 },
    KeyEntry { name: "1", code: 2 },
    KeyEntry { name: "2", code: 3 },
    KeyEntry { name: "3", code: 4 },
    KeyEntry { name: "4", code: 5 },
    KeyEntry { name: "5", code: 6 },
    KeyEntry { name: "6", code: 7 },
    KeyEntry { name: "7", code: 8 },
    KeyEntry { name: "8", code: 9 },
    KeyEntry { name: "9", code: 10 },
    KeyEntry { name: "0", code: 11 },
    KeyEntry { name: "MINUS", code: 12 },
    KeyEntry { name: "EQUAL", code: 13 },
    KeyEntry { name: "BACKSPACE", code: 14 },
    KeyEntry { name: "TAB", code: 15 },
    KeyEntry { name: "Q", code: 16 },
    KeyEntry { name: "W", code: 17 },
    KeyEntry { name: "E", code: 18 },
    KeyEntry { name: "R", code: 19 },
    KeyEntry { name: "T", code: 20 },
    KeyEntry { name: "Y", code: 21 },
    KeyEntry { name: "U", code: 22 },
    KeyEntry { name: "I", code: 23 },
    KeyEntry { name: "O", code: 24 },
    KeyEntry { name: "P", code: 25 },
    KeyEntry { name: "LEFTBRACE", code: 26 },
    KeyEntry { name: "RIGHTBRACE", code: 27 },
    KeyEntry { name: "ENTER", code: 28 },
    KeyEntry { name: "LEFTCTRL", code: 29 },
    KeyEntry { name: "A", code: 30 },
    KeyEntry { name: "S", code: 31 },
    KeyEntry { name: "D", code: 32 },
    KeyEntry { name: "F", code: 33 },
    KeyEntry { name: "G", code: 34 },
    KeyEntry { name: "H", code: 35 },
    KeyEntry { name: "J", code: 36 },
    KeyEntry { name: "K", code: 37 },
    KeyEntry { name: "L", code: 38 },
    KeyEntry { name: "SEMICOLON", code: 39 },
    KeyEntry { name: "APOSTROPHE", code: 40 },
    KeyEntry { name: "GRAVE", code: 41 },
    KeyEntry { name: "LEFTSHIFT", code: 42 },
    KeyEntry { name: "BACKSLASH", code: 43 },
    KeyEntry { name: "Z", code: 44 },
    KeyEntry { name: "X", code: 45 },
    KeyEntry { name: "C", code: 46 },
    KeyEntry { name: "V", code: 47 },
    KeyEntry { name: "B", code: 48 },
    KeyEntry { name: "N", code: 49 },
    KeyEntry { name: "M", code: 50 },
    KeyEntry { name: "COMMA", code: 51 },
    KeyEntry { name: "DOT", code: 52 },
    KeyEntry { name: "SLASH", code: 53 },
    KeyEntry { name: "RIGHTSHIFT", code: 54 },
    KeyEntry { name: "KPASTERISK", code: 55 },
    KeyEntry { name: "LEFTALT", code: 56 },
    KeyEntry { name: "SPACE", code: 57 },
    KeyEntry { name: "CAPSLOCK", code: 58 },
    KeyEntry { name: "F1", code: 59 },
    KeyEntry { name: "F2", code: 60 },
    KeyEntry { name: "F3", code: 61 },
    KeyEntry { name: "F4", code: 62 },
    KeyEntry { name: "F5", code: 63 },
    KeyEntry { name: "F6", code: 64 },
    KeyEntry { name: "F7", code: 65 },
    KeyEntry { name: "F8", code: 66 },
    KeyEntry { name: "F9", code: 67 },
    KeyEntry { name: "F10", code: 68 },
    KeyEntry { name: "NUMLOCK", code: 69 },
    KeyEntry { name: "SCROLLLOCK", code: 70 },
    KeyEntry { name: "KP7", code: 71 },
    KeyEntry { name: "KP8", code: 72 },
    KeyEntry { name: "KP9", code: 73 },
    KeyEntry { name: "KPMINUS", code: 74 },
    KeyEntry { name: "KP4", code: 75 },
    KeyEntry { name: "KP5", code: 76 },
    KeyEntry { name: "KP6", code: 77 },
    KeyEntry { name: "KPPLUS", code: 78 },
    KeyEntry { name: "KP1", code: 79 },
    KeyEntry { name: "KP2", code: 80 },
    KeyEntry { name: "KP3", code: 81 },
    KeyEntry { name: "KP0", code: 82 },
    KeyEntry { name: "KPDOT", code: 83 },
    KeyEntry { name: "F11", code: 87 },
    KeyEntry { name: "F12", code: 88 },
    KeyEntry { name: "KPENTER", code: 96 },
    KeyEntry { name: "RIGHTCTRL", code: 97 },
    KeyEntry { name: "KPSLASH", code: 98 },
    KeyEntry { name: "SYSRQ", code: 99 },
    KeyEntry { name: "RIGHTALT", code: 100 },
    KeyEntry { name: "HOME", code: 102 },
    KeyEntry { name: "UP", code: 103 },
    KeyEntry { name: "PAGEUP", code: 104 },
    KeyEntry { name: "LEFT", code: 105 },
    KeyEntry { name: "RIGHT", code: 106 },
    KeyEntry { name: "END", code: 107 },
    KeyEntry { name: "DOWN", code: 108 },
    KeyEntry { name: "PAGEDOWN", code: 109 },
    KeyEntry { name: "INSERT", code: 110 },
    KeyEntry { name: "DELETE", code: 111 },
    KeyEntry { name: "MUTE", code: 113 },
    KeyEntry { name: "VOLUMEDOWN", code: 114 },
    KeyEntry { name: "VOLUMEUP", code: 115 },
    KeyEntry { name: "POWER", code: 116 },
    KeyEntry { name: "PAUSE", code: 119 },
    KeyEntry { name: "HANGEUL", code: 122 },
    KeyEntry { name: "HANJA", code: 123 },
    KeyEntry { name: "LEFTMETA", code: 125 },
    KeyEntry { name: "RIGHTMETA", code: 126 },
    KeyEntry { name: "COMPOSE", code: 127 },
    KeyEntry { name: "STOP", code: 128 },
    KeyEntry { name: "PROPS", code: 130 },
    KeyEntry { name: "UNDO", code: 131 },
    KeyEntry { name: "COPY", code: 133 },
    KeyEntry { name: "OPEN", code: 134 },
    KeyEntry { name: "PASTE", code: 135 },
    KeyEntry { name: "FIND", code: 136 },
    KeyEntry { name: "CUT", code: 137 },
    KeyEntry { name: "HELP", code: 138 },
    KeyEntry { name: "MENU", code: 139 },
    KeyEntry { name: "SLEEP", code: 142 },
    KeyEntry { name: "BACK", code: 158 },
    KeyEntry { name: "FORWARD", code: 159 },
    KeyEntry { name: "NEXTSONG", code: 163 },
    KeyEntry { name: "PLAYPAUSE", code: 164 },
    KeyEntry { name: "PREVIOUSSONG", code: 165 },
    KeyEntry { name: "HOMEPAGE", code: 172 },
    KeyEntry { name: "REFRESH", code: 173 },
    KeyEntry { name: "SEARCH", code: 217 },
    KeyEntry { name: "BRIGHTNESSDOWN", code: 224 },
    KeyEntry { name: "BRIGHTNESSUP", code: 225 },
    KeyEntry { name: "LANGUAGE", code: 368 },
    KeyEntry { name: "FN", code: 464 },
];

const ALIASES: &[KeyEntry] = &[
    KeyEntry { name: "ESCAPE", code: 1 },
    KeyEntry { name: "BS", code: 14 },
    KeyEntry { name: "RET", code: 28 },
    KeyEntry { name: "RETURN", code: 28 },
    KeyEntry { name: "SPC", code: 57 },
    KeyEntry { name: "CAPS", code: 58 },
    KeyEntry { name: "LCTRL", code: 29 },
    KeyEntry { name: "RCTRL", code: 97 },
    KeyEntry { name: "LSHIFT", code: 42 },
    KeyEntry { name: "RSHIFT", code: 54 },
    KeyEntry { name: "LALT", code: 56 },
    KeyEntry { name: "RALT", code: 100 },
    KeyEntry { name: "LMETA", code: 125 },
    KeyEntry { name: "RMETA", code: 126 },
    KeyEntry { name: "LSUPER", code: 125 },
    KeyEntry { name: "RSUPER", code: 126 },
    KeyEntry { name: "LANG", code: 122 },
    KeyEntry { name: "HANGUEL", code: 122 },
    KeyEntry { name: "KANA", code: 122 },
    KeyEntry { name: "EISU", code: 123 },
    KeyEntry { name: "DEL", code: 111 },
    KeyEntry { name: "PGUP", code: 104 },
    KeyEntry { name: "PGDN", code: 109 },
    KeyEntry { name: "INS", code: 110 },
];

/// Parses a Linux key name (with or without `KEY_` prefix) or numeric scancode (`0..=767`).
pub fn parse_keycode(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        let code = u16::from_str_radix(hex, 16).ok()?;
        return (usize::from(code) <= KEY_MAX).then_some(code);
    }

    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let code = trimmed.parse::<u16>().ok()?;
        return (usize::from(code) <= KEY_MAX).then_some(code);
    }

    let upper = trimmed.to_ascii_uppercase();
    let norm = upper.strip_prefix("KEY_").unwrap_or(&upper);

    for entry in KEY_TABLE.iter().chain(ALIASES.iter()) {
        if entry.name == norm {
            return Some(entry.code);
        }
    }
    None
}

/// Formats a Linux keycode as `KEY_<NAME>` or `KEY_<NUM>` when unnamed.
pub fn keycode_name(code: u16) -> String {
    for entry in KEY_TABLE {
        if entry.code == code {
            return format!("KEY_{}", entry.name);
        }
    }
    format!("KEY_{code}")
}
