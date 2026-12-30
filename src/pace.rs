//! How long the window may rest before its next frame. A map left open on a second screen, or
//! behind the game, should cost next to nothing: a frame is drawn when somebody does something,
//! when something moves or loads, and otherwise now and then, for what is only looked at in a
//! frame (files changed on disk, messages that fade).

use std::time::Duration;

/// What is going on, as the event loop sees it.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    /// The camera glides, a key or a button is held, a save runs.
    pub moving: bool,
    /// Models, pictures or the catalogue are being read, or ground and roads built.
    pub loading: bool,
    /// The view's clock runs, or other people are in the session: things move by themselves.
    pub live: bool,
    pub focused: bool,
    /// Minimised or wholly covered: nobody sees a frame.
    pub hidden: bool,
    pub since_input: Duration,
    /// Since `moving` or `loading` was last so: what is spread over frames gets to its end.
    pub since_work: Duration,
    /// When the interface asked to be drawn again (a tooltip, the caret, a fade).
    pub interface: Duration,
}

const FRAME: Duration = Duration::from_millis(16);

/// The time from one frame to the next; zero: as fast as the screen shows them.
pub fn rest(n: &Now) -> Duration {
    let ms = Duration::from_millis;
    if n.hidden {
        return if n.loading || n.live { ms(100) } else { ms(3000) };
    }
    if n.moving || n.loading || n.since_input < ms(400) || n.since_work < ms(1500) {
        return Duration::ZERO;
    }
    let most = if n.live {
        ms(50)
    } else if n.since_input < ms(3000) {
        ms(100)
    } else if n.focused {
        ms(1000)
    } else {
        ms(3000)
    };
    n.interface.clamp(FRAME, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Now {
        let long = Duration::from_secs(60);
        Now { moving: false, loading: false, live: false, focused: true, hidden: false, since_input: long, since_work: long, interface: Duration::MAX }
    }

    #[test]
    fn a_window_left_alone_rests_and_a_touch_wakes_it() {
        assert_eq!(rest(&quiet()), Duration::from_millis(1000));
        assert_eq!(rest(&Now { focused: false, ..quiet() }), Duration::from_millis(3000));
        assert_eq!(rest(&Now { since_input: Duration::ZERO, ..quiet() }), Duration::ZERO);
        assert!(rest(&Now { since_input: Duration::from_secs(1), ..quiet() }) <= Duration::from_millis(100));
    }

    #[test]
    fn what_moves_or_loads_is_drawn_at_full_speed_until_it_has_settled() {
        assert_eq!(rest(&Now { moving: true, ..quiet() }), Duration::ZERO);
        assert_eq!(rest(&Now { loading: true, focused: false, ..quiet() }), Duration::ZERO);
        assert_eq!(rest(&Now { since_work: Duration::from_secs(1), ..quiet() }), Duration::ZERO);
        assert_eq!(rest(&Now { live: true, ..quiet() }), Duration::from_millis(50));
    }

    #[test]
    fn a_hidden_window_never_runs_at_full_speed() {
        for n in [quiet(), Now { moving: true, ..quiet() }, Now { loading: true, ..quiet() }, Now { live: true, ..quiet() }] {
            assert!(rest(&Now { hidden: true, since_input: Duration::ZERO, ..n }) >= Duration::from_millis(100));
        }
    }

    #[test]
    fn the_interface_gets_its_frame_when_it_asks_but_no_faster_than_a_screen_shows() {
        assert_eq!(rest(&Now { interface: Duration::from_millis(200), ..quiet() }), Duration::from_millis(200));
        assert_eq!(rest(&Now { interface: Duration::ZERO, ..quiet() }), FRAME);
    }
}
