//! Gamepads, as an app reads them (the additions plan, checkpoint 2): each connected pad's
//! buttons and sticks, in the layout browsers call "standard" (the Gamepad API's), which every
//! runner gives them in: gilrs's in a window, the browser's own on a page, and a phone's
//! GameController through its shell.
//!
//! A runner hands the app every connected pad before each frame ([`crate::App::pads`]), and once
//! more with none after the last is pulled out, so an app holds no stale state.

/// A pad's buttons, in the standard layout's order: their index into [`Pad::buttons`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadButton {
    /// The bottom face button: A on an Xbox pad, Cross on a PlayStation one.
    South = 0,
    /// The right face button: B, Circle.
    East = 1,
    /// The left face button: X, Square.
    West = 2,
    /// The top face button: Y, Triangle.
    North = 3,
    LeftShoulder = 4,
    RightShoulder = 5,
    /// The triggers, which read between 0 and 1 on a pad that has analog ones.
    LeftTrigger = 6,
    RightTrigger = 7,
    /// Back, View, Share: the left of the two middle buttons.
    Select = 8,
    /// Start, Menu, Options: the right of the two.
    Start = 9,
    /// A stick pressed in.
    LeftStick = 10,
    RightStick = 11,
    Up = 12,
    Down = 13,
    Left = 14,
    Right = 15,
    /// The pad's own button: Xbox, PS.
    Home = 16,
}

/// One connected pad, as the standard layout has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    /// The same number for as long as it's connected, and different for two connected at once.
    pub id: u32,
    /// Each button's value, 0 (up) to 1 (fully down), in [`PadButton`]'s order.
    pub buttons: [f32; Pad::BUTTONS],
    /// The sticks: the left's x and y, then the right's, each −1 to 1, x right and y down.
    pub axes: [f32; Pad::AXES],
}

impl Pad {
    /// The standard layout's buttons.
    pub const BUTTONS: usize = 17;
    /// Its axes: two sticks of two.
    pub const AXES: usize = 4;
    /// The numbers one pad takes when passed flat ([`Pad::from_flat`]): its id, its buttons,
    /// its axes.
    pub const FLAT: usize = 1 + Self::BUTTONS + Self::AXES;
    /// A button reads as pressed from this far down, as the Gamepad API's own threshold.
    pub const PRESSED: f32 = 0.5;

    /// A pad with nothing pressed and its sticks at rest.
    pub fn at_rest(id: u32) -> Self {
        Self {
            id,
            buttons: [0.0; Self::BUTTONS],
            axes: [0.0; Self::AXES],
        }
    }

    /// How far `button` is down, 0 to 1.
    pub fn value(&self, button: PadButton) -> f32 {
        self.buttons[button as usize]
    }

    /// Whether `button` is down at least halfway.
    pub fn pressed(&self, button: PadButton) -> bool {
        self.value(button) >= Self::PRESSED
    }

    /// The left stick: x right, y down, each −1 to 1.
    pub fn left_stick(&self) -> [f32; 2] {
        [self.axes[0], self.axes[1]]
    }

    /// The right stick: x right, y down, each −1 to 1.
    pub fn right_stick(&self) -> [f32; 2] {
        [self.axes[2], self.axes[3]]
    }

    /// Pads passed flat, as a page's script and a phone's shell pass them: [`Pad::FLAT`] numbers
    /// each, the id first (a whole number), then the buttons, then the axes. A number past the
    /// last whole pad is ignored; one that isn't finite reads as 0.
    pub fn from_flat(values: &[f32]) -> Vec<Pad> {
        let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
        values
            .chunks_exact(Self::FLAT)
            .map(|pad| {
                let mut out = Pad::at_rest(clean(pad[0]).max(0.0) as u32);
                for (to, from) in out.buttons.iter_mut().zip(&pad[1..]) {
                    *to = clean(*from).clamp(0.0, 1.0);
                }
                for (to, from) in out.axes.iter_mut().zip(&pad[1 + Self::BUTTONS..]) {
                    *to = clean(*from).clamp(-1.0, 1.0);
                }
                out
            })
            .collect()
    }

    /// This pad flat, as [`Pad::from_flat`] reads it.
    pub fn to_flat(&self) -> [f32; Self::FLAT] {
        let mut out = [0.0; Self::FLAT];
        out[0] = self.id as f32;
        out[1..=Self::BUTTONS].copy_from_slice(&self.buttons);
        out[1 + Self::BUTTONS..].copy_from_slice(&self.axes);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_standard_layouts_buttons_and_sticks() {
        let mut pad = Pad::at_rest(2);
        pad.buttons[PadButton::South as usize] = 1.0;
        pad.buttons[PadButton::RightTrigger as usize] = 0.4;
        pad.axes = [0.25, -1.0, 0.0, 0.5];
        assert!(pad.pressed(PadButton::South));
        assert!(!pad.pressed(PadButton::RightTrigger));
        assert_eq!(pad.value(PadButton::RightTrigger), 0.4);
        assert_eq!(pad.left_stick(), [0.25, -1.0]);
        assert_eq!(pad.right_stick(), [0.0, 0.5]);
        assert_eq!(PadButton::Home as usize, Pad::BUTTONS - 1);
    }

    #[test]
    fn passes_flat_and_back() {
        let mut first = Pad::at_rest(0);
        first.buttons[PadButton::Start as usize] = 1.0;
        first.axes[1] = 0.75;
        let mut second = Pad::at_rest(3);
        second.axes[2] = -0.5;
        let flat: Vec<f32> = [first, second]
            .iter()
            .flat_map(|pad| pad.to_flat())
            .collect();
        assert_eq!(flat.len(), 2 * Pad::FLAT);
        assert_eq!(Pad::from_flat(&flat), vec![first, second]);
    }

    #[test]
    fn keeps_a_shells_numbers_in_range() {
        let mut flat = Pad::at_rest(1).to_flat().to_vec();
        flat[1] = 3.0;
        flat[2] = f32::NAN;
        flat[1 + Pad::BUTTONS] = -7.0;
        flat.push(9.0); // part of a pad: ignored
        let pads = Pad::from_flat(&flat);
        assert_eq!(pads.len(), 1);
        assert_eq!(pads[0].buttons[0], 1.0);
        assert_eq!(pads[0].buttons[1], 0.0);
        assert_eq!(pads[0].axes[0], -1.0);
        assert!(Pad::from_flat(&[]).is_empty());
    }
}
