//! The Roads tool's brush over roads that are there: a click changes the piece pointed at, a
//! drag only the stretch gone over (cut out of its road), to the road type chosen, or puts the
//! cover on the pieces or takes it off. One undo step a stroke.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Change {
    /// The road type chosen in the catalogue.
    #[default]
    Type,
    Cover,
    Uncover,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RoadBrush {
    pub on: bool,
    pub change: Change,
    /// Another of the Roads tool's tools was on when its options were last drawn.
    pub others_were: bool,
    /// Where the button went down: the piece, and how far along it.
    from: Option<(TileKey, i64, f64)>,
}

/// A part of a road piece: from one distance along it to another.
type Part = (TileKey, i64, f64, f64);

/// An end of a stretch this near (m) to the end of its piece is put there: no slivers are cut.
const SLIVER: f64 = 2.0;
/// The most pieces a stroke follows from where it began.
const FAR: usize = 200;

/// The way along the linked pieces from one place on a road to another, the shorter one where
/// there are two (a ring). None: the two are not on one road.
fn stretch(doc: &Document, a: (TileKey, i64, f64), b: (TileKey, i64, f64)) -> Option<Vec<Part>> {
    if a.1 == b.1 {
        return Some(vec![(a.0, a.1, a.2.min(b.2), a.2.max(b.2))]);
    }
    let first = doc.spline(a.0, a.1)?;
    let length = |v: &Vec<Part>| v.iter().map(|p| p.3 - p.2).sum::<f64>();
    let walk = |on: bool| -> Option<Vec<Part>> {
        let mut out = vec![if on { (a.0, a.1, a.2, first.length) } else { (a.0, a.1, 0.0, a.2) }];
        let (mut cur, mut next) = (a.1, if on { first.next_id } else { first.prev_id });
        for _ in 0..FAR {
            let (k, n) = doc.find_spline(next)?;
            // (linked start to start or end to end, a piece runs the other way)
            let forward = n.prev_id == cur;
            if (!forward && n.next_id != cur) || n.id == a.1 {
                return None;
            }
            if n.id == b.1 {
                out.push(if forward { (k, n.id, 0.0, b.2) } else { (k, n.id, b.2, n.length) });
                return Some(out);
            }
            out.push((k, n.id, 0.0, n.length));
            (cur, next) = (n.id, if forward { n.next_id } else { n.prev_id });
        }
        None
    };
    [walk(true), walk(false)].into_iter().flatten().min_by(|x, y| length(x).total_cmp(&length(y)))
}

impl Editor {
    /// The brush on or off; on, it takes the clicks from the Roads tool's other tools.
    pub fn set_road_brush(&mut self, on: bool) {
        self.set_draw_mode(self.way_to_draw);
        self.road_brush.on = on;
    }

    pub(super) fn brushing_roads(&self) -> bool {
        self.road_brush.on && self.acts_as() == Tool::Roads && !self.drawing_paths()
    }

