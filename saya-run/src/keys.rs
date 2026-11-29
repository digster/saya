//! A key as an app reads it (graphics library plan, checkpoint 3; moved here from Rubirium's
//! session): a printed character or one of the few named keys an app on a phone or a page can
//! count on, and what's held with it. Each runner turns its platform's keys into these: winit's in
//! a window, a character code through a C interface, the DOM's `key` in a page.

/// A key: a character, or one of the named keys.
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

#[cfg(test)]
mod tests {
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
}
