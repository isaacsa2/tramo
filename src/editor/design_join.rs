//! A design laid beside roads that are there already: land added to a map that was generated is
//! generated too, and its streets run on from the old ones. The design covers a strip of the old
//! land as well (so that a street crossing the border is the same street on both sides), but only
//! what the old land lacks is laid; the ends are brought together and linked.

use super::*;
use std::collections::HashSet;
use tramo_roadnet as rn;

/// How far into the old land a street is still laid where it has none (m): one that ended just
/// before the border, left out when the old land was made.
const BACK: f64 = 45.0;

/// The roads of the old land near the new, and which tiles are new.
pub(super) struct Beside {
    only: HashSet<TileKey>,
    /// Points along the old roads (every 2 m), by cells of 4 m, each with the road's heading.
    axis: std::collections::HashMap<(i64, i64), Vec<(DVec2, f64)>>,
}

fn cell(p: DVec2) -> (i64, i64) {
    ((p.x / 4.0).floor() as i64, (p.y / 4.0).floor() as i64)
}

/// The angle between two lines (0 to 90 degrees), whichever way each runs.
fn between(a: f64, b: f64) -> f64 {
    let d = roads::signed_deg(a - b).abs();
    d.min(180.0 - d)
}

impl Beside {
    pub(super) fn new(doc: &Document, assets: &mut Assets, only: &HashSet<TileKey>) -> Beside {
        let mut b = Beside { only: only.clone(), axis: Default::default() };
        for (k, t) in &doc.tiles {
            if only.contains(k) || !(-1..=1).any(|x| (-1..=1).any(|y| only.contains(&(k.0 + x, k.1 + y)))) {
                continue;
            }
            for s in t.tile.splines.iter().filter(|s| !s.deleted) {
                if !assets.spline_wait(&s.file, 2000).is_some_and(|m| crate::cjunction::map::is_road(&m)) {
                    continue;
                }
                let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(*k));
                let n = (s.length / 2.0).ceil().max(1.0) as usize;
                for i in 0..=n {
                    let at = s.length * i as f64 / n as f64;
                    let p = c.point_at(at).truncate();
                    if b.near_new(p, BACK + 10.0) {
                        b.axis.entry(cell(p)).or_default().push((p, c.heading_at(at)));
                    }
                }
            }
        }
        b
    }

    fn near_new(&self, p: DVec2, within: f64) -> bool {
        [(0.0, 0.0), (within, 0.0), (-within, 0.0), (0.0, within), (0.0, -within)].iter().any(|(x, y)| self.only.contains(&tile_of(p + DVec2::new(*x, *y))))
    }

    /// Whether the old land has a road running this way here.
    fn covered(&self, p: DVec2, heading: f64) -> bool {
        let (cx, cy) = cell(p);
        (-1..=1).any(|x| (-1..=1).any(|y| self.axis.get(&(cx + x, cy + y)).is_some_and(|v| v.iter().any(|(q, h)| q.distance(p) < 3.0 && between(*h, heading) < 30.0))))
    }

    /// Whether a street running `heading` is laid at `p`: on the new land, and on the old by its
    /// border where there is no road.
    pub(super) fn lays(&self, doc: &Document, p: DVec2, heading: f64) -> bool {
        let k = tile_of(p);
        self.only.contains(&k) || (doc.tiles.contains_key(&k) && self.near_new(p, BACK) && !self.covered(p, heading))
    }

    pub(super) fn is_new(&self, p: DVec2) -> bool {
        self.only.contains(&tile_of(p))
    }

    /// The free road end of the old land nearest `p` whose road leaves it along `out`: up to
    /// `reach` m from it along the road, and in line with it.
    pub(super) fn old_end(&self, doc: &Document, assets: &mut Assets, p: DVec2, out: f64, reach: f64) -> Option<((TileKey, i64, bool), DVec3)> {
        let mut best: Option<(f64, (TileKey, i64, bool), DVec3)> = None;
        let c = tile_of(p);
        for k in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y))) {
            if self.only.contains(&k) {
                continue;
            }
            let Some(t) = doc.tiles.get(&k) else { continue };
            for s in t.tile.splines.iter().filter(|s| !s.deleted && (s.prev_id == 0 || s.next_id == 0)) {
                let start = tile_origin(k) + DVec2::new(s.pos[0], s.pos[1]);
                if start.distance(p) > s.length + reach + 3.0 {
                    continue;
                }
                for at_end in [false, true] {
                    if if at_end { s.next_id } else { s.prev_id } != 0 {
                        continue;
                    }
                    let Some((q, h)) = crate::cjunction::map::end_of(doc, k, s.id, at_end) else { continue };
                    let v = q.truncate() - p;
                    let (along, off) = (v.dot(roads::dir(out)).abs(), v.dot(roads::right(out)).abs());
                    if along > reach || off > 2.5 || roads::signed_deg(h - out).abs() > 25.0 {
                        continue;
                    }
                    let score = off + along * 0.25;
                    if best.as_ref().is_none_or(|b| score < b.0) && assets.spline_wait(&s.file, 2000).is_some_and(|m| crate::cjunction::map::is_road(&m)) {
                        best = Some((score, (k, s.id, at_end), q));
                    }
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// Whether some road of the junction is laid now: one on the old land is then built anew
    /// with all its arms.
    pub(super) fn touches(&self, doc: &Document, j: &rn::junction::Junction) -> bool {
        self.is_new(j.centre) || (doc.tiles.contains_key(&tile_of(j.centre)) && j.arms.iter().any(|a| self.lays(doc, a.end_frame(j.centre).at + roads::dir(a.heading) * 1.0, a.heading)))
    }
}

/// The junctions Tramo made on the old land that a junction built now takes the place of.
pub(super) fn replaced(doc: &Document, beside: &Beside, j: &rn::junction::Junction) -> Vec<(TileKey, i64)> {
    let reach = j.arms.iter().map(|a| a.reach).fold(f64::MAX, f64::min).clamp(4.0, 60.0) * 0.8;
    let c = tile_of(j.centre);
    (-1..=1)
        .flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y)))
        .filter(|k| !beside.only.contains(k))
        .filter_map(|k| Some((k, doc.tiles.get(&k)?)))
        .flat_map(|(k, t)| t.tile.objects.iter().map(move |o| (k, o)))
        .filter(|(k, o)| crate::cjunction::is_creator_object(&o.file) && (tile_origin(*k) + DVec2::new(o.pos[0], o.pos[1])).distance(j.centre) < reach.max(6.0))
        .map(|(k, o)| (k, o.id))
        .collect()
}

