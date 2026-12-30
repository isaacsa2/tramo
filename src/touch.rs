//! Fingers on the map (a phone, a tablet, a laptop's touch screen). A tap is a click; one
//! finger drags the map, or works a brush; two fingers move, zoom and turn it, and lean the
//! view when they go up or down side by side; a finger held still is a right click. Fingers
//! that go down on a button or a panel are the interface's.
//!
//! This only tells what the fingers mean (`Act`); the app does it.

use std::time::{Duration, Instant};

/// How far a finger goes before it is a drag (points: a finger is never quite still).
const SLOP: f32 = 9.0;
/// How long a finger rests to be a right click.
const HOLD: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    /// A click here.
    Tap((f32, f32)),
    /// A right click here.
    Hold((f32, f32)),
    /// The brush (or what is selected) goes with the finger from here, there, and lets go.
    Press((f32, f32)),
    Drag((f32, f32)),
    Release,
    /// The map is taken hold of here and follows.
    Grab((f32, f32)),
    Pull((f32, f32)),
    /// Two fingers: this much farther apart (1: as they were), turned by degrees (clockwise).
    Pinch { ratio: f32, turn: f32 },
    /// Lean the view, points up or down.
    Lean(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Doing {
    /// Down on the map, not moved yet.
    Resting,
    Panning,
    Working,
    /// Two fingers, not told apart yet: where they began.
    Two { a: (f32, f32), b: (f32, f32) },
    Map,
    Leaning,
    /// What is left of a gesture that is over (a finger still down does nothing).
    Over,
    Interface,
}

#[derive(Debug, Clone, Copy)]
struct Finger {
    id: u64,
    at: (f32, f32),
}

#[derive(Debug, Default)]
pub struct Touch {
    fingers: Vec<Finger>,
    doing: Option<Doing>,
    began: Option<((f32, f32), Instant)>,
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn middle(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

impl Touch {
    /// Whether fingers are down on the map.
    pub fn on_map(&self) -> bool {
        !self.fingers.is_empty() && self.doing.is_some_and(|d| d != Doing::Interface)
    }

    /// A finger down; `interface`: on a button or a panel, not on the map.
    pub fn down(&mut self, id: u64, at: (f32, f32), interface: bool, now: Instant) -> Vec<Act> {
        self.fingers.retain(|f| f.id != id);
        self.fingers.push(Finger { id, at });
        match (self.fingers.len(), self.doing) {
            (1, _) => {
                self.doing = Some(if interface { Doing::Interface } else { Doing::Resting });
                self.began = Some((at, now));
                Vec::new()
            }
            (2, Some(d)) if !matches!(d, Doing::Interface | Doing::Over) && !interface => {
                let (a, b) = (self.fingers[0].at, self.fingers[1].at);
                self.doing = Some(Doing::Two { a, b });
                if d == Doing::Working { vec![Act::Release, Act::Grab(middle(a, b))] } else { vec![Act::Grab(middle(a, b))] }
            }
            // (a palm, or a third finger: whatever goes on, goes on)
            _ => Vec::new(),
        }
    }

    /// A finger moved. `works`: here one finger works (a brush, the thing selected) instead of
    /// moving the map.
    pub fn moved(&mut self, id: u64, at: (f32, f32), works: bool) -> Vec<Act> {
        let Some(i) = self.fingers.iter().position(|f| f.id == id) else { return Vec::new() };
        let was = std::mem::replace(&mut self.fingers[i].at, at);
        let Some(d) = self.doing else { return Vec::new() };
        match d {
            Doing::Resting => {
                let start = self.began.map(|b| b.0).unwrap_or(was);
                if apart(start, at) < SLOP {
                    return Vec::new();
                }
                self.doing = Some(if works { Doing::Working } else { Doing::Panning });
                if works { vec![Act::Press(start), Act::Drag(at)] } else { vec![Act::Grab(start), Act::Pull(at)] }
            }
            Doing::Panning if i == 0 => vec![Act::Pull(at)],
            Doing::Working if i == 0 => vec![Act::Drag(at)],
            Doing::Two { a, b } if i < 2 => {
                let (pa, pb) = (self.fingers[0].at, self.fingers[1].at);
                let (da, db) = (apart(a, pa), apart(b, pb));
                if da.max(db) < SLOP {
                    return Vec::new();
                }
                // (side by side, and the one that went goes up or down more than across: the
                // other must follow before it is one or the other)
                let side = (a.1 - b.1).abs() < (a.0 - b.0).abs() * 0.6;
                let up = |s: (f32, f32), p: (f32, f32)| (p.1 - s.1, (p.1 - s.1).abs() > (p.0 - s.0).abs() * 1.5);
                let ((ya, va), (yb, vb)) = (up(a, pa), up(b, pb));
                if side && !works && da.min(db) < SLOP * 0.5 && da.max(db) < SLOP * 3.0 && (if da > db { va } else { vb }) {
                    return Vec::new();
                }
                if side && !works && va && vb && ya * yb > 0.0 {
                    self.doing = Some(Doing::Leaning);
                    return vec![Act::Lean((ya + yb) / 2.0)];
                }
                self.doing = Some(Doing::Map);
                Vec::from(two((a, b), (pa, pb)))
            }
            Doing::Map if i < 2 => {
                let mut old = (self.fingers[0].at, self.fingers[1].at);
                if i == 0 {
                    old.0 = was;
                } else {
                    old.1 = was;
                }
                Vec::from(two(old, (self.fingers[0].at, self.fingers[1].at)))
            }
            Doing::Leaning if i < 2 => vec![Act::Lean((at.1 - was.1) / 2.0)],
            _ => Vec::new(),
        }
    }

    /// A finger lifted (`lost`: the system took it, for a gesture of its own).
    pub fn up(&mut self, id: u64, lost: bool) -> Vec<Act> {
        let Some(i) = self.fingers.iter().position(|f| f.id == id) else { return Vec::new() };
        let f = self.fingers.remove(i);
        let d = self.doing;
        let out = match d {
            Some(Doing::Resting) if !lost => vec![Act::Tap(self.began.map(|b| b.0).unwrap_or(f.at))],
            Some(Doing::Working | Doing::Panning) if i == 0 => vec![Act::Release],
            Some(Doing::Map | Doing::Two { .. }) if i < 2 => vec![Act::Release],
            _ => Vec::new(),
        };
        self.doing = match d {
            _ if self.fingers.is_empty() => None,
            Some(Doing::Interface) => Some(Doing::Interface),
            // (one of two lifted: the other does not start to pan or paint)
            _ => Some(Doing::Over),
        };
        out
    }

    /// Asked every frame: whether a finger has rested long enough.
    pub fn held(&mut self, now: Instant) -> Option<Act> {
        let (at, since) = self.began?;
        if self.doing != Some(Doing::Resting) || now.saturating_duration_since(since) < HOLD {
            return None;
        }
        self.doing = Some(Doing::Over);
        Some(Act::Hold(at))
    }
}

/// What two fingers did from one place to another. The map is pulled last, so that the ground
/// between the fingers stays there through the zoom and the turn.
fn two(old: ((f32, f32), (f32, f32)), new: ((f32, f32), (f32, f32))) -> [Act; 2] {
    let ratio = (apart(new.0, new.1).max(1.0) / apart(old.0, old.1).max(1.0)).clamp(0.2, 5.0);
    let angle = |p: ((f32, f32), (f32, f32))| (p.1.1 - p.0.1).atan2(p.1.0 - p.0.0).to_degrees();
    let mut turn = angle(new) - angle(old);
    if turn > 180.0 {
        turn -= 360.0;
    } else if turn < -180.0 {
        turn += 360.0;
    }
    [Act::Pinch { ratio, turn }, Act::Pull(middle(new.0, new.1))]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t() -> (Touch, Instant) {
        (Touch::default(), Instant::now())
    }

    #[test]
    fn a_tap_is_a_click_where_the_finger_went_down() {
        let (mut f, now) = t();
        assert!(f.down(1, (100.0, 100.0), false, now).is_empty());
        assert!(f.on_map());
        assert!(f.moved(1, (103.0, 102.0), false).is_empty());
        assert_eq!(f.up(1, false), vec![Act::Tap((100.0, 100.0))]);
        assert!(!f.on_map());
        // (the system took the finger: no click)
        f.down(1, (100.0, 100.0), false, now);
        assert!(f.up(1, true).is_empty());
    }

    #[test]
    fn one_finger_moves_the_map_or_works_the_brush() {
        let (mut f, now) = t();
        f.down(1, (100.0, 100.0), false, now);
        assert_eq!(f.moved(1, (120.0, 100.0), false), vec![Act::Grab((100.0, 100.0)), Act::Pull((120.0, 100.0))]);
        assert_eq!(f.moved(1, (130.0, 100.0), false), vec![Act::Pull((130.0, 100.0))]);
        assert_eq!(f.up(1, false), vec![Act::Release]);
        f.down(2, (100.0, 100.0), false, now);
        assert_eq!(f.moved(2, (120.0, 100.0), true), vec![Act::Press((100.0, 100.0)), Act::Drag((120.0, 100.0))]);
        // a second finger ends the stroke, and the one left at the end starts no other
        assert_eq!(f.down(3, (200.0, 100.0), false, now), vec![Act::Release, Act::Grab((160.0, 100.0))]);
        assert_eq!(f.up(3, false), vec![Act::Release]);
        assert!(f.moved(2, (300.0, 100.0), true).is_empty());
        assert!(f.up(2, false).is_empty());
    }

    #[test]
    fn a_finger_on_a_button_never_touches_the_map() {
        let (mut f, now) = t();
        f.down(1, (10.0, 10.0), true, now);
        assert!(!f.on_map());
        assert!(f.moved(1, (90.0, 90.0), false).is_empty());
        assert!(f.held(now + HOLD * 3).is_none());
        assert!(f.down(2, (50.0, 50.0), false, now).is_empty());
        assert!(f.up(2, false).is_empty() && f.up(1, false).is_empty());
    }

    #[test]
    fn a_finger_held_still_is_a_right_click_once() {
        let (mut f, now) = t();
        f.down(1, (10.0, 10.0), false, now);
        assert!(f.held(now + HOLD / 2).is_none());
        assert_eq!(f.held(now + HOLD), Some(Act::Hold((10.0, 10.0))));
        assert!(f.held(now + HOLD * 2).is_none());
        assert!(f.moved(1, (90.0, 10.0), false).is_empty());
        assert!(f.up(1, false).is_empty());
    }

    #[test]
    fn two_fingers_zoom_and_turn() {
        let (mut f, now) = t();
        f.down(1, (100.0, 100.0), false, now);
        assert_eq!(f.down(2, (200.0, 100.0), false, now), vec![Act::Grab((150.0, 100.0))]);
        let a = f.moved(2, (300.0, 100.0), false);
        assert_eq!(a, vec![Act::Pinch { ratio: 2.0, turn: 0.0 }, Act::Pull((200.0, 100.0))]);
        let a = f.moved(2, (100.0, 300.0), false);
        let Act::Pinch { ratio, turn } = a[0] else { panic!() };
        assert!((ratio - 1.0).abs() < 1e-5 && (turn - 90.0).abs() < 1e-3, "{ratio} {turn}");
    }

    #[test]
    fn two_fingers_side_by_side_going_up_lean_the_view() {
        let (mut f, now) = t();
        f.down(1, (100.0, 300.0), false, now);
        f.down(2, (200.0, 300.0), false, now);
        // (the fingers' moves come one after the other)
        assert!(f.moved(1, (100.0, 288.0), false).is_empty());
        assert_eq!(f.moved(2, (200.0, 288.0), false), vec![Act::Lean(-12.0)]);
        assert_eq!(f.moved(1, (100.0, 278.0), false), vec![Act::Lean(-5.0)]);
        f.up(1, false);
        f.up(2, false);
        // one up and one down turns
        f.down(1, (100.0, 300.0), false, now);
        f.down(2, (200.0, 300.0), false, now);
        assert!(f.moved(1, (100.0, 288.0), false).is_empty());
        assert!(matches!(f.moved(2, (200.0, 312.0), false)[0], Act::Pinch { turn, .. } if turn > 10.0));
    }
}
