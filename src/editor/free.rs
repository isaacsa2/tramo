//! "Free": one button that lets go of everything that pulls what is built to a place of its
//! choosing, and puts it back as it was.

use super::*;

/// The snaps as they were when Free was pressed: grid, angle, road ends, surfaces, the nearest road.
pub(super) type Snaps = [bool; 5];

impl Editor {
    fn snaps(&mut self) -> [&mut bool; 5] {
        [&mut self.snap_grid, &mut self.snap_angle, &mut self.snap_roads, &mut self.snap_surface, &mut self.align_to_road]
    }

    /// Nothing snaps, by the Free button. (A snap switched on by hand since ends it.)
    pub fn is_free(&self) -> bool {
        self.free.is_some() && !(self.snap_grid || self.snap_angle || self.snap_roads || self.snap_surface || self.align_to_road)
    }

    /// All the snaps off at once; pressed again, those that were on are on again.
    pub fn toggle_free(&mut self) {
        let back = self.free.filter(|_| self.is_free());
        let now = self.snaps().map(|s| *s);
        for (s, was) in self.snaps().into_iter().zip(back.unwrap_or_default()) {
            *s = was;
        }
        self.free = back.is_none().then_some(now);
        self.replan = true;
    }

    /// The snaps to be kept for the next time the program opens: as they are without Free.
    pub(super) fn snaps_to_keep(&self) -> Snaps {
        self.free.filter(|_| self.is_free()).unwrap_or([self.snap_grid, self.snap_angle, self.snap_roads, self.snap_surface, self.align_to_road])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_lets_go_of_every_snap_and_puts_them_back() {
        let mut ed = Editor::default();
        (ed.snap_grid, ed.snap_surface) = (true, false);
        let before = ed.snap_settings();
        let was = ed.snaps_to_keep();
        ed.toggle_free();
        assert!(ed.is_free() && ed.snaps().iter().all(|s| !**s));
        assert!(ed.snap_settings() == before, "the settings kept are the user's own");
        ed.toggle_free();
        assert!(!ed.is_free());
        assert_eq!(ed.snaps_to_keep(), was);
        // one switched on by hand ends it, and the next press takes them all off again
        ed.toggle_free();
        ed.snap_angle = true;
        assert!(!ed.is_free());
        ed.toggle_free();
        assert!(ed.is_free());
        ed.toggle_free();
        assert_eq!(ed.snaps_to_keep(), [false, true, false, false, false]);
    }
}