    /// The road the brush would change at `p`: one drawn there, a track where the type chosen
    /// is one, else a street.
    fn road_to_brush(&self, assets: &mut Assets, p: DVec2) -> Option<(TileKey, i64, f64)> {
        let doc = self.doc.as_ref()?;
        let track = self.road_brush.change == Change::Type && self.drawing_track(assets);
        let mut best: Option<(f64, (TileKey, i64, f64))> = None;
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            for s in t.tile.splines.iter().filter(|s| !s.deleted && s.length > 1e-3) {
                if !roads::can_reach(org + DVec2::new(s.pos[0], s.pos[1]), s.length, p, 30.0) {
                    continue;
                }
                let Some(m) = assets.spline(&s.file).filter(|m| m.joinable() && m.is_track() == track) else { continue };
                let Some((at, _)) = selection::on_spline(s, org, p) else { continue };
                // (the distance itself: past its end a piece is not under the cursor, however
                // little to the side of its line that is)
                let d = (omsi_geometry::SplineCurve::from_map(s, org).point_at(at).truncate() - p).length();
                if d <= m.half_width as f64 + 0.5 && best.is_none_or(|b| d < b.0) {
                    best = Some((d, (*k, s.id, at)));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// What a stroke ending at the cursor changes; `dragged`: it was pulled along a road, else
    /// the whole piece is meant.
    fn brushed(&self, assets: &mut Assets, dragged: bool) -> Vec<Part> {
        let Some(doc) = self.doc.as_ref() else { return Vec::new() };
        let here = self.cursor.and_then(|c| self.road_to_brush(assets, c.truncate()));
        let whole = |(k, id, _): (TileKey, i64, f64)| doc.spline(k, id).map(|s| vec![(k, id, 0.0, s.length)]).unwrap_or_default();
        let (from, to) = match (self.road_brush.from, here) {
            (Some(a), Some(b)) if dragged => (a, b),
            (Some(_), None) if dragged => return Vec::new(),
            (a, b) => return a.or(b).map(whole).unwrap_or_default(),
        };
        let mut parts = stretch(doc, from, to).unwrap_or_default();
        parts.retain_mut(|p| {
            let length = doc.spline(p.0, p.1).map_or(0.0, |s| s.length);
            if p.2 < SLIVER {
                p.2 = 0.0;
            }
            if p.3 > length - SLIVER {
                p.3 = length;
            }
            p.3 - p.2 >= SLIVER || (p.2 == 0.0 && p.3 == length)
        });
        parts
    }

    /// The brush has been pulled from where it was put down.
    fn brush_pulled(&self) -> bool {
        let Some(((k, id, at), c)) = self.road_brush.from.zip(self.cursor) else { return false };
        let Some(s) = self.doc.as_ref().and_then(|d| d.spline(k, id)) else { return false };
        (omsi_geometry::SplineCurve::from_map(s, tile_origin(k)).point_at(at).truncate() - c.truncate()).length() > 10.0
    }

    pub(super) fn brush_press(&mut self, assets: &mut Assets) {
        if self.road_brush.change == Change::Type && self.road_type.is_none() {
            self.toast(tr("Pick a road type in the catalogue first"));
            return;
        }
        self.road_brush.from = self.cursor.and_then(|c| self.road_to_brush(assets, c.truncate()));
        if self.road_brush.from.is_none() {
            self.toast(tr("Point at a road"));
        }
    }

    /// The stroke called off (a right click): true when there was one.
    pub(super) fn brush_back(&mut self) -> bool {
        self.road_brush.from.take().is_some()
    }

    pub(super) fn brush_release(&mut self, assets: &mut Assets) {
        if self.road_brush.from.is_none() {
            return;
        }
        let parts = self.brushed(assets, self.brush_pulled());
        self.road_brush.from = None;
        match (self.road_brush.change, self.road_type.clone()) {
            (Change::Type, Some(rel)) => {
                self.brush_type(assets, &parts, &rel);
            }
            (Change::Type, None) => {}
            (c, _) => {
                // (the cover is a type of its own for a whole piece: the app has the folders
                // to write it into)
                self.set_selection(parts.iter().map(|p| Sel::Spline(p.0, p.1)).collect());
                self.cover_request = Some(c == Change::Cover);
            }
        }
    }

    /// These parts of roads given type `rel`, cut out of their pieces; the junctions they come
    /// into are made again for the new type, and where the width changes a taper joins the two
    /// (with Auto-Adapt). How many pieces.
    fn brush_type(&mut self, assets: &mut Assets, parts: &[Part], rel: &str) -> usize {
        let Some(doc) = self.doc.as_ref() else { return 0 };
        let parts: Vec<Part> = parts.iter().filter(|p| doc.spline(p.0, p.1).is_some_and(|s| !s.file.eq_ignore_ascii_case(rel))).copied().collect();
        if parts.is_empty() {
            self.toast(tr("It is of that road type already"));
            return 0;
        }
        // (its width is asked for below)
        assets.spline_wait(rel, 1000);
        self.history.begin(tr("Change road type"));
        self.history.touch_global(doc);
        for p in &parts {
            self.history.touch_tile(doc, p.0);
            if let Some(s) = doc.spline(p.0, p.1) {
                for (k, _) in [s.prev_id, s.next_id].into_iter().filter_map(|n| doc.find_spline(n)) {
                    self.history.touch_tile(doc, k);
                }
            }
        }
        let Some(doc) = self.doc.as_mut() else { return 0 };
        let mut made: Vec<(TileKey, i64)> = Vec::new();
        for (k, id, from, to) in parts {
            if doc.spline(k, id).is_some_and(|s| to < s.length) {
                doc.split_spline(k, id, to);
            }
            let id = if from > 0.0 { doc.split_spline(k, id, from).unwrap_or(id) } else { id };
            let Some(t) = doc.tiles.get_mut(&k) else { continue };
            if let Some(s) = t.tile.splines.iter_mut().find(|s| s.id == id && !s.deleted) {
                s.file = rel.to_string();
                made.push((k, id));
            }
            t.touch_content();
        }
        // (the walls and end pieces of a cover or a viaduct go with their type)
        let ids = crate::road_cover::with_linked(doc, &made.iter().map(|m| m.1).collect::<Vec<_>>());
        crate::road_cover::recap(doc, &mut self.history, &ids);
        let sels: Vec<Sel> = made.iter().map(|m| Sel::Spline(m.0, m.1)).collect();
        let junctions = self.junctions_at_ends(&sels);
        self.pending_rebuild.extend(junctions);
        if self.auto_adapt {
            let doc = self.doc.as_ref().unwrap();
            let outer: Vec<(TileKey, i64, bool)> = made
                .iter()
                .flat_map(|&(k, id)| {
                    let links = doc.spline(k, id).map(|s| [(s.prev_id, false), (s.next_id, true)]);
                    links.into_iter().flatten().filter(|l| l.0 != 0 && !made.iter().any(|m| m.1 == l.0)).map(move |l| (k, id, l.1))
                })
                .collect();
            self.adapt_joints(assets, outer);
        }
        self.finish_step();
        self.toast(format!("{} {}", tr("Road pieces changed:"), made.len()));
        made.len()
    }

    /// The stretch the brush would change, lit over the road.
    pub(super) fn brush_extras(&self, x: &mut FrameExtras, assets: &mut Assets) {
        let Some(doc) = self.doc.as_ref().filter(|_| self.brushing_roads() && self.cursor_in_view) else { return };
        for (k, id, from, to) in self.brushed(assets, self.brush_pulled()) {
            let Some(s) = doc.spline(k, id) else { continue };
            let same = self.road_brush.change == Change::Type && self.road_type.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(&s.file));
            let half = assets.spline(&s.file).map_or(4.0, |m| m.half_width as f64);
            let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(k));
            let n = ((to - from) / 2.0).ceil().max(1.0) as usize;
            let pts: Vec<DVec3> = (0..=n).map(|i| c.point_at(from + (to - from) * i as f64 / n as f64) + DVec3::Z * 0.3).collect();
            band(&mut x.overlay, &pts, half * 2.0, if same { [0.6, 0.6, 0.6, 0.35] } else { [0.97, 0.5, 0.2, 0.45] });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::{add_spline, flat_map};

    const K: TileKey = (0, 0);

    fn street(half: f64) -> String {
        format!("[texture]\r\na.bmp\r\n\r\n[profile]\r\n0\r\n[profilepnt]\r\n-{half}\r\n0\r\n0\r\n0.1\r\n[profilepnt]\r\n{half}\r\n0\r\n1\r\n0.1\r\n\r\n[path]\r\n0\r\n-2\r\n0\r\n3.5\r\n1\r\n\r\n[path]\r\n0\r\n2\r\n0\r\n3.5\r\n0\r\n")
    }

    /// Two pieces of a road going north from y = 50 to 90 and to 130, and another type as wide.
    fn world(name: &str) -> (Editor, Assets, Library) {
        let roots = crate::doc::tests::scratch(name);
        std::fs::create_dir_all(roots.content.join("Splines")).unwrap();
        for f in ["road.sli", "new.sli"] {
            std::fs::write(roots.content.join("Splines").join(f), street(4.0)).unwrap();
        }
        let mut assets = Assets::new(roots.omsi.clone(), roots.content.clone());
        for f in ["Splines\\road.sli", "Splines\\new.sli"] {
            assets.spline_wait(f, 5000).expect("it loads");
        }
        let mut doc = flat_map(1);
        add_spline(&mut doc, K, 1, 100.0, 50.0, 0.0, 40.0, 0, 2);
        add_spline(&mut doc, K, 2, 100.0, 90.0, 0.0, 40.0, 1, 0);
        let mut ed = Editor::default();
        ed.open(doc);
        ed.set_tool(Tool::Roads);
        ed.road_type = Some("Splines\\new.sli".into());
        ed.set_road_brush(true);
        (ed, assets, Library::default())
    }

    fn stroke(ed: &mut Editor, a: &mut Assets, lib: &Library, from: f64, to: f64) {
        ed.hover_point(a, lib, DVec3::new(101.0, from, 0.0));
        ed.left_press(a, lib, false);
        ed.hover_point(a, lib, DVec3::new(101.0, to, 0.0));
        ed.left_release(a, lib, from != to);
    }

    /// (from, to, new type) of each piece, northwards.
    fn pieces(ed: &Editor) -> Vec<(i64, i64, bool)> {
        let t = &ed.doc.as_ref().unwrap().tiles[&K].tile;
        let mut v: Vec<_> = t.splines.iter().filter(|s| !s.deleted).map(|s| (s.pos[1].round() as i64, (s.pos[1] + s.length).round() as i64, s.file.contains("new"))).collect();
        v.sort();
        v
    }

    #[test]
    fn a_click_changes_the_piece_pointed_at_and_nothing_else() {
        let (mut ed, mut a, lib) = world("brush-click");
        stroke(&mut ed, &mut a, &lib, 110.0, 110.0);
        assert_eq!(pieces(&ed), [(50, 90, false), (90, 130, true)]);
        ed.undo();
        assert_eq!(pieces(&ed), [(50, 90, false), (90, 130, false)]);
    }

    #[test]
    fn a_drag_changes_only_the_stretch_gone_over() {
        let (mut ed, mut a, lib) = world("brush-drag");
        stroke(&mut ed, &mut a, &lib, 70.0, 110.0);
        assert_eq!(pieces(&ed), [(50, 70, false), (70, 90, true), (90, 110, true), (110, 130, false)]);
        // (still one road: each piece linked to the next)
        let doc = ed.doc.as_ref().unwrap();
        let t = &doc.tiles[&K].tile;
        for s in t.splines.iter().filter(|s| !s.deleted && s.next_id != 0) {
            assert_eq!(doc.find_spline(s.next_id).unwrap().1.prev_id, s.id);
        }
        ed.undo();
        assert_eq!(pieces(&ed), [(50, 90, false), (90, 130, false)], "one undo for the stroke");
        // the other way along the road, and with no sliver left at the joint
        stroke(&mut ed, &mut a, &lib, 110.0, 89.0);
        assert_eq!(pieces(&ed), [(50, 90, false), (90, 110, true), (110, 130, false)]);
    }

    #[test]
    fn a_stroke_called_off_or_beside_the_road_changes_nothing() {
        let (mut ed, mut a, lib) = world("brush-off");
        ed.hover_point(&mut a, &lib, DVec3::new(100.0, 70.0, 0.0));
        ed.left_press(&mut a, &lib, false);
        assert!(!ed.right_click());
        ed.left_release(&mut a, &lib, false);
        ed.hover_point(&mut a, &lib, DVec3::new(140.0, 70.0, 0.0));
        ed.left_press(&mut a, &lib, false);
        ed.left_release(&mut a, &lib, false);
        assert_eq!(pieces(&ed), [(50, 90, false), (90, 130, false)]);
        assert!(!ed.road_start_active(), "the brush draws no road");
    }
}
