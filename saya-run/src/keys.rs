//! Keys as an app reads them (graphics library plan, checkpoint 3; moved here from Rubirium's
//! session; the additions plan, checkpoint 2, added a key's place and its release): which key it
//! is by its place on the keyboard ([`Code`]), what it prints ([`Key`]), whether it went down or
//! up, and what's held with it ([`Modifiers`]), as one [`KeyEvent`]. Each runner turns its
//! platform's keys into these: winit's in a window, the DOM's `code` and `key` in a page, a USB
//! usage and a character through a C interface.
//!
//! A game reads keys by their place, so W, A, S and D are the same four keys on any layout; a
//! shortcut reads what a key prints, so ⌘Z is the key marked Z wherever it sits.

/// A key that prints something, or one of the few named keys an app on a phone or a page can
/// count on: what the key means, as the keyboard's layout gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printed character, as the keyboard's layout gives it (`' '` for the space bar).
    Character(char),
    Enter,
    Backspace,
    Escape,
}

impl Key {
    /// The key a character stands for, as a shell passes one: carriage return or line feed is
    /// Enter, backspace or delete is Backspace, escape is Escape, anything else is printed.
    pub fn from_char(c: char) -> Self {
        match c {
            '\r' | '\n' => Self::Enter,
            '\u{8}' | '\u{7f}' => Self::Backspace,
            '\u{1b}' => Self::Escape,
            other => Self::Character(other),
        }
    }
}

/// The table every runner reads a key's place by: each [`Code`] under the name the DOM's
/// `KeyboardEvent.code` gives it, and its USB HID usage on the keyboard page (0x07), which iOS's
/// `UIKey.keyCode` and Android's scan codes give. One table, so the three runners can't drift.
macro_rules! codes {
    ($($code:ident = $usage:literal),* $(,)?) => {
        /// A key by its place on the keyboard, whatever its layout prints on it: the key where a
        /// US keyboard has W is [`Code::KeyW`] on a French one too. Named as the DOM's
        /// `KeyboardEvent.code` names them; [`Code::Unidentified`] is a key the table doesn't
        /// know.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Code {
            $($code,)*
        }

        impl Code {
            /// Every code, [`Code::Unidentified`] first.
            pub const ALL: &'static [Code] = &[$(Code::$code,)*];

            /// Its name, as the DOM's `KeyboardEvent.code` gives it (`"KeyW"`, `"ArrowUp"`).
            pub fn name(self) -> &'static str {
                match self {
                    $(Code::$code => stringify!($code),)*
                }
            }

            /// The code the DOM names `name`, or [`Code::Unidentified`] for one the table doesn't
            /// know.
            pub fn from_name(name: &str) -> Code {
                match name {
                    $(stringify!($code) => Code::$code,)*
                    _ => Code::Unidentified,
                }
            }

            /// Its USB HID usage on the keyboard page (0 for [`Code::Unidentified`]).
            pub fn usage(self) -> u32 {
                match self {
                    $(Code::$code => $usage,)*
                }
            }

            /// The code of USB HID usage `usage`, as iOS's `UIKey.keyCode` gives it, or
            /// [`Code::Unidentified`] for one the table doesn't know.
            pub fn from_usage(usage: u32) -> Code {
                match usage {
                    $($usage => Code::$code,)*
                    _ => Code::Unidentified,
                }
            }
        }
    };
}

codes! {
    Unidentified = 0x00,
    KeyA = 0x04, KeyB = 0x05, KeyC = 0x06, KeyD = 0x07, KeyE = 0x08, KeyF = 0x09, KeyG = 0x0A,
    KeyH = 0x0B, KeyI = 0x0C, KeyJ = 0x0D, KeyK = 0x0E, KeyL = 0x0F, KeyM = 0x10, KeyN = 0x11,
    KeyO = 0x12, KeyP = 0x13, KeyQ = 0x14, KeyR = 0x15, KeyS = 0x16, KeyT = 0x17, KeyU = 0x18,
    KeyV = 0x19, KeyW = 0x1A, KeyX = 0x1B, KeyY = 0x1C, KeyZ = 0x1D,
    Digit1 = 0x1E, Digit2 = 0x1F, Digit3 = 0x20, Digit4 = 0x21, Digit5 = 0x22, Digit6 = 0x23,
    Digit7 = 0x24, Digit8 = 0x25, Digit9 = 0x26, Digit0 = 0x27,
    Enter = 0x28, Escape = 0x29, Backspace = 0x2A, Tab = 0x2B, Space = 0x2C,
    Minus = 0x2D, Equal = 0x2E, BracketLeft = 0x2F, BracketRight = 0x30, Backslash = 0x31,
    Semicolon = 0x33, Quote = 0x34, Backquote = 0x35, Comma = 0x36, Period = 0x37, Slash = 0x38,
    CapsLock = 0x39,
    F1 = 0x3A, F2 = 0x3B, F3 = 0x3C, F4 = 0x3D, F5 = 0x3E, F6 = 0x3F, F7 = 0x40, F8 = 0x41,
    F9 = 0x42, F10 = 0x43, F11 = 0x44, F12 = 0x45,
    PrintScreen = 0x46, ScrollLock = 0x47, Pause = 0x48, Insert = 0x49, Home = 0x4A,
    PageUp = 0x4B, Delete = 0x4C, End = 0x4D, PageDown = 0x4E,
    ArrowRight = 0x4F, ArrowLeft = 0x50, ArrowDown = 0x51, ArrowUp = 0x52,
    NumLock = 0x53, NumpadDivide = 0x54, NumpadMultiply = 0x55, NumpadSubtract = 0x56,
    NumpadAdd = 0x57, NumpadEnter = 0x58,
    Numpad1 = 0x59, Numpad2 = 0x5A, Numpad3 = 0x5B, Numpad4 = 0x5C, Numpad5 = 0x5D,
    Numpad6 = 0x5E, Numpad7 = 0x5F, Numpad8 = 0x60, Numpad9 = 0x61, Numpad0 = 0x62,
    NumpadDecimal = 0x63, IntlBackslash = 0x64, ContextMenu = 0x65,
    ControlLeft = 0xE0, ShiftLeft = 0xE1, AltLeft = 0xE2, MetaLeft = 0xE3,
    ControlRight = 0xE4, ShiftRight = 0xE5, AltRight = 0xE6, MetaRight = 0xE7,
}

