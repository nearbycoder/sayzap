//! The hold-to-talk state machine shared by every platform's key watcher.
//!
//! A lone modifier (Right Ctrl, Right Option…) must keep working in shortcuts, so:
//! - **hold** it (past a short threshold, no other key) → dictate until release;
//! - **tap** it, or use it in a combo → nothing happens;
//! - **double-tap** it → hands-free ("locked") dictation until the next tap.
//!
//! Chord hotkeys ("ctrl+alt+space") use the same machine with no threshold.

/// Input from a key watcher. Times are monotonic milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The hotkey went down (auto-repeat filtered out by the watcher, or harmlessly repeated).
    Down(u64),
    Up(u64),
    /// Any other key went down while the watcher was looking.
    Other(u64),
    /// Periodic tick so time-based transitions happen without key events.
    Tick(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Start dictating; `locked` = hands-free until the next press.
    Start { locked: bool },
    /// Stop and transcribe.
    Stop,
    /// Stop and throw the audio away (the hold turned out to be part of a shortcut).
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    /// Down, waiting to see whether it's a hold, tap or combo.
    Pressed { at: u64 },
    /// Used in a combo; ignore until released.
    Combo,
    Holding { since: u64 },
    /// Released after a tap; a second press soon locks.
    TapReleased { at: u64 },
    /// Second press of a double-tap is still down.
    LockingHeld,
    Locked,
    /// Pressed to stop a locked session; swallow the release.
    Unlocking,
}

#[derive(Clone, Debug)]
pub struct HoldMachine {
    state: State,
    /// How long a press must last before it counts as a hold (0 for chords).
    pub hold_ms: u64,
    pub double_tap_ms: u64,
    pub double_tap_lock: bool,
    /// Another key within this long after a hold started cancels it (it was a shortcut).
    pub combo_grace_ms: u64,
}

impl HoldMachine {
    pub fn for_modifier(double_tap_lock: bool) -> Self {
        Self { state: State::Idle, hold_ms: 180, double_tap_ms: 320, double_tap_lock, combo_grace_ms: 400 }
    }

    pub fn for_chord(double_tap_lock: bool) -> Self {
        Self { state: State::Idle, hold_ms: 0, double_tap_ms: 320, double_tap_lock, combo_grace_ms: 0 }
    }

    pub fn is_active(&self) -> bool {
        matches!(self.state, State::Holding { .. } | State::Locked | State::LockingHeld)
    }

    /// True when the machine has a pending time-based transition (hold threshold or double-tap
    /// window) and needs periodic `Input::Tick` events.
    pub fn needs_tick(&self) -> bool {
        matches!(self.state, State::Pressed { .. } | State::TapReleased { .. })
    }

    /// Forces the machine idle (e.g. a session ended for another reason).
    pub fn reset(&mut self) {
        self.state = State::Idle;
    }

    /// Ends a session the app stopped by itself (e.g. Esc, or the free minutes ran out) while
    /// keeping track of a key that's still held.
    pub fn session_ended(&mut self) {
        self.state = match self.state {
            State::Holding { .. } | State::LockingHeld => State::Combo,
            State::Locked => State::Idle,
            other => other,
        };
    }

    pub fn feed(&mut self, input: Input) -> Option<Action> {
        use Input::*;
        use State::*;
        let (next, action) = match (self.state, input) {
            (Idle, Down(t)) => {
                if self.hold_ms == 0 {
                    (Holding { since: t }, Some(Action::Start { locked: false }))
                } else {
                    (Pressed { at: t }, None)
                }
            }
            (Idle, _) => (Idle, None),

            (Pressed { at }, Tick(t)) | (Pressed { at }, Down(t)) if t.saturating_sub(at) >= self.hold_ms => {
                (Holding { since: t }, Some(Action::Start { locked: false }))
            }
            (Pressed { .. }, Other(_)) => (Combo, None),
            (Pressed { at }, Up(t)) => {
                if self.double_tap_lock && t.saturating_sub(at) < self.hold_ms {
                    (TapReleased { at: t }, None)
                } else {
                    (Idle, None)
                }
            }
            (s @ Pressed { .. }, _) => (s, None),

            (Combo, Up(_)) => (Idle, None),
            (Combo, _) => (Combo, None),

            (Holding { since }, Other(t)) if t.saturating_sub(since) < self.combo_grace_ms => (Combo, Some(Action::Cancel)),
            (Holding { since }, Up(t)) => {
                // A chord's quick press-release is a tap: cancel the tiny snippet and open the
                // double-tap lock window so a second quick press locks hands-free.
                if self.hold_ms == 0 && self.double_tap_lock && t.saturating_sub(since) < 180 {
                    (TapReleased { at: t }, Some(Action::Cancel))
                } else {
                    (Idle, Some(Action::Stop))
                }
            }
            (s @ Holding { .. }, _) => (s, None),

            (TapReleased { at }, Down(t)) if t.saturating_sub(at) <= self.double_tap_ms => (LockingHeld, Some(Action::Start { locked: true })),
            (TapReleased { .. }, Down(t)) => {
                if self.hold_ms == 0 {
                    (Holding { since: t }, Some(Action::Start { locked: false }))
                } else {
                    (Pressed { at: t }, None)
                }
            }
            (TapReleased { at }, Tick(t)) if t.saturating_sub(at) > self.double_tap_ms => (Idle, None),
            (TapReleased { .. }, Other(_)) => (Idle, None),
            (s @ TapReleased { .. }, _) => (s, None),

            (LockingHeld, Up(_)) => (Locked, None),
            (s @ LockingHeld, _) => (s, None),

            (Locked, Down(_)) => (Unlocking, Some(Action::Stop)),
            (Locked, _) => (Locked, None),

            (Unlocking, Up(_)) => (Idle, None),
            (s @ Unlocking, _) => (s, None),
        };
        self.state = next;
        action
    }
}

