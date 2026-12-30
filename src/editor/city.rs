//! The tools of the Easy mode that have no counterpart in OMSI's own editor: a grid of streets
//! in three clicks, and the bulldozer.

use super::*;

/// The grid of streets being laid out: its first corner, the far end of its front, its depth.
#[derive(Debug, Clone)]
pub struct StreetGrid {
    pub on: bool,
    /// About how long and how deep a block is (m), from street to street.
    pub block: (f64, f64),
    pub corners: Vec<DVec3>,
}

impl Default for StreetGrid {
    fn default() -> StreetGrid {
        StreetGrid { on: false, block: (80.0, 60.0), corners: Vec::new() }
    }
}

/// The most blocks along one side.
const MOST: f64 = 16.0;
/// A grid's side shorter than this is a slip of the hand.
const LEAST: f64 = 20.0;

/// The streets of a grid, each from one crossing to the next, round the block at the grid's own
/// corners (a road that turns, not two that end there). `a` to `b` is its front, `c` how deep it
/// goes, on either side. The blocks come out alike, as near to `block` as fits.
pub fn grid_streets(a: DVec2, b: DVec2, c: DVec2, block: (f64, f64)) -> Vec<Vec<DVec2>> {
    let front = b - a;
    let length = front.length();
    if length < LEAST {
        return Vec::new();
    }
    let along = front / length;
    let across = DVec2::new(-along.y, along.x);
    let deep = (c - a).dot(across);
    if deep.abs() < LEAST {
        return vec![vec![a, b]];
    }
    let count = |side: f64, block: f64| (side.abs() / block.max(LEAST)).round().clamp(1.0, MOST) as i32;
    let (nx, ny) = (count(length, block.0), count(deep, block.1));
    let at = |(x, y): (i32, i32)| a + along * (length * x as f64 / nx as f64) + across * (deep * y as f64 / ny as f64);
    if (nx, ny) == (1, 1) {
        // (one block: a street all round it, closed in the middle of its front)
        let middle = a.lerp(b, 0.5);
        return vec![vec![middle, at((1, 0)), at((1, 1)), at((0, 1)), at((0, 0)), middle]];
    }
    let corner = |(x, y): (i32, i32)| (x == 0 || x == nx) && (y == 0 || y == ny);
    let mut out = Vec::new();
    for from in (0..=ny).flat_map(|y| (0..=nx).map(move |x| (x, y))).filter(|n| !corner(*n)) {
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let (mut n, mut d) = (from, (dx, dy));
            let mut nodes = vec![from];
            loop {
                n = (n.0 + d.0, n.1 + d.1);
                if !(0..=nx).contains(&n.0) || !(0..=ny).contains(&n.1) {
                    nodes.clear();
                    break;
                }
                nodes.push(n);
                if !corner(n) {
                    break;
                }
                // (round the corner: the one other way from it)
                d = if d.0 != 0 { (0, if n.1 == 0 { 1 } else { -1 }) } else { (if n.0 == 0 { 1 } else { -1 }, 0) };
            }
            // (each street is met from both its ends: taken once)
            if nodes.len() > 1 && nodes[0] < nodes[nodes.len() - 1] {
                out.push(nodes.into_iter().map(at).collect());
            }
        }
    }
    out
}

impl Editor {
    /// Where a corner of the grid goes: onto the road beside the cursor, else to the snapping
    /// grid. A front that nearly follows (or crosses) the road it starts from does so.
    fn grid_corner(&self, assets: &mut Assets) -> Option<DVec3> {
        let c = self.cursor?;
        let p = self.snap_point(c.truncate());
        let on_road = |assets: &mut Assets, p: DVec2| self.snap_anchor(assets, p, 8.0).map(|a| a.0);
        match self.street_grid.corners[..] {
            [] => Some(on_road(assets, p).map(|a| a.pos).unwrap_or(DVec3::new(p.x, p.y, c.z))),
            [a] => {
                let d = p - a.truncate();
                let heading = roads::heading_of(d);
                let road = on_road(assets, a.truncate()).and_then(|r| r.mid.map_or(Some(r.heading), |m| self.heading_in(m)));
                let straight = road.map(|h| h + ((heading - h) / 90.0).round() * 90.0).filter(|h| ((heading - h + 540.0).rem_euclid(360.0) - 180.0).abs() < 8.0);
                let e = a.truncate() + roads::dir(straight.unwrap_or(heading)) * d.length();
                Some(DVec3::new(e.x, e.y, c.z))
            }
            _ => Some(DVec3::new(p.x, p.y, c.z)),
        }
    }

