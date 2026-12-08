use super::{KeyboardLayout, Script};

/// US QWERTY, with base and Shift layers.
pub const US_QWERTY: KeyboardLayout<'static> = KeyboardLayout {
    base: concat!(
        "`1234567890-=",
        "qwertyuiop[]\\",
        "asdfghjkl;'",
        "zxcvbnm,./"
    ),
    shift: concat!(
        "~!@#$%^&*()_+",
        "QWERTYUIOP{}|",
        "ASDFGHJKL:\"",
        "ZXCVBNM<>?"
    ),
    script: Script::Latin,
};

/// Russian ЙЦУКЕН as used by Windows and Linux XKB.
pub const RUSSIAN: KeyboardLayout<'static> = KeyboardLayout {
    base: concat!(
        "ё1234567890-=",
        "йцукенгшщзхъ\\",
        "фывапролджэ",
        "ячсмитьбю."
    ),
    shift: concat!(
        "Ё!\"№;%:?*()_+",
        "ЙЦУКЕНГШЩЗХЪ/",
        "ФЫВАПРОЛДЖЭ",
        "ЯЧСМИТЬБЮ,"
    ),
    script: Script::Cyrillic,
};

/// Kazakh Cyrillic as used by Windows and Linux XKB.
pub const KAZAKH: KeyboardLayout<'static> = KeyboardLayout {
    base: concat!(
        "(\"әіңғ,.үұқөһ",
        "йцукенгшщзхъ\\",
        "фывапролджэ",
        "ячсмитьбю№"
    ),
    shift: concat!(
        ")!ӘІҢҒ;:ҮҰҚӨҺ",
        "ЙЦУКЕНГШЩЗХЪ/",
        "ФЫВАПРОЛДЖЭ",
        "ЯЧСМИТЬБЮ?"
    ),
    script: Script::Cyrillic,
};

/// macOS Russian, with the plain Russian punctuation arrangement.
pub const RUSSIAN_MAC: KeyboardLayout<'static> = KeyboardLayout {
    base: concat!(
        "]1234567890-=",
        "йцукенгшщзхъё",
        "фывапролджэ",
        "ячсмитьбю/"
    ),
    shift: concat!(
        "[!\"№%:,.;()_+",
        "ЙЦУКЕНГШЩЗХЪЁ",
        "ФЫВАПРОЛДЖЭ",
        "ЯЧСМИТЬБЮ?"
    ),
    script: Script::Cyrillic,
};

/// macOS Kazakh Cyrillic, using ISO punctuation positions for the key left of 1.
pub const KAZAKH_MAC: KeyboardLayout<'static> = KeyboardLayout {
    base: concat!(
        "]“әіңғ,.үұқөһ",
        "йцукенгшщзхъё",
        "фывапролджэ",
        "ячсмитьбю/"
    ),
    shift: concat!(
        "[!ӘІҢҒ;:ҮҰҚӨҺ",
        "ЙЦУКЕНГШЩЗХЪЁ",
        "ФЫВАПРОЛДЖЭ",
        "ЯЧСМИТЬБЮ?"
    ),
    script: Script::Cyrillic,
};