/// What's held with a key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    /// Control or Command: the shortcut key either way.
    pub command: bool,
    pub alt: bool,
    /// The key is repeating while held.
    pub repeat: bool,
}

impl Modifiers {
    /// The bits a C interface passes, OR-ed together: 1 Shift, 2 Command or Control, 4 Alt,
    /// 8 repeating. Bits it doesn't know are ignored.
    pub fn from_bits(bits: u32) -> Self {
        Self {
            shift: bits & 1 != 0,
            command: bits & 2 != 0,
            alt: bits & 4 != 0,
            repeat: bits & 8 != 0,
        }
    }
}

/// A key went down or came up: which key by its place, what it prints, and what's held.
///
/// An app reads it as its use needs. A game asks which keys are held by their place
/// ([`KeyEvent::code`], on a press and on its release); a shortcut asks what a press prints
/// ([`KeyEvent::pressed`]). Runners send a key's release once, after its press: a key held when
/// the app loses the keyboard (another window in front, the page hidden, the app sent away) is
/// released then, with no print.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// Which key, by its place on the keyboard.
    pub code: Code,
    /// What it prints, if anything the app is told of ([`Key`]): none for an arrow, Shift alone
    /// or a function key, and none on a release the runner sent for a key held as the keyboard
    /// went elsewhere.
    pub key: Option<Key>,
    /// Whether it went down (true) or came up.
    pub down: bool,
    /// What's held with it, and whether it's a held key's repeat.
    pub modifiers: Modifiers,
}

impl KeyEvent {
    /// `code` pressed, printing `key`, with `modifiers` held.
    pub fn press(code: Code, key: Option<Key>, modifiers: Modifiers) -> Self {
        Self {
            code,
            key,
            down: true,
            modifiers,
        }
    }

    /// `code` released, nothing printed and nothing held.
    pub fn release(code: Code) -> Self {
        Self {
            code,
            key: None,
            down: false,
            modifiers: Modifiers::default(),
        }
    }

    /// What a press prints, for a shortcut: none on a release, or for a key that prints nothing.
    pub fn pressed(&self) -> Option<Key> {
        if self.down { self.key } else { None }
    }

    /// Whether there's anything to tell an app: a key the table knows, or one that prints.
    pub fn known(&self) -> bool {
        self.code != Code::Unidentified || self.key.is_some()
    }
}

/// The keys an app was told went down and not yet up, by their place, as its runner keeps them:
/// a release reaches the app once, after its press, and every held key is released when the app
/// loses the keyboard ([`crate::Driver::release_keys`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeldKeys {
    codes: Vec<Code>,
}

impl HeldKeys {
    /// Notes `event`, and says whether to pass it on: not a key the table doesn't know that
    /// prints nothing, and not a release of a key the app wasn't told went down (pressed before
    /// it started, or before a lost device started it again). A key the table doesn't know but
    /// that prints is passed, unkept.
    pub fn pass(&mut self, event: &KeyEvent) -> bool {
        if !event.known() {
            return false;
        }
        if event.code == Code::Unidentified {
            return true;
        }
        let at = self.codes.iter().position(|&c| c == event.code);
        match (event.down, at) {
            (true, None) => self.codes.push(event.code),
            (false, Some(at)) => {
                self.codes.swap_remove(at);
            }
            (false, None) => return false,
            (true, Some(_)) => {}
        }
        true
    }

    /// Every key held, emptied: what to release.
    pub fn take(&mut self) -> Vec<Code> {
        std::mem::take(&mut self.codes)
    }