/// Toggle hotkey: each press starts or stops.
#[derive(Clone, Debug, Default)]
pub struct Toggle {
    active: bool,
}

impl Toggle {
    pub fn press(&mut self) -> Action {
        self.active = !self.active;
        if self.active { Action::Start { locked: true } } else { Action::Stop }
    }
    pub fn session_ended(&mut self) {
        self.active = false;
    }
    pub fn is_active(&self) -> bool {
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Input::*;

    fn run(m: &mut HoldMachine, inputs: &[Input]) -> Vec<Action> {
        inputs.iter().filter_map(|&i| m.feed(i)).collect()
    }

    #[test]
    fn hold_talks_until_release() {
        let mut m = HoldMachine::for_modifier(true);
        assert_eq!(run(&mut m, &[Down(0), Tick(100), Tick(200), Tick(900), Up(1000)]), vec![Action::Start { locked: false }, Action::Stop]);
    }

    #[test]
    fn taps_and_combos_do_nothing() {
        let mut m = HoldMachine::for_modifier(false);
        assert_eq!(run(&mut m, &[Down(0), Up(90), Tick(1000)]), vec![]);
        // Ctrl+C with right ctrl
        assert_eq!(run(&mut m, &[Down(0), Other(60), Tick(400), Up(500)]), vec![]);
        // A combo shortly after the hold threshold cancels the session.
        assert_eq!(run(&mut m, &[Down(0), Tick(200), Other(300), Up(400)]), vec![Action::Start { locked: false }, Action::Cancel]);
        // A key long into a hold (the user typing something else) is ignored.
        assert_eq!(run(&mut m, &[Down(0), Tick(200), Other(2000), Up(3000)]), vec![Action::Start { locked: false }, Action::Stop]);
        // Key repeat while held doesn't restart anything.
        assert_eq!(run(&mut m, &[Down(0), Down(30), Down(60), Tick(200), Down(230), Up(500)]), vec![Action::Start { locked: false }, Action::Stop]);
    }

    #[test]
    fn double_tap_locks_until_the_next_press() {
        let mut m = HoldMachine::for_modifier(true);
        let actions = run(&mut m, &[Down(0), Up(80), Down(250), Up(320), Tick(5000), Down(6000), Up(6050), Tick(7000)]);
        assert_eq!(actions, vec![Action::Start { locked: true }, Action::Stop]);
        assert!(!m.is_active());
        // Too slow for a double tap: two separate taps.
        let mut m = HoldMachine::for_modifier(true);
        assert_eq!(run(&mut m, &[Down(0), Up(80), Tick(600), Down(700), Up(760)]), vec![]);
        // Disabled.
        let mut m = HoldMachine::for_modifier(false);
        assert_eq!(run(&mut m, &[Down(0), Up(80), Down(200), Up(260)]), vec![]);
    }

    #[test]
    fn chords_start_immediately_and_support_double_tap_lock() {
        let mut m = HoldMachine::for_chord(false);
        assert_eq!(run(&mut m, &[Down(0), Up(2000)]), vec![Action::Start { locked: false }, Action::Stop]);
        let mut m = HoldMachine::for_chord(true);
        assert_eq!(
            run(&mut m, &[Down(0), Up(80), Down(220), Up(290), Down(4000), Up(4060)]),
            vec![Action::Start { locked: false }, Action::Cancel, Action::Start { locked: true }, Action::Stop]
        );
        assert!(!m.is_active());
    }

    #[test]
    fn app_ended_session_waits_for_release() {
        let mut m = HoldMachine::for_modifier(true);
        assert_eq!(run(&mut m, &[Down(0), Tick(300)]), vec![Action::Start { locked: false }]);
        m.session_ended();
        assert_eq!(run(&mut m, &[Tick(900), Up(1000)]), vec![]);
        assert!(!m.is_active());
    }

    #[test]
    fn toggle_alternates() {
        let mut t = Toggle::default();
        assert_eq!(t.press(), Action::Start { locked: true });
        assert_eq!(t.press(), Action::Stop);
        t.press();
        t.session_ended();
        assert_eq!(t.press(), Action::Start { locked: true });
    }
}
