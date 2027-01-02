//! What the "Placing options" window sets and does: pieces drawn in any direction (corners), a
//! turn by an exact angle, and smoother bends and climbs for roads that are there.

use super::*;

impl Editor {
    /// What is drawn sets off in any direction from the end of the piece before, and runs up to
    /// an end without bending round to it: asked for, or a wall or a fence drawn while nothing
    /// snaps. Never rails or AI paths, which must run on smoothly.
    pub(super) fn any_direction(&self, assets: &mut Assets) -> bool {
        if self.drawing_paths() || self.drawing_track(assets) {
            return false;
        }
        self.corners || (self.is_free() && self.road_type.as_deref().and_then(|r| assets.spline(r)).is_some_and(|m| !m.joinable()))
    }

    /// Corners on or off, for the piece being drawn too.
    pub fn set_corners(&mut self, on: bool) {
        self.corners = on;
        if let (true, Some((a, fixed))) = (on, self.road_start.as_mut()) {
            a.spline = None;
            *fixed = false;
        }
        self.replan = true;
    }

    /// Turn what is placed or selected by exactly this much, whatever the angle step.
    pub fn turn_exactly(&mut self, deg: f64) {
        let snap = std::mem::replace(&mut self.snap_angle, false);
        self.rotate(deg);
        // (an object about to be placed would be shown and put down at a whole step again)
        self.snap_angle = snap && !self.places_objects();
    }

    fn selected_chain(&self) -> Result<Vec<(TileKey, i64, bool)>, &'static str> {
        let doc = self.doc.as_ref().ok_or("")?;
        let splines: Vec<(TileKey, i64)> = self.selection().into_iter().filter_map(|s| if let Sel::Spline(k, id) = s { Some((k, id)) } else { None }).collect();
        reshape::chain_order(doc, &splines).ok_or(tr("The selected roads are not one chain (they branch or leave gaps)"))
    }

    /// The selected chain of roads bent as gently as its two ends allow. One step.
    pub fn smooth_selected_bends(&mut self) -> Result<(), &'static str> {
        let chain = self.selected_chain()?;
        let plan = reshape::smooth_chain(self.doc.as_ref().ok_or("")?, &chain)?;
        self.history.begin(tr("Smoother bends"));
        self.apply_plan(&plan);
        self.finish_step();
        Ok(())
    }

    /// The selected chain of roads in one climb from end to end that takes the slope it has at
    /// either, the ground shaped to it (with "Shape the ground" on). One step.
    pub fn smooth_selected_climb(&mut self) -> Result<(), &'static str> {
        let chain = self.selected_chain()?;
        let doc = self.doc.as_mut().ok_or("")?;
        self.history.begin(tr("Smoother climb"));
        for (k, _, _) in &chain {
            self.history.touch_tile(doc, *k);
        }
        reshape::ease_chain(doc, &chain);
        self.ground_to_selection();
        self.finish_step();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::{add_spline, flat_map};

    #[test]
    fn with_corners_the_next_piece_sets_off_anywhere() {
        let lay = |corners: bool| {
            let mut ed = Editor::default();
            ed.open(flat_map(1));
            ed.set_tool(Tool::Roads);
            ed.road_type = Some("Splines\\wall.sli".into());
            (ed.follow_ground, ed.keep_drawing, ed.auto_junctions, ed.corners) = (false, true, false, corners);
            let mut a = Assets::new(std::env::temp_dir().join("tramo-no-omsi"), std::env::temp_dir().join("tramo-no-content"));
            for (x, y) in [(100.0, 100.0), (100.0, 140.0), (130.0, 140.0)] {
                ed.hover_point(&mut a, &Library::default(), DVec3::new(x, y, 0.0));
                ed.left_press(&mut a, &Library::default(), false);
            }
            let d = ed.doc.as_ref().unwrap();
            d.tiles.values().flat_map(|t| t.tile.splines.iter().filter(|s| !s.deleted).cloned()).collect::<Vec<_>>()
        };
        let v = lay(true);
        assert!(v.iter().all(|s| s.radius == 0.0), "straight pieces only");
        assert!(v.iter().any(|s| (s.heading - 90.0).abs() < 1e-6 && (s.length - 30.0).abs() < 1e-6), "square off the one before, exactly to the click");
        assert!(lay(false).iter().all(|s| (s.heading - 90.0).abs() > 1e-6), "without them it goes on the way it ran");
    }

    #[test]
    fn an_exact_turn_is_not_rounded_to_the_step() {
        let mut ed = Editor::default();
        ed.open(flat_map(1));
        ed.set_tool(Tool::Objects);
        ed.snap_angle = true;
        ed.turn_exactly(0.1);
        assert!((ed.place_heading - 0.1).abs() < 1e-9 && !ed.snap_angle);
    }

    /// A road with a tight bend and a bump in it: one gentle bend, one even climb, its ends where
    /// they were.
    #[test]
    fn a_chain_is_bent_and_climbs_gently() {
        let mut doc = flat_map(1);
        add_spline(&mut doc, (0, 0), 1, 100.0, 60.0, 0.0, 30.0, 0, 2);
        add_spline(&mut doc, (0, 0), 2, 100.0, 90.0, 0.0, 10.0, 1, 3);
        let (r, turn) = (10.0, std::f64::consts::FRAC_PI_2);
        add_spline(&mut doc, (0, 0), 3, 100.0, 100.0, 0.0, r * turn, 2, 4);
        doc.tiles.get_mut(&(0, 0)).unwrap().tile.splines.iter_mut().find(|s| s.id == 3).unwrap().radius = r;
        add_spline(&mut doc, (0, 0), 4, 110.0, 110.0, 90.0, 40.0, 3, 0);
        let mut ed = Editor::default();
        ed.open(doc);
        ed.follow_ground = false;
        ed.set_selection((1..=4).map(|id| Sel::Spline((0, 0), id)).collect());
        ed.smooth_selected_bends().unwrap();
        let curves = |ed: &Editor| ed.doc.as_ref().unwrap().tiles.iter().flat_map(|(k, t)| t.tile.splines.iter().filter(|s| !s.deleted).map(|s| omsi_geometry::SplineCurve::from_map(s, tile_origin(*k)))).collect::<Vec<_>>();
        let c = curves(&ed);
        assert!(c.iter().all(|c| c.radius == 0.0 || c.radius.abs() > 30.0), "{:?}", c.iter().map(|c| c.radius).collect::<Vec<_>>());
        assert!(c.iter().any(|c| (c.point_at(0.0).truncate() - DVec2::new(100.0, 60.0)).length() < 0.01));
        assert!(c.iter().any(|c| (c.end_point().truncate() - DVec2::new(150.0, 110.0)).length() < 0.05 && (c.heading_at(c.length) - 90.0).abs() < 0.5));
        // (every piece goes on where another ends)
        assert!(c.iter().filter(|a| c.iter().any(|b| (b.end_point() - a.point_at(0.0)).length() < 0.02)).count() == c.len() - 1);
        ed.undo();
        ed.set_selection((1..=4).map(|id| Sel::Spline((0, 0), id)).collect());
        reshape::set_end(ed.doc.as_mut().unwrap(), (0, 0), 2, true, Some(3.0), Some(0.0));
        ed.smooth_selected_climb().unwrap();
        assert!(curves(&ed).iter().all(|c| c.point_at(c.length * 0.5).z.abs() < 1e-6), "both ends level at 0: the bump is gone");
    }
}
