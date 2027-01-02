//! The ground brought to a road by its two real edges (see [`crate::road_edges`]), and "Close
//! gaps": the same for the selected roads, and for nothing else.

use std::collections::HashMap;

use super::*;
use crate::road_edges::{is_road, off_ground, Edges};

/// A road's edges along it (left, right), lowered to the lowest of its surface.
pub(super) type Bed = Vec<(DVec3, DVec3)>;

/// The ground's corners near roads: how far from the nearest road, and that road's height there.
pub(super) type Near = HashMap<(i64, i64), (f64, f64)>;

/// How far under a bed the ground is laid (m; `ground_under` wants 0.08).
const UNDER: f64 = 0.1;
/// The width the ground beside a road goes back to what it was over (m).
const BLEND: f64 = 8.0;

fn cell() -> f64 {
    tile_size() / (TERRAIN_SAMPLES - 1) as f64
}

/// The ground is drawn between its corners: every corner this near a road shares a triangle
/// with its edge.
fn shares() -> f64 {
    cell() * std::f64::consts::SQRT_2 + 0.1
}

pub(super) fn bed(e: &Edges, s: &MapSpline, org: DVec2) -> Bed {
    let down = DVec3::Z * e.sag;
    e.along(s, org).into_iter().map(|(l, r)| (l - down, r - down)).collect()
}

/// The ground's corners within `reach` of `bed` into `out`, each by the nearest road.
pub(super) fn corners_near(bed: &Bed, reach: f64, out: &mut Near) {
    let (cell, past) = (cell(), shares());
    let mid = |i: usize| (bed[i].0 + bed[i].1) / 2.0;
    for (i, (l, r)) in bed.iter().enumerate() {
        let (a, b) = (l.truncate(), r.truncate());
        let across = b - a;
        let width = across.length().max(1e-3);
        // (the climb along the road, which goes on past its ends)
        let on = mid((i + 1).min(bed.len() - 1)) - mid(i.saturating_sub(1));
        let run = on.truncate().length().max(1e-6);
        let (way, climb) = (on.truncate() / run, on.z / run);
        let (lo, hi) = (a.min(b) - DVec2::splat(reach), a.max(b) + DVec2::splat(reach));
        for gy in (lo.y / cell).ceil() as i64..=(hi.y / cell).floor() as i64 {
            for gx in (lo.x / cell).ceil() as i64..=(hi.x / cell).floor() as i64 {
                let q = DVec2::new(gx as f64, gy as f64) * cell;
                let t = (q - a).dot(across) / (width * width);
                let foot = a + across * t.clamp(0.0, 1.0);
                let d = foot.distance(q);
                if d > reach || out.get(&(gx, gy)).is_some_and(|o| o.0 <= d) {
                    continue;
                }
                let z = l.z + (r.z - l.z) * t.clamp(-past / width, 1.0 + past / width) + climb * (q - foot).dot(way).clamp(-past, past);
                out.insert((gx, gy), (d, z));
            }
        }
    }
}

/// The ground laid just under `beds`, edge to edge, easing back to what it was beside them.
/// Corners in `kept` (at other roads) are changed only where a bed's own edge needs them.
/// Inside an open step.
pub(super) fn ground_to_beds(doc: &mut Document, hist: &mut History, beds: &[Bed], kept: &Near) {
    let n = (TERRAIN_SAMPLES - 1) as i64;
    let full = shares();
    let mut near = Near::new();
    for b in beds {
        corners_near(b, full + BLEND, &mut near);
    }
    for ((gx, gy), (d, z)) in near {
        if d > full && kept.contains_key(&(gx, gy)) {
            continue;
        }
        let Some(old) = world_sample(doc, gx, gy, n) else { continue };
        let w = 1.0 - ((d - full) / BLEND).clamp(0.0, 1.0);
        let h = old as f64 + (z - UNDER - old as f64) * w * w * (3.0 - 2.0 * w);
        if (h - old as f64).abs() > 1e-4 {
            set_world_sample(doc, hist, gx, gy, n, h as f32);
        }
    }
    ground_under(doc, hist, beds.iter().flat_map(bed_points));
}

/// Points over a bed, about every metre both ways.
fn bed_points(bed: &Bed) -> impl Iterator<Item = DVec3> + '_ {
    bed.iter().flat_map(|(l, r)| {
        let n = l.distance(*r).ceil().max(1.0) as usize;
        (0..=n).map(move |j| l.lerp(*r, j as f64 / n as f64))
    })
}

