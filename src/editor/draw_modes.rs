//! The Roads tool's ways to draw a road (straight, a curve in three clicks, an S-curve in four,
//! on and on, a grid of blocks), and the measures of the road being drawn.

use super::*;

/// How the clicks of the Roads tool make a road.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawMode {
    /// Two clicks: a straight, or an arc on from a road's end.
    #[default]
    Auto,
    Straight,
    /// Start, the way it sets off, end: one arc.
    Curve,
    /// Start, the way it sets off, end, the way it arrives: two arcs.
    Compound,
    /// As `Auto`, each road going on from the end of the last one.
    Continuous,
    /// Blocks (`city::StreetGrid`).
    Grid,
}

impl DrawMode {
    pub const ALL: [DrawMode; 6] = [DrawMode::Auto, DrawMode::Straight, DrawMode::Curve, DrawMode::Compound, DrawMode::Continuous, DrawMode::Grid];

    pub fn label(self) -> &'static str {
        match self {
            DrawMode::Auto => trc("a way to draw roads", "Automatic"),
            DrawMode::Straight => trc("a way to draw roads", "Straight"),
            DrawMode::Curve => trc("a way to draw roads", "Curve"),
            DrawMode::Compound => trc("a way to draw roads", "S-curve"),
            DrawMode::Continuous => trc("a way to draw roads", "Continuous"),
            DrawMode::Grid => trc("city blocks", "Blocks"),
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            DrawMode::Auto => tr("Two clicks: a straight road, or a bend that goes on smoothly from a road's end"),
            DrawMode::Straight => tr("Two clicks, always straight; from a road's end it goes straight on"),
            DrawMode::Curve => tr("Three clicks: where it starts, which way it sets off, where it ends. From a road's end the way is known: two clicks"),
            DrawMode::Compound => tr("Four clicks: where it starts, which way it sets off, where it ends, which way it arrives. Into a road's end the last one is not needed"),
            DrawMode::Continuous => tr("Each click goes on from the end of the last road, with smooth bends. Right-click stops"),
            DrawMode::Grid => tr("Three clicks: a corner, the end of the front street, how deep the blocks go"),
        }
    }

    pub fn icon(self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self {
            DrawMode::Auto => Icon::AutoFix,
            DrawMode::Straight => Icon::Straighten,
            DrawMode::Curve => Icon::Arc,
            DrawMode::Compound => Icon::Route,
            DrawMode::Continuous => Icon::Line,
            DrawMode::Grid => Icon::Grid,
        }
    }
}

/// A bend tighter than this (m, along the road's middle) is too tight for a bus.
pub const BUS_RADIUS: f64 = 12.0;
/// A climb steeper than this (%) is too steep for a bus.
pub const BUS_GRADE: f64 = 10.0;
/// Roads meeting at less than this (degrees) make no good junction.
pub const LEAST_ANGLE: f64 = 30.0;

/// The road being drawn, measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    pub length: f64,
    /// Its tightest bend (m; 0: none).
    pub radius: f64,
    /// How far it turns from its start to its end (degrees, right positive).
    pub turn: f64,
    /// The angle it makes with the road it leaves or runs into (the sharper of the two).
    pub angle: Option<f64>,
    /// Its steepest stretch (%).
    pub grade: f64,
    /// Where it ends.
    pub end: DVec3,
}

impl Measures {
    /// Of a road along `pieces` with these (heights, gradients %) at their joints.
    fn of(pieces: &[Seg], joints: &[(f64, f64)], angle: Option<f64>) -> Option<Measures> {
        let last = pieces.last()?;
        let bends = || pieces.iter().filter(|s| s.radius != 0.0);
        let grade = pieces.iter().zip(joints.windows(2)).fold(0.0f64, |g, (p, j)| {
            // (between its joints a piece climbs as a cubic: steepest at an end or in its middle)
            let middle = 1.5 * (j[1].0 - j[0].0) / p.length.max(0.1) * 100.0 - 0.25 * (j[0].1 + j[1].1);
            g.max(j[0].1.abs()).max(j[1].1.abs()).max(middle.abs())
        });
        let end = last.end();
        Some(Measures {
            length: roads::total_length(pieces),
            radius: bends().map(|s| s.radius.abs()).reduce(f64::min).unwrap_or(0.0),
            turn: bends().map(|s| (s.length / s.radius).to_degrees()).sum(),
            angle,
            grade,
            end: DVec3::new(end.x, end.y, joints.last().map_or(0.0, |j| j.0)),
        })
    }