    /// The keys held now.
    pub fn codes(&self) -> &[Code] {
        &self.codes
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn reads_a_shells_characters() {
        assert_eq!(Key::from_char('\r'), Key::Enter);
        assert_eq!(Key::from_char('\n'), Key::Enter);
        assert_eq!(Key::from_char('\u{7f}'), Key::Backspace);
        assert_eq!(Key::from_char('\u{8}'), Key::Backspace);
        assert_eq!(Key::from_char('\u{1b}'), Key::Escape);
        assert_eq!(Key::from_char('u'), Key::Character('u'));
    }

    #[test]
    fn reads_a_c_interfaces_bits() {
        assert_eq!(Modifiers::from_bits(0), Modifiers::default());
        let all = Modifiers::from_bits(1 | 2 | 4 | 8 | 16);
        assert!(all.shift && all.command && all.alt && all.repeat);
        assert_eq!(
            Modifiers::from_bits(2),
            Modifiers {
                command: true,
                ..Modifiers::default()
            }
        );
    }

    #[test]
    fn every_code_has_one_name_and_one_usage_both_ways() {
        let names: HashSet<_> = Code::ALL.iter().map(|code| code.name()).collect();
        let usages: HashSet<_> = Code::ALL.iter().map(|code| code.usage()).collect();
        assert_eq!(names.len(), Code::ALL.len(), "two codes share a name");
        assert_eq!(usages.len(), Code::ALL.len(), "two codes share a usage");
        for &code in Code::ALL {
            assert_eq!(Code::from_name(code.name()), code);
            assert_eq!(Code::from_usage(code.usage()), code);
        }
    }

    #[test]
    fn reads_the_doms_names_and_usbs_usages() {
        assert_eq!(Code::from_name("KeyW"), Code::KeyW);
        assert_eq!(Code::from_name("ArrowUp"), Code::ArrowUp);
        assert_eq!(Code::from_name("ShiftLeft"), Code::ShiftLeft);
        assert_eq!(Code::from_name("Lang1"), Code::Unidentified);
        assert_eq!(Code::from_name(""), Code::Unidentified);
        // USB's keyboard page: A is 4, Return 40, the left Shift 225.
        assert_eq!(Code::from_usage(4), Code::KeyA);
        assert_eq!(Code::from_usage(40), Code::Enter);
        assert_eq!(Code::from_usage(225), Code::ShiftLeft);
        assert_eq!(Code::from_usage(0x32), Code::Unidentified);
        assert_eq!(Code::KeyW.usage(), 0x1A);
    }

    #[test]
    fn a_shortcut_reads_what_a_press_prints() {
        let held = Modifiers {
            command: true,
            ..Modifiers::default()
        };
        let press = KeyEvent::press(Code::KeyZ, Some(Key::Character('z')), held);
        assert_eq!(press.pressed(), Some(Key::Character('z')));
        let up = KeyEvent {
            down: false,
            ..press
        };
        assert_eq!(up.pressed(), None);
        assert_eq!(KeyEvent::release(Code::KeyZ).key, None);
        assert!(KeyEvent::release(Code::ShiftLeft).known());
        assert!(!KeyEvent::press(Code::Unidentified, None, Modifiers::default()).known());
        assert!(KeyEvent::press(Code::Unidentified, Some(Key::Character('é')), held).known());
    }

    #[test]
    fn a_release_reaches_an_app_once_after_its_press() {
        let mut held = HeldKeys::default();
        let w = KeyEvent::press(Code::KeyW, Some(Key::Character('w')), Modifiers::default());
        assert!(held.pass(&w));
        // A held key's repeats are passed, and it's still held once.
        let repeat = KeyEvent {
            modifiers: Modifiers {
                repeat: true,
                ..Modifiers::default()
            },
            ..w
        };
        assert!(held.pass(&repeat));
        assert_eq!(held.codes(), &[Code::KeyW]);
        assert!(held.pass(&KeyEvent::release(Code::KeyW)));
        assert!(held.codes().is_empty());
        // Its release again, or a release with no press before it, isn't.
        assert!(!held.pass(&KeyEvent::release(Code::KeyW)));
        assert!(!held.pass(&KeyEvent::release(Code::ShiftLeft)));
    }

    #[test]
    fn keys_held_as_the_keyboard_goes_are_given_back_to_release() {
        let mut held = HeldKeys::default();
        for code in [Code::KeyW, Code::ShiftLeft] {
            held.pass(&KeyEvent::press(code, None, Modifiers::default()));
        }
        let mut released = held.take();
        released.sort();
        assert_eq!(released, vec![Code::KeyW, Code::ShiftLeft]);
        assert!(held.take().is_empty());
    }

    #[test]
    fn a_key_the_table_doesnt_know_is_passed_only_when_it_prints() {
        let mut held = HeldKeys::default();
        let silent = KeyEvent::press(Code::Unidentified, None, Modifiers::default());
        let printing = KeyEvent::press(
            Code::Unidentified,
            Some(Key::Character('ß')),
            Modifiers::default(),
        );
        assert!(!held.pass(&silent));
        assert!(held.pass(&printing));
        assert!(held.codes().is_empty());
    }
}
