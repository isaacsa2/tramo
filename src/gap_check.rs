//! Gaps between a road and the ground for the map check: a road piece whose edge hangs over
//! the ground beside it, or with ground over its surface.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::DVec2;
use omsi_map::MapSpline;

use crate::assets::SplineModel;
use crate::check::{find_file, Fix, Issue, Kind, Severity, LIST};
use crate::doc::{tile_origin, Document, Sel, TileKey};
use crate::i18n::tr;
use crate::road_edges::{is_road, off_ground, Edges};

/// An edge further than this over the ground shows a gap (m; roads are laid some 0.1 over it).
const GAP: f64 = 0.4;
/// Ground further than this over a road is seen on it (m).
const OVER: f64 = 0.05;

/// A road type's edges, and how far down a face of its own goes at the left and the right one.
type Shape = (Edges, f64, f64);

fn shape(path: &Path) -> Option<Shape> {
    let def = omsi_scenery::Spline::load(path).ok()?;
    let points = || def.profiles.iter().flat_map(|p| &p.points);
    let half_width = points().map(|q| q.x.abs()).fold(0.0, f32::max);
    let foot = |edge: (f64, f64)| points().filter(|q| (q.x as f64 - edge.0).abs() < 0.05).map(|q| edge.1 - q.z as f64).fold(0.0, f64::max);
    let m = SplineModel { def: def.clone(), materials: Vec::new(), half_width, extra: Vec::new() };
    let e = Edges::of(&m).filter(|_| is_road(&m))?;
    Some((e, foot(e.left), foot(e.right)))
}

/// How far the edges of road `s` hang over the ground, and how far the ground comes over it,
/// each at its worst; and where.
fn worst(doc: &Document, s: &MapSpline, org: DVec2, (e, fl, fr): &Shape) -> Option<(f64, f64, DVec2)> {
    let along = e.along(s, org);
    if off_ground(doc, &along) {
        return None;
    }
    let (fl, fr) = if s.mirror { (*fr, *fl) } else { (*fl, *fr) };
    let (mut gap, mut over, mut at) = (0.0f64, 0.0f64, org);
    for (l, r) in along {
        let mid = (l + r) / 2.0;
        for (p, foot, sag) in [(l, fl, 0.0), (r, fr, 0.0), (mid, f64::MAX, e.sag)] {
            let Some(h) = doc.height_at(p.truncate()).map(f64::from) else { continue };
            let (g, o) = (p.z - foot - h, h - p.z + sag);
            if g.max(o) > gap.max(over) {
                at = p.truncate();
            }
            (gap, over) = (gap.max(g), over.max(o));
        }
    }
    Some((gap, over, at))
}

pub fn issues(doc: &Document, roots: &[PathBuf], out: &mut Vec<Issue>) {
    let mut shapes: HashMap<String, Option<Shape>> = HashMap::new();
    let mut found: Vec<(f64, f64, DVec2, TileKey, i64, &str)> = Vec::new();
    for (k, t) in &doc.tiles {
        // (a viaduct closes its own sides)
        for s in t.tile.splines.iter().filter(|s| !s.deleted && s.length > 1e-3 && crate::viaduct::base_of(&s.file).is_none()) {
            // (one that cuts its own hole in the ground has the game close it)
            if s.terrain_align.map(|v| v as u8).unwrap_or(s.terrain_align_flag as u8) > 0 {
                continue;
            }
            let shape = shapes.entry(s.file.to_lowercase()).or_insert_with(|| find_file(&s.file, roots).and_then(|p| shape(&p)));
            let Some((gap, over, at)) = shape.as_ref().and_then(|e| worst(doc, s, tile_origin(*k), e)) else { continue };
            if gap > GAP || over > OVER {
                found.push((gap, over, at, *k, s.id, &s.file));
            }
        }
    }
    // (the worst first)
    found.sort_by(|a, b| b.0.max(b.1).total_cmp(&a.0.max(a.1)));
    for (gap, over, at, k, id, file) in found.into_iter().take(LIST) {
        let mut said = Vec::new();
        if gap > GAP {
            said.push(format!("{} {gap:.1} m", tr("over the ground:")));
        }
        if over > OVER {
            said.push(format!("{} {over:.1} m", tr("ground over it:")));
        }
        let title = file.rsplit(['\\', '/']).next().unwrap_or(file).to_string();
        out.push(Issue { severity: Severity::Warning, kind: Kind::RoadGap, title, detail: format!("{} · IDCode {id}", said.join(" · ")), at: Some(at), sel: Some(Sel::Spline(k, id)), fix: Some(Fix::CloseGap(k, id)) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::{add_spline, flat_map};

    /// Roads over flat ground at these heights: 1 on it, 2 hanging over it, 3 under it, 4 a
    /// bridge, 5 as 2 but cutting its own hole, 6 as 2 with sides of its own.
    #[test]
    fn a_road_that_hangs_or_is_buried_is_named() {
        let roots = crate::doc::tests::scratch("gap-check");
        let dir = roots.content.join("Splines");
        std::fs::create_dir_all(&dir).unwrap();
        let point = |x: f64, z: f64| format!("[profilepnt]\n{x}\n{z}\n0\n0.1\n");
        let road = format!("[texture]\na.bmp\n\n[profile]\n0\n{}{}\n[path]\n0\n0\n0\n3\n0\n", point(-5.78, 0.0), point(6.2, 0.0));
        std::fs::write(dir.join("road.sli"), &road).unwrap();
        std::fs::write(dir.join("sides.sli"), format!("{road}\n[profile]\n0\n{}{}\n[profile]\n0\n{}{}", point(-5.78, -2.0), point(-5.78, 0.0), point(6.2, 0.0), point(6.2, -2.0))).unwrap();
        let mut doc = flat_map(1);
        for (id, z) in [(1, 0.1), (2, 1.0), (3, -0.5), (4, 6.0), (5, 1.0), (6, 1.0)] {
            add_spline(&mut doc, (0, 0), id, 40.0 * id as f64, 50.0, 0.0, 30.0, 0, 0);
            let s = doc.tiles.get_mut(&(0, 0)).unwrap().tile.splines.last_mut().unwrap();
            s.pos[2] = z;
            if id == 5 {
                s.terrain_align_flag = true;
            }
            if id == 6 {
                s.file = "Splines\\sides.sli".into();
            }
        }
        let mut out = Vec::new();
        issues(&doc, &[roots.content.clone()], &mut out);
        let got: Vec<_> = out.iter().map(|i| (i.sel, i.fix.clone())).collect();
        assert_eq!(got, [2, 3].map(|id| (Some(Sel::Spline((0, 0), id)), Some(Fix::CloseGap((0, 0), id)))));
        assert!(out[0].detail.contains("1.0 m") && out[1].detail.contains("0.5 m"), "{} {}", out[0].detail, out[1].detail);
        let _ = std::fs::remove_dir_all(&roots.content);
    }
}