    /// What a bus could not take.
    pub fn problem(&self) -> Option<&'static str> {
        if self.radius > 0.0 && self.radius < BUS_RADIUS {
            Some(tr("Too tight a bend for a bus"))
        } else if self.grade > BUS_GRADE + 0.05 {
            Some(tr("Too steep for a bus"))
        } else if self.angle.is_some_and(|a| a < LEAST_ANGLE) {
            Some(tr("Too sharp an angle for a junction"))
        } else {
            None
        }
    }

    pub fn text(&self) -> String {
        let mut t = format!("{:.1} m", self.length);
        if self.radius > 0.0 {
            t += &format!(" · R {:.1} m · {:.0}°", self.radius, self.turn.abs());
        }
        if let Some(a) = self.angle {
            t += &format!(" · ∠ {a:.0}°");
        }
        t + &format!(" · {:.1} %", self.grade)
    }
}

impl Editor {
    /// Another of the Roads tool's own tools takes its clicks.
    fn other_road_tool(&self) -> bool {
        self.road_brush.on || self.line_tool.on || self.roundabout || self.bus_pocket || self.fork_tool || self.multi.on || self.insert_crossing.on
    }

    /// The Roads tool lays blocks.
    pub(super) fn drawing_grid(&self) -> bool {
        self.street_grid.on && !self.other_road_tool() && !self.drawing_paths()
    }

    /// The way roads are drawn now (None: another tool has the clicks).
    pub fn draw_mode(&self) -> Option<DrawMode> {
        (!self.other_road_tool()).then(|| if self.street_grid.on { DrawMode::Grid } else { self.way_to_draw })
    }

    /// Draw so from now on, in place of a roundabout, a bus bay or another of the tools.
    pub fn set_draw_mode(&mut self, m: DrawMode) {
        self.cancel();
        self.roundabout = false;
        self.bus_pocket = false;
        self.fork_tool = false;
        self.multi.on = false;
        self.insert_crossing.on = false;
        self.road_brush.on = false;
        self.line_tool.on = false;
        self.street_grid.on = m == DrawMode::Grid;
        if m != DrawMode::Grid {
            self.way_to_draw = m;
        }
    }

    /// The mode the road being drawn is drawn in: AI paths have none of their own, and
    /// numbers typed or Shift say the road's shape themselves.
    pub(super) fn bend_mode(&self) -> DrawMode {
        if self.drawing_paths() || self.straight_lock || self.typed().any() { DrawMode::Auto } else { self.way_to_draw }
    }

    /// After a road is built the next goes on from its end.
    pub(super) fn goes_on_drawing(&self) -> bool {
        self.keep_drawing || (self.way_to_draw == DrawMode::Continuous && !self.drawing_paths())
    }

    /// The next click says which way the road sets off.
    pub(super) fn wants_direction(&self) -> bool {
        matches!(self.bend_mode(), DrawMode::Curve | DrawMode::Compound) && self.road_start.is_some_and(|s| !s.1)
    }

    /// The next click says where the road ends, and one more which way it arrives there (an end
    /// of a road says that itself).
    pub(super) fn wants_arrival(&self) -> bool {
        self.bend_mode() == DrawMode::Compound && self.road_start.is_some_and(|s| s.1) && self.road_to.is_none() && self.road_snap.is_none_or(|a| a.mid.is_some())
    }

    /// The way from the road's start to the cursor, for the click that says so.
    pub(super) fn set_direction(&mut self) {
        let Some(h) = self.direction_shown() else { return };
        if let Some((a, fixed)) = self.road_start.as_mut() {
            a.heading = h;
            *fixed = true;
        }
    }

    pub(super) fn direction_shown(&self) -> Option<f64> {
        let d = self.snap_point(self.cursor?.truncate()) - self.road_start?.0.pos.truncate();
        (d.length() > 0.5).then(|| self.snap_heading(roads::heading_of(d)))
    }