    /// The streets as they would be laid now, to show them.
    pub fn grid_preview(&self, assets: &mut Assets) -> Vec<Vec<DVec2>> {
        let g = &self.street_grid;
        let Some(next) = self.grid_corner(assets).map(|c| c.truncate()) else { return Vec::new() };
        match g.corners[..] {
            [a] => vec![vec![a.truncate(), next]],
            [a, b] => grid_streets(a.truncate(), b.truncate(), next, g.block),
            _ => Vec::new(),
        }
    }

    /// A click of the grid tool: a corner, the end of the front, and with the third the streets.
    pub(super) fn grid_click(&mut self, assets: &mut Assets) {
        let Some(rel) = self.road_type.clone() else {
            self.toast(tr("Pick a road type in the catalogue first", "Сначала выберите тип дороги в каталоге"));
            return;
        };
        let Some(at) = self.grid_corner(assets) else { return };
        if self.street_grid.corners.len() < 2 {
            let near = self.street_grid.corners.first().is_some_and(|a| (at - *a).truncate().length() < LEAST);
            if near {
                self.toast(tr("Click farther away: a block needs at least 20 m", "Щёлкните дальше: кварталу нужно хотя бы 20 м"));
            } else {
                self.street_grid.corners.push(at);
            }
            return;
        }
        let corners = std::mem::take(&mut self.street_grid.corners);
        let streets = grid_streets(corners[0].truncate(), corners[1].truncate(), at.truncate(), self.street_grid.block);
        self.build_grid(assets, &streets, &rel);
    }

    /// The streets built with a junction at each crossing, one step to undo.
    pub fn build_grid(&mut self, assets: &mut Assets, streets: &[Vec<DVec2>], rel: &str) -> (usize, usize) {
        use crate::osm::{Class, Road};
        let list: Vec<Road> = streets.iter().map(|s| Road { class: Class::Street, oneway: false, points: s.clone() }).collect();
        let mark = self.history.mark();
        let (built, junctions) = self.build_osm(assets, &list, &[(Class::Street, rel.to_string())], None);
        if built == 0 {
            self.error(tr("No street fits there: the grid lies off the map, or on roads already there", "Улицы туда не помещаются: сетка вне карты или на уже построенных дорогах"));
            return (0, 0);
        }
        self.history.merge_since(mark, tr("Grid of streets", "Сетка улиц"));
        self.toast(format!("{} {built} · {} {junctions}", tr("Roads built:", "Дорог построено:"), tr("junctions:", "перекрёстков:")));
        (built, junctions)
    }

    /// What the bulldozer would take away: the thing under the cursor, a road from one junction
    /// to the next.
    pub fn doomed(&self) -> Vec<Sel> {
        if !self.bulldozer {
            return Vec::new();
        }
        match self.hover {
            Some(Sel::Spline(k, id)) => self.whole_road(k, id),
            Some(Sel::Object(k, id)) if self.junction_plate(k, id) => Vec::new(),
            Some(s) => vec![s],
            None => Vec::new(),
        }
    }

    fn junction_plate(&self, k: TileKey, id: i64) -> bool {
        self.doc.as_ref().and_then(|d| crate::selection::any_object(d, k, id)).is_some_and(|o| is_own_junction(&o.file))
    }