impl Editor {
    /// The ground brought to the edges of the selected roads, so that none shows a gap beside
    /// it nor has ground over it; one undo step. Bridges and tunnels, tracks, rivers and
    /// everything not selected are left alone. How many roads it was brought to.
    pub fn close_gaps(&mut self, assets: &mut Assets) -> usize {
        let sels = self.selection();
        let Some(doc) = self.doc.as_ref() else { return 0 };
        let (mut beds, mut bridges, mut loading) = (Vec::new(), 0, 0);
        for s in &sels {
            let Sel::Spline(k, id) = *s else { continue };
            let Some(sp) = doc.spline(k, id).filter(|s| s.length > 1e-3) else { continue };
            if crate::viaduct::base_of(&sp.file).is_some() {
                bridges += 1;
                continue;
            }
            let Some(m) = assets.spline_wait(&sp.file, 2000) else {
                loading += 1;
                continue;
            };
            let Some(e) = Edges::of(&m).filter(|_| is_road(&m)) else { continue };
            let b = bed(&e, sp, tile_origin(k));
            if off_ground(doc, &b) {
                bridges += 1;
            } else {
                beds.push(b);
            }
        }
        if beds.is_empty() {
            self.toast(if loading > 0 {
                tr("The models are not loaded yet")
            } else if bridges > 0 {
                tr("Bridges and tunnels are left as they are")
            } else {
                tr("Select the road whose gaps to close")
            });
            return 0;
        }
        let (kept, beside) = others_near(doc, assets, &beds, &sels);
        let (doc, hist) = (self.doc.as_mut().unwrap(), &mut self.history);
        hist.begin(tr("Close gaps"));
        ground_to_beds(doc, hist, &beds, &kept);
        ground_under(doc, hist, beside.into_iter());
        hist.commit();
        let mut said = format!("{} {}", tr("Ground brought to the edges of roads:"), beds.len());
        if bridges > 0 {
            said += &format!(". {} {bridges}", tr("Bridges and tunnels left alone:"));
        }
        self.toast(said);
        beds.len()
    }
}