/// The end `new` of a street laid now brought to the old road's end `old` and linked with it,
/// the markings running on over the joint. Whether it went.
pub(super) fn join(doc: &mut Document, new: (TileKey, i64, bool), old: (TileKey, i64, bool)) -> bool {
    use crate::cjunction::map::{end_of, link, snap_end};
    let Some((to, out)) = end_of(doc, old.0, old.1, old.2) else { return false };
    // (into the old road: against the way it leaves its end)
    if let Err(e) = snap_end(doc, new, to.truncate(), to.z, out, None) {
        log::info!("new street not joined at ({:.0}, {:.0}): {e}", to.x, to.y);
        return false;
    }
    // (bringing it there may have laid a piece on its end: that piece is the end now)
    let Some(end) = new_end(doc, new, to.truncate()) else { return false };
    link(doc, (end.0, end.1), end.2, old.1);
    link(doc, (old.0, old.1), old.2, end.1);
    run_on(doc, old, end);
    true
}

fn new_end(doc: &Document, was: (TileKey, i64, bool), p: DVec2) -> Option<(TileKey, i64, bool)> {
    let c = was.0;
    (-1..=1).flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y))).find_map(|k| {
        let t = doc.tiles.get(&k)?;
        t.tile.splines.iter().rev().filter(|s| !s.deleted).find_map(|s| {
            let free = if was.2 { s.next_id } else { s.prev_id } == 0;
            let q = free.then(|| crate::cjunction::map::end_of(doc, k, s.id, was.2)).flatten()?;
            // (of the street laid now, not another that ends on the same point: it goes by age)
            (q.0.truncate().distance(p) < 0.05 && s.id >= was.1).then_some((k, s.id, was.2))
        })
    })
}

/// The new street's picture moved along so its markings run on from the old one's.
fn run_on(doc: &mut Document, old: (TileKey, i64, bool), new: (TileKey, i64, bool)) {
    let (Some(o), Some(n)) = (doc.spline(old.0, old.1).cloned(), doc.spline(new.0, new.1).cloned()) else { return };
    if old.2 == new.2 || !o.file.eq_ignore_ascii_case(&n.file) || o.mirror != n.mirror {
        return;
    }
    let by = if old.2 { o.tex_offset + o.length - n.tex_offset } else { o.tex_offset - n.length - n.tex_offset };
    let mut at = Some((new.0, new.1));
    for _ in 0..400 {
        let Some((k, id)) = at else { break };
        let Some(t) = doc.tiles.get_mut(&k) else { break };
        let Some(s) = t.tile.splines.iter_mut().find(|s| s.id == id) else { break };
        if !s.file.eq_ignore_ascii_case(&o.file) {
            break;
        }
        s.tex_offset += by;
        s.map_chain_offset = s.map_chain_offset.map(|c| c + by);
        let next = if old.2 { s.next_id } else { s.prev_id };
        t.touch_content();
        at = find_near(doc, Some(k), next, false).map(|(k, s)| (k, s.id));
    }
}