    /// What the next click is for, where it is not simply the road's end.
    pub fn draw_hint(&self) -> Option<&'static str> {
        if let Some(h) = self.line_hint() {
            Some(h)
        } else if self.acts_as() != Tool::Roads || self.draw_mode().is_none_or(|m| m == DrawMode::Grid) {
            None
        } else if self.wants_direction() {
            Some(tr("Click which way the road sets off"))
        } else if self.road_to.is_some() {
            Some(tr("Click which way the road arrives"))
        } else {
            None
        }
    }

    /// An S-curve to `target`, arriving the way the cursor is seen from there.
    pub(super) fn arriving(&self, start: &Anchor, target: DVec2) -> Option<Vec<Seg>> {
        let d = self.cursor?.truncate() - target;
        if d.length() < 1.0 {
            return roads::arc_to(start.pos.truncate(), start.heading, target).map(|s| vec![s]);
        }
        roads::biarc(start.pos.truncate(), start.heading, target, self.snap_heading(roads::heading_of(d)))
            .filter(|segs| segs.iter().filter(|s| s.radius != 0.0).map(|s| (s.length / s.radius).abs()).sum::<f64>() < roads::MAX_TURN)
    }

    /// The road planned, measured (`road_measures`).
    pub(super) fn measure_plan(&mut self, assets: &mut Assets) {
        self.road_measures = None;
        if !self.show_measures || self.drawing_paths() {
            return;
        }
        let (Some(doc), Some((segs, z0, z1, end))) = (self.doc.as_ref(), self.road_plan.as_ref()) else { return };
        let (pieces, joints) = match &self.viaduct_plan {
            Some(c) => (c.pieces.clone(), c.joints.clone()),
            None => {
                let pieces = roads::split(segs, 50.0);
                let joints = self.planned_heights(assets, doc, &pieces, *z0, *z1, *end);
                (pieces, joints)
            }
        };
        let met = |a: Option<Anchor>, h: f64| {
            let d = heading_apart(self.heading_in(a?.mid?)?, h);
            Some(d.min(180.0 - d))
        };
        let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else { return };
        let angles = [met(self.road_start.map(|s| s.0), first.heading), met(*end, last.end_heading())];
        self.road_measures = Measures::of(&pieces, &joints, angles.into_iter().flatten().reduce(f64::min));
    }

    /// The measures of the road under the cursor, while there is one.
    pub fn measures(&self) -> Option<Measures> {
        self.road_measures.filter(|_| self.road_plan.is_some() && self.acts_as() == Tool::Roads)
    }

    /// The way the road sets off or arrives, as an arrow to the cursor.
    pub(super) fn direction_extras(&self, x: &mut FrameExtras, cam: &crate::camera::Camera, w: f32) {
        let from = if self.wants_direction() { self.road_start.map(|s| s.0.pos) } else { self.road_to.map(|t| t.0) };
        let (Some(from), Some(c)) = (from, self.cursor) else { return };
        let d = c.truncate() - from.truncate();
        if d.length() < 0.5 {
            return;
        }
        let h = self.snap_heading(roads::heading_of(d));
        let to = from.truncate() + roads::dir(h) * d.length();
        let to = DVec3::new(to.x, to.y, from.z.max(c.z));
        let lift = DVec3::Z * 0.4;
        dashed_line(&mut x.overlay, cam, from + lift, to + lift, w * 0.8, w as f64 * 5.0, w as f64 * 3.0, ORANGE);
        arrowhead(&mut x.overlay, to + lift, h, w as f64 * 8.0, ORANGE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::{add_spline, flat_map};

    fn drawing(mode: DrawMode, doc: Document) -> (Editor, Assets, Library) {
        let mut ed = Editor::default();
        ed.open(doc);
        ed.set_tool(Tool::Roads);
        ed.road_type = Some("Splines\\road.sli".into());
        ed.follow_ground = false;
        ed.set_draw_mode(mode);
        (ed, Assets::new(std::env::temp_dir().join("tramo-no-omsi"), std::env::temp_dir().join("tramo-no-content")), Library::default())
    }

    fn click(ed: &mut Editor, assets: &mut Assets, lib: &Library, x: f64, y: f64) {
        ed.hover_point(assets, lib, DVec3::new(x, y, 0.0));
        ed.left_press(assets, lib, false);
    }

    /// The pieces laid, in order from where the road starts.
    fn laid(ed: &Editor) -> Vec<omsi_geometry::SplineCurve> {
        let d = ed.doc.as_ref().unwrap();
        d.tiles.iter().flat_map(|(k, t)| t.tile.splines.iter().filter(|s| !s.deleted && s.id >= 100).map(|s| omsi_geometry::SplineCurve::from_map(s, tile_origin(*k)))).collect()
    }

    #[test]
    fn a_curve_is_three_clicks_and_one_undo() {
        let (mut ed, mut a, lib) = drawing(DrawMode::Curve, flat_map(1));
        click(&mut ed, &mut a, &lib, 100.0, 100.0);
        assert!(ed.draw_hint().is_some());
        // (north, then to a point as far east as north: a quarter of a circle)
        click(&mut ed, &mut a, &lib, 100.0, 130.0);
        assert!(laid(&ed).is_empty(), "the second click only says which way");
        ed.hover_point(&mut a, &lib, DVec3::new(140.0, 140.0, 0.0));
        let m = ed.measures().expect("measured while drawn");
        assert!((m.radius - 40.0).abs() < 1e-6 && (m.turn - 90.0).abs() < 1e-6 && m.grade.abs() < 1e-6, "{m:?}");
        assert_eq!(m.problem(), None);
        ed.left_press(&mut a, &lib, false);
        let c = laid(&ed);
        assert!(!c.is_empty() && c.iter().all(|c| (c.radius - 40.0).abs() < 1e-6));
        assert!(!ed.road_start_active());
        ed.undo();
        assert!(laid(&ed).is_empty());
    }

    #[test]
    fn an_s_curve_arrives_the_way_the_last_click_says() {
        let (mut ed, mut a, lib) = drawing(DrawMode::Compound, flat_map(1));
        for (x, y) in [(100.0, 100.0), (100.0, 120.0), (140.0, 180.0)] {
            click(&mut ed, &mut a, &lib, x, y);
            assert!(laid(&ed).is_empty());
        }
        click(&mut ed, &mut a, &lib, 140.0, 220.0);
        let c = laid(&ed);
        let end = c.iter().find(|c| (c.end_point().truncate() - DVec2::new(140.0, 180.0)).length() < 0.01).expect("it ends at the third click");
        assert!(roads::signed_deg(end.heading_at(end.length)).abs() < 0.1, "northwards");
        assert!(c.iter().any(|c| c.radius > 0.0) && c.iter().any(|c| c.radius < 0.0), "one bend each way");
    }

    /// A right click takes the S-curve's end back, the next one all of it.
    #[test]
    fn an_s_curve_is_taken_back_click_by_click() {
        let (mut ed, mut a, lib) = drawing(DrawMode::Compound, flat_map(1));
        for (x, y) in [(100.0, 100.0), (100.0, 120.0), (140.0, 180.0)] {
            click(&mut ed, &mut a, &lib, x, y);
        }
        ed.right_click();
        assert!(ed.road_start_active() && ed.road_to.is_none());
        ed.right_click();
        assert!(!ed.road_start_active());
    }

    #[test]
    fn continuous_goes_on_and_a_straight_from_an_end_stays_in_line() {
        let (mut ed, mut a, lib) = drawing(DrawMode::Continuous, flat_map(1));
        click(&mut ed, &mut a, &lib, 100.0, 100.0);
        click(&mut ed, &mut a, &lib, 100.0, 140.0);
        assert!(ed.road_start_active(), "on from there, with Keep drawing off");
        ed.right_click();
        let mut doc = flat_map(1);
        add_spline(&mut doc, (0, 0), 1, 100.0, 50.0, 0.0, 50.0, 0, 0);
        let (mut ed, mut a, lib) = drawing(DrawMode::Straight, doc);
        // (the type's model is not there, so its end is not caught: as if it had been)
        ed.road_start = Some((Anchor { pos: DVec3::new(100.0, 100.0, 0.0), heading: 0.0, spline: Some(((0, 0), 1, true)), ..Default::default() }, true));
        click(&mut ed, &mut a, &lib, 110.0, 150.0);
        let c = laid(&ed);
        assert!(!c.is_empty() && c.iter().all(|c| c.radius == 0.0 && roads::signed_deg(c.heading_deg).abs() < 1e-9));
    }

    #[test]
    fn what_a_bus_cannot_take_is_said() {
        let seg = Seg { start: DVec2::ZERO, heading: 0.0, length: 40.0, radius: 0.0 };
        let of = |p: Seg, z: f64, angle| Measures::of(&[p], &[(0.0, z / p.length * 100.0), (z, z / p.length * 100.0)], angle).unwrap();
        assert_eq!(of(seg, 4.0, None).problem(), None, "10 % is the most");
        assert!(of(seg, 5.0, None).problem().is_some());
        assert!(of(Seg { radius: -8.0, length: 10.0, ..seg }, 0.0, None).problem().is_some());
        assert!(of(seg, 0.0, Some(20.0)).problem().is_some());
        // (level at both ends, 3 m up between them: steepest in the middle)
        assert!((Measures::of(&[seg], &[(0.0, 0.0), (3.0, 0.0)], None).unwrap().grade - 11.25).abs() < 1e-9);
    }

    /// Another tool's tick takes the clicks from the grid, and choosing a mode takes them back.
    #[test]
    fn one_tool_has_the_clicks() {
        let (mut ed, _, _) = drawing(DrawMode::Grid, flat_map(1));
        assert!(ed.drawing_grid() && ed.draw_mode() == Some(DrawMode::Grid));
        ed.roundabout = true;
        assert!(!ed.drawing_grid() && ed.draw_mode().is_none());
        ed.set_draw_mode(DrawMode::Curve);
        assert!(!ed.roundabout && !ed.street_grid.on && ed.draw_mode() == Some(DrawMode::Curve));
    }
}