/// What lies near `beds` and is not among `sels`: the ground's corners at the other splines,
/// and points of those and of the junction plates that lie over the ground now (they go on
/// doing so).
fn others_near(doc: &Document, assets: &mut Assets, beds: &[Bed], sels: &[Sel]) -> (Near, Vec<DVec3>) {
    let reach = shares() + BLEND;
    let (lo, hi) = beds.iter().flatten().flat_map(|(l, r)| [l.truncate(), r.truncate()]).fold((DVec2::MAX, DVec2::MIN), |(a, b), p| (a.min(p), b.max(p)));
    let (lo, hi) = (lo - DVec2::splat(reach), hi + DVec2::splat(reach));
    let touches = |a: DVec2, b: DVec2| a.cmple(hi).all() && b.cmpge(lo).all();
    let over = |p: &DVec3| touches(p.truncate(), p.truncate()) && doc.height_at(p.truncate()).is_some_and(|h| h as f64 <= p.z);
    let (mut kept, mut points) = (Near::new(), Vec::new());
    for (k, t) in &doc.tiles {
        let org = tile_origin(*k);
        for s in t.tile.splines.iter().filter(|s| !s.deleted && s.length > 1e-3 && !sels.contains(&Sel::Spline(*k, s.id))) {
            let (start, far) = (org + DVec2::new(s.pos[0], s.pos[1]), DVec2::splat(s.length + 40.0));
            if !touches(start - far, start + far) {
                continue;
            }
            let Some(m) = assets.spline(&s.file).filter(|m| !m.is_ai_path()) else { continue };
            let Some(e) = Edges::of(&m) else { continue };
            let b = bed(&e, s, org);
            points.extend(bed_points(&b).filter(|p| over(p)));
            corners_near(&b, shares(), &mut kept);
        }
        for o in &t.tile.objects {
            let at = org + DVec2::new(o.pos[0], o.pos[1]);
            if !touches(at - DVec2::splat(200.0), at + DVec2::splat(200.0)) {
                continue;
            }
            let Some(m) = assets.object(&o.file).filter(|m| m.surface && m.abs_height && !m.technical) else { continue };
            let pose = crate::place::Pose::of_object(doc.object_world(*k, o, true), o.rot);
            for (a, b, c) in crate::ed_surface::upward_faces(pose, &m) {
                let (p, q) = (a.truncate().min(b.truncate()).min(c.truncate()).max(lo), a.truncate().max(b.truncate()).max(c.truncate()).min(hi));
                points.extend([a, b, c].into_iter().filter(|p| over(p)));
                for y in p.y.ceil() as i64..=q.y.floor() as i64 {
                    for x in p.x.ceil() as i64..=q.x.floor() as i64 {
                        let at = DVec2::new(x as f64, y as f64);
                        points.extend(crate::ed_surface::face_z(a, b, c, at).map(|z| at.extend(z)).filter(|p| over(p)));
                    }
                }
            }
        }
    }
    (kept, points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{Slot, SplineModel};
    use crate::selection::tests::{add_spline, flat_map};
    use omsi_scenery::sli::HeightProfile;
    use omsi_scenery::{PathDef, Spline, SplineProfile, SplineProfilePoint};

    /// Assets that know `Splines\road.sli`, drawn 5.78 m to the left of its line and 6.2 m to
    /// the right with a roadway 0.1 m under its edges, its lane of this kind (0: a road).
    fn assets(kind: i32) -> Assets {
        let mut a = Assets::new(std::env::temp_dir().join("tramo-no-omsi"), std::env::temp_dir().join("tramo-no-content"));
        let at = |x: f32, z: f32| SplineProfilePoint { x, z, ..Default::default() };
        let def = Spline {
            profiles: vec![SplineProfile { texture: 0, points: vec![at(-5.78, 0.2), at(-3.0, 0.1), at(3.95, 0.1), at(6.2, 0.2)] }],
            paths: vec![PathDef { kind, width: 3.0, ..Default::default() }],
            height_profiles: vec![HeightProfile { x0: -7.9, x1: 7.9, z0: 0.1, z1: 0.1 }],
            ..Default::default()
        };
        a.splines.insert("splines/road.sli".into(), Slot::Ready(std::sync::Arc::new(SplineModel { def, materials: Vec::new(), half_width: 6.2, extra: Vec::new() })));
        a
    }

    /// Road 1 (60 m, 30° off north, climbing 2 %) at height `z` on flat ground, leaning
    /// `cant` % and mirrored or not; road 2 beside it, 30 m off, lies on the ground. Road 1 is selected.
    fn editor(z: f64, cant: f64, mirror: bool) -> Editor {
        let mut doc = flat_map(1);
        add_spline(&mut doc, (0, 0), 1, 120.0, 100.0, 30.0, 60.0, 0, 0);
        let side = roads::right(30.0) * 30.0;
        add_spline(&mut doc, (0, 0), 2, 120.0 + side.x, 100.0 + side.y, 30.0, 60.0, 0, 0);
        let s = &mut doc.tiles.get_mut(&(0, 0)).unwrap().tile.splines[0];
        (s.pos[2], s.mirror, s.cant_start, s.cant_end, s.grad_start, s.grad_end) = (z, mirror, cant, cant, 2.0, 2.0);
        let mut ed = Editor::default();
        ed.open(doc);
        ed.set_selection(vec![Sel::Spline((0, 0), 1)]);
        ed
    }

    fn heights(ed: &Editor) -> Vec<f32> {
        ed.doc.as_ref().unwrap().tiles[&(0, 0)].terrain.heights.clone()
    }

    #[test]
    fn the_ground_meets_both_real_edges_of_a_leaning_lopsided_road() {
        for (cant, mirror) in [(0.0, false), (0.0, true), (6.0, false), (6.0, true), (-6.0, false)] {
            // (under the road and over it)
            for z in [1.0, -2.0] {
                let mut ed = editor(z, cant, mirror);
                let (before, steps) = (heights(&ed), ed.history.steps().0.len());
                assert_eq!(ed.close_gaps(&mut assets(0)), 1);
                let doc = ed.doc.as_ref().unwrap();
                let c = omsi_geometry::SplineCurve::from_map(doc.spline((0, 0), 1).unwrap(), DVec2::ZERO);
                let (l, r) = if mirror { (-6.2, 5.78) } else { (-5.78, 6.2) };
                for i in 0..=60 {
                    for (x, h, most) in [(l, 0.2, 0.25), (r, 0.2, 0.25), (-2.9, 0.1, 0.15), (0.0, 0.1, 0.15), (2.9, 0.1, 0.15)] {
                        let p = c.offset_point(i as f64, x, h);
                        let gap = p.z - doc.ground(p.truncate());
                        assert!(gap > 0.05 && gap < most, "cant {cant} mirror {mirror} z {z}: {gap} at {i}, {x}");
                    }
                }
                // one step back, and the ground is what it was
                assert_eq!(ed.history.steps().0.len(), steps + 1);
                ed.undo();
                assert_eq!(heights(&ed), before);
            }
        }
    }

    #[test]
    fn a_bridge_a_tunnel_and_a_track_are_left_alone() {
        for (z, kind) in [(6.0, 0), (-6.0, 0), (1.0, 2)] {
            let mut ed = editor(z, 0.0, false);
            let before = heights(&ed);
            assert_eq!(ed.close_gaps(&mut assets(kind)), 0);
            assert_eq!(heights(&ed), before);
            assert!(ed.history.steps().0.is_empty());
        }
    }

    #[test]
    fn a_road_not_selected_keeps_its_ground() {
        let mut ed = editor(1.0, 0.0, false);
        let was = ed.doc.as_ref().unwrap().spline((0, 0), 2).unwrap().clone();
        ed.close_gaps(&mut assets(0));
        let doc = ed.doc.as_ref().unwrap();
        assert_eq!(doc.spline((0, 0), 2).unwrap(), &was);
        let c = omsi_geometry::SplineCurve::from_map(&was, DVec2::ZERO);
        for i in 0..=60 {
            for x in [-5.78, 0.0, 6.2] {
                assert_eq!(doc.ground(c.offset_point(i as f64, x, 0.0).truncate()), 0.0, "at {i}, {x}");
            }
        }
    }
}