    pub(super) fn bulldoze(&mut self) {
        let gone = self.doomed();
        if gone.is_empty() {
            if self.hover.is_some() {
                self.toast(tr("A junction goes with its roads: take away one of them", "Перекрёсток исчезает вместе с дорогами: уберите одну из них"));
            }
            return;
        }
        self.set_selection(gone);
        self.delete_selected();
        self.hover = None;
    }

    pub(super) fn city_extras(&self, x: &mut FrameExtras, cam: &crate::camera::Camera, assets: &mut Assets, w: f32) {
        let Some(doc) = self.doc.as_ref() else { return };
        const RED: [f32; 4] = [0.95, 0.25, 0.2, 0.85];
        for s in self.doomed() {
            match s {
                Sel::Spline(k, id) => {
                    let Some(s) = doc.spline(k, id) else { continue };
                    let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(k));
                    let n = (s.length / 4.0).ceil().max(1.0) as usize;
                    let pts: Vec<DVec3> = (0..=n).map(|i| c.point_at(s.length * i as f64 / n as f64) + DVec3::Z * 0.3).collect();
                    ribbon(&mut x.overlay, cam, &pts, w * 3.0, RED);
                }
                Sel::Object(..) | Sel::Attached(..) => {
                    if let Some(o) = crate::selection::origin_of(doc, s) {
                        let at = DVec3::new(o.pos.x, o.pos.y, doc.ground(o.pos) + 0.3);
                        disc(&mut x.overlay, cam, at, w * 4.0, RED);
                    }
                }
            }
        }
        if self.street_grid.on && self.acts_as() == Tool::Roads && self.cursor_in_view {
            const STREET: [f32; 4] = [0.97, 0.5, 0.2, 0.9];
            for street in self.grid_preview(assets) {
                let mut pts: Vec<DVec3> = Vec::new();
                for s in crate::osm::segments(&street, crate::osm::Class::Street) {
                    let c = s.curve();
                    let n = (s.length / 5.0).ceil().max(1.0) as usize;
                    pts.extend((0..=n).map(|i| {
                        let p = c.point_at(s.length * i as f64 / n as f64).truncate();
                        DVec3::new(p.x, p.y, doc.ground(p) + 0.4)
                    }));
                }
                ribbon(&mut x.overlay, cam, &pts, w * 1.6, STREET);
            }
            let corner = self.grid_corner(assets);
            for c in self.street_grid.corners.iter().copied().chain(corner) {
                disc(&mut x.overlay, cam, c + DVec3::Z * 0.5, w * 2.0, STREET);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::{add_object, add_spline, flat_map};

    fn length(s: &[Vec<DVec2>]) -> f64 {
        s.iter().flat_map(|r| r.windows(2)).map(|w| (w[1] - w[0]).length()).sum()
    }

    #[test]
    fn a_grid_has_a_street_on_every_side_of_every_block() {
        let s = grid_streets(DVec2::ZERO, DVec2::new(240.0, 0.0), DVec2::new(10.0, 120.0), (80.0, 60.0));
        // 3 blocks by 2: 3 rows of 240 m and 4 columns of 120 m, none twice; 17 sides, 4 pairs of
        // them one street round a corner
        assert!((length(&s) - (3.0 * 240.0 + 4.0 * 120.0)).abs() < 1e-6);
        assert_eq!(s.len(), 17 - 4);
        assert_eq!(s.iter().filter(|r| r.len() == 3).count(), 4);
        // (on the other side of the front too)
        let down = grid_streets(DVec2::ZERO, DVec2::new(240.0, 0.0), DVec2::new(10.0, -120.0), (80.0, 60.0));
        assert_eq!(down.len(), s.len());
        assert!(down.iter().flatten().all(|p| p.y < 1e-6));
    }

    #[test]
    fn small_and_huge_grids() {
        let grid = |x: f64, y: f64| grid_streets(DVec2::ZERO, DVec2::new(x, 0.0), DVec2::new(0.0, y), (80.0, 60.0));
        assert_eq!(grid(100.0, 3.0).len(), 1, "no depth: one street");
        assert!(grid(3.0, 90.0).is_empty(), "no length: none");
        let one = grid(80.0, 60.0);
        assert!(one.len() == 1 && (length(&one) - 280.0).abs() < 1e-6 && one[0].first() == one[0].last(), "one block: a street round it");
        // two blocks in a row: a street round each end and the one between
        assert_eq!((grid(160.0, 60.0).len(), grid(80.0, 120.0).len()), (3, 3));
        assert!((length(&grid(1e5, 1e5)) - 2.0 * 17.0 * 1e5).abs() < 1.0, "never more than sixteen blocks a side");
    }

    #[test]
    fn the_bulldozer_takes_what_is_under_it_and_undo_brings_it_back() {
        let mut doc = flat_map(1);
        add_object(&mut doc, (0, 0), 1, 150.0, 150.0);
        add_object(&mut doc, (0, 0), 2, 90.0, 90.0);
        add_spline(&mut doc, (0, 0), 3, 50.0, 50.0, 0.0, 40.0, 0, 4);
        add_spline(&mut doc, (0, 0), 4, 50.0, 90.0, 0.0, 40.0, 3, 0);
        let mut ed = Editor::default();
        ed.open(doc);
        ed.bulldozer = true;
        ed.hover = Some(Sel::Object((0, 0), 1));
        ed.bulldoze();
        assert_eq!(ed.doc.as_ref().unwrap().tiles[&(0, 0)].tile.objects.len(), 1);
        ed.hover = Some(Sel::Spline((0, 0), 4));
        ed.bulldoze();
        let doc = ed.doc.as_ref().unwrap();
        assert!(doc.spline((0, 0), 3).is_none() && doc.spline((0, 0), 4).is_none(), "the whole road goes");
        ed.undo();
        assert!(ed.doc.as_ref().unwrap().spline((0, 0), 3).is_some());
        // (nothing under it: nothing happens)
        ed.hover = None;
        ed.bulldoze();
        assert!(ed.doc.as_ref().unwrap().spline((0, 0), 4).is_some());
    }

    /// Streets laid as a grid meet in junctions, and one undo takes the whole grid away.
    #[test]
    fn a_grid_is_built_with_its_junctions_as_one_step() {
        let content = std::env::temp_dir().join(format!("grid-test-{}", std::process::id()));
        std::fs::create_dir_all(content.join("Splines/T")).unwrap();
        std::fs::write(
            content.join("Splines/T/street.sli"),
            "[texture]\r\na.bmp\r\n\r\n[profile]\r\n0\r\n[profilepnt]\r\n-4\r\n0\r\n0\r\n0.1\r\n[profilepnt]\r\n4\r\n0\r\n1\r\n0.1\r\n\r\n[path]\r\n0\r\n-2\r\n0\r\n3.5\r\n1\r\n\r\n[path]\r\n0\r\n2\r\n0\r\n3.5\r\n0\r\n",
        )
        .unwrap();
        let mut assets = Assets::new(std::env::temp_dir().join("openmapper-no-omsi"), content.clone());
        let mut ed = Editor::default();
        ed.open(flat_map(1));
        ed.content_dir = Some(content.clone());
        let streets = grid_streets(DVec2::new(60.0, 60.0), DVec2::new(220.0, 60.0), DVec2::new(60.0, 180.0), (80.0, 60.0));
        let (built, junctions) = ed.build_grid(&mut assets, &streets, "Splines\\T\\street.sli");
        assert_eq!(built, streets.len());
        assert_eq!(junctions, 5, "the middle and the sides' middles; the corners are bends");
        assert!(ed.history.can_undo());
        ed.undo();
        let doc = ed.doc.as_ref().unwrap();
        assert!(doc.tiles.values().all(|t| t.tile.splines.iter().all(|s| s.deleted) && t.tile.objects.is_empty()), "one undo takes all of it");
        let _ = std::fs::remove_dir_all(&content);
    }
}
