//! Key and mouse button codes of [`Key`](crate::Key)s and binds: SDL's, as in Minecraft since
//! 26.3. A key's code is its scancode, so it names a place on the keyboard and does not
//! depend on the layout.

use crate::InputDevice;

macro_rules! keys {
    ($($constant:ident = $code:literal, $name:literal;)*) => {
        $(
            #[doc = concat!("The key ", $name, ".")]
            pub const $constant: i32 = $code;
        )*

        const fn key_name(code: i32) -> Option<&'static str> {
            Some(match code {
                $($code => $name,)*
                _ => return None,
            })
        }

        fn key_code(name: &str) -> Option<i32> {
            Some(match name {
                $($name => $code,)*
                _ => return None,
            })
        }
    };
}

keys! {
    A = 4, "A";
    B = 5, "B";
    C = 6, "C";
    D = 7, "D";
    E = 8, "E";
    F = 9, "F";
    G = 10, "G";
    H = 11, "H";
    I = 12, "I";
    J = 13, "J";
    K = 14, "K";
    L = 15, "L";
    M = 16, "M";
    N = 17, "N";
    O = 18, "O";
    P = 19, "P";
    Q = 20, "Q";
    R = 21, "R";
    S = 22, "S";
    T = 23, "T";
    U = 24, "U";
    V = 25, "V";
    W = 26, "W";
    X = 27, "X";
    Y = 28, "Y";
    Z = 29, "Z";
    DIGIT_1 = 30, "1";
    DIGIT_2 = 31, "2";
    DIGIT_3 = 32, "3";
    DIGIT_4 = 33, "4";
    DIGIT_5 = 34, "5";
    DIGIT_6 = 35, "6";
    DIGIT_7 = 36, "7";
    DIGIT_8 = 37, "8";
    DIGIT_9 = 38, "9";
    DIGIT_0 = 39, "0";
    ENTER = 40, "Enter";
    ESCAPE = 41, "Escape";
    BACKSPACE = 42, "Backspace";
    TAB = 43, "Tab";
    SPACE = 44, "Space";
    MINUS = 45, "-";
    EQUALS = 46, "=";
    LEFT_BRACKET = 47, "[";
    RIGHT_BRACKET = 48, "]";
    BACKSLASH = 49, "\\";
    SEMICOLON = 51, ";";
    APOSTROPHE = 52, "'";
    GRAVE = 53, "`";
    COMMA = 54, ",";
    PERIOD = 55, ".";
    SLASH = 56, "/";
    CAPS_LOCK = 57, "Caps Lock";
    F1 = 58, "F1";
    F2 = 59, "F2";
    F3 = 60, "F3";
    F4 = 61, "F4";
    F5 = 62, "F5";
    F6 = 63, "F6";
    F7 = 64, "F7";
    F8 = 65, "F8";
    F9 = 66, "F9";
    F10 = 67, "F10";
    F11 = 68, "F11";
    F12 = 69, "F12";
    PRINT_SCREEN = 70, "Print Screen";
    SCROLL_LOCK = 71, "Scroll Lock";
    PAUSE = 72, "Pause";
    INSERT = 73, "Insert";
    HOME = 74, "Home";
    PAGE_UP = 75, "Page Up";
    DELETE = 76, "Delete";
    END = 77, "End";
    PAGE_DOWN = 78, "Page Down";
    RIGHT = 79, "Right";
    LEFT = 80, "Left";
    DOWN = 81, "Down";
    UP = 82, "Up";
    NUM_LOCK = 83, "Num Lock";
    KEYPAD_DIVIDE = 84, "Num /";
    KEYPAD_MULTIPLY = 85, "Num *";
    KEYPAD_MINUS = 86, "Num -";
    KEYPAD_PLUS = 87, "Num +";
    KEYPAD_ENTER = 88, "Num Enter";
    KEYPAD_1 = 89, "Num 1";
    KEYPAD_2 = 90, "Num 2";
    KEYPAD_3 = 91, "Num 3";
    KEYPAD_4 = 92, "Num 4";
    KEYPAD_5 = 93, "Num 5";
    KEYPAD_6 = 94, "Num 6";
    KEYPAD_7 = 95, "Num 7";
    KEYPAD_8 = 96, "Num 8";
    KEYPAD_9 = 97, "Num 9";
    KEYPAD_0 = 98, "Num 0";
    KEYPAD_PERIOD = 99, "Num .";
    NON_US_BACKSLASH = 100, "<";
    MENU = 101, "Menu";
    LEFT_CONTROL = 224, "Left Ctrl";
    LEFT_SHIFT = 225, "Left Shift";
    LEFT_ALT = 226, "Left Alt";
    LEFT_SUPER = 227, "Left Super";
    RIGHT_CONTROL = 228, "Right Ctrl";
    RIGHT_SHIFT = 229, "Right Shift";
    RIGHT_ALT = 230, "Right Alt";
    RIGHT_SUPER = 231, "Right Super";
}

pub const MOUSE_LEFT: i32 = 1;
pub const MOUSE_MIDDLE: i32 = 2;
pub const MOUSE_RIGHT: i32 = 3;

/// What to call a key or button in a GUI.
///
/// ```
/// use configuration::{InputDevice, keys};
///
/// assert_eq!(keys::name(InputDevice::Keyboard, keys::RIGHT_SHIFT), "Right Shift");
/// assert_eq!(keys::name(InputDevice::Mouse, 4), "Mouse 4");
/// ```
pub fn name(device: InputDevice, code: i32) -> String {
    match device {
        InputDevice::Keyboard => {
            key_name(code).map_or_else(|| format!("Key {code}"), ToOwned::to_owned)
        }
        InputDevice::Mouse => match code {
            MOUSE_LEFT => "Left Mouse".to_owned(),
            MOUSE_MIDDLE => "Middle Mouse".to_owned(),
            MOUSE_RIGHT => "Right Mouse".to_owned(),
            _ => format!("Mouse {code}"),
        },
    }
}

/// The key or button that [`name`] gives this name.
pub(crate) fn parse(name: &str) -> Option<(InputDevice, i32)> {
    let keyboard = |code| (InputDevice::Keyboard, code);
    let mouse = |code| (InputDevice::Mouse, code);
    let numbered = |prefix: &str| name.strip_prefix(prefix)?.parse().ok();
    match name {
        "Left Mouse" => Some(mouse(MOUSE_LEFT)),
        "Middle Mouse" => Some(mouse(MOUSE_MIDDLE)),
        "Right Mouse" => Some(mouse(MOUSE_RIGHT)),
        _ => key_code(name)
            .or_else(|| numbered("Key "))
            .map(keyboard)
            .or_else(|| numbered("Mouse ").map(mouse)),
    }
}
