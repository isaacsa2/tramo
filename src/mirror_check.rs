//! Road pieces mirrored the other way than the road they go on from: their footways, widths or
//! lanes change sides at the joint. For the map check, and for the road in the properties.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use omsi_map::MapSpline;
use omsi_scenery::Spline;

use crate::check::{find_file, Fix, Issue, Kind, Severity, LIST};
use crate::doc::{tile_origin, Document, Sel, TileKey};
use crate::i18n::tr;

/// A road type seen along it: its points (right of its line, height; in 5 cm) and its lanes
/// (right of its line, kind, way: 1 along it, -1 against it, 0 both).
#[derive(Debug, Clone, PartialEq, Default)]
struct Section {
    points: Vec<(i32, i32)>,
    lanes: Vec<(i32, i32, i32)>,
}

impl Section {
    fn of(def: &Spline) -> Section {
        let r = |v: f64| (v * 20.0).round() as i32;
        let points = def.profiles.iter().flat_map(|p| &p.points).map(|q| (r(q.x as f64), r(q.z as f64))).collect();
        let lanes = def.paths.iter().map(|p| (r(p.start[0] as f64), p.kind, [1, -1, 0][(p.direction.clamp(0, 2)) as usize])).collect();
        Section { points, lanes }.sorted()
    }

    fn sorted(mut self) -> Section {
        self.points.sort_unstable();
        self.points.dedup();
        self.lanes.sort_unstable();
        self.lanes.dedup();
        self
    }

    /// As it lies on a piece that is mirrored, or that runs the other way than its road: either
    /// puts its sides and its lanes' ways about (both together, neither).
    fn laid(&self, about: bool) -> Section {
        let x = if about { -1 } else { 1 };
        Section { points: self.points.iter().map(|p| (p.0 * x, p.1)).collect(), lanes: self.lanes.iter().map(|l| (l.0 * x, l.1, l.2 * x)).collect() }.sorted()
    }
}

/// How piece `b` goes on from piece `a`: some(true), mirrored the other way; some(false), as it
/// should; none, they are not joined or not alike either way.
fn turned(a: &MapSpline, sa: &Section, b: &MapSpline, sb: &Section) -> Option<bool> {
    let same_way = (a.next_id == b.id && b.prev_id == a.id) || (a.prev_id == b.id && b.next_id == a.id);
    let against = (a.next_id == b.id && b.next_id == a.id) || (a.prev_id == b.id && b.prev_id == a.id);
    if !same_way && !against {
        return None;
    }
    let here = sa.laid(a.mirror);
    if sb.laid(b.mirror == same_way) == here {
        Some(false)
    } else {
        (sb.laid(b.mirror != same_way) == here).then_some(true)
    }
}

/// Whether the road piece is mirrored the other way than one it is joined to.
pub fn odd(doc: &Document, assets: &mut crate::assets::Assets, k: TileKey, id: i64) -> bool {
    let mut section = |s: &MapSpline| assets.spline(&s.file).map(|m| Section::of(&m.def));
    let Some((s, mine)) = doc.spline(k, id).and_then(|s| Some((s, section(s)?))) else { return false };
    [s.prev_id, s.next_id].into_iter().filter_map(|n| doc.find_spline(n)).any(|(_, n)| section(n).is_some_and(|other| turned(s, &mine, n, &other) == Some(true)))
}

pub fn issues(doc: &Document, roots: &[PathBuf], out: &mut Vec<Issue>) {
    let mut sections: HashMap<String, Option<Section>> = HashMap::new();
    let all: HashMap<i64, (TileKey, &MapSpline)> = doc.tiles.iter().flat_map(|(k, t)| t.tile.splines.iter().filter(|s| !s.deleted).map(move |s| (s.id, (*k, s)))).collect();
    for (_, s) in all.values() {
        sections.entry(s.file.to_lowercase()).or_insert_with(|| {
            let sec = Section::of(&Spline::load(&find_file(&s.file, roots)?).ok()?);
            // (alike on both sides: mirroring shows nothing)
            (!sec.points.is_empty() && sec.laid(true) != sec).then_some(sec)
        });
    }
    let section = |s: &MapSpline| sections[&s.file.to_lowercase()].as_ref();
    let mut ids: Vec<i64> = all.keys().copied().collect();
    ids.sort_unstable();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut found = 0;
    for first in ids {
        if section(all[&first].1).is_none() || !seen.insert(first) {
            continue;
        }
        // the road it is part of, each piece mirrored as the first one is or the other way
        let mut road: Vec<(i64, bool)> = vec![(first, false)];
        let mut n = 0;
        while let Some(&(id, other)) = road.get(n) {
            n += 1;
            let s = all[&id].1;
            for next in [s.prev_id, s.next_id] {
                let Some((_, b)) = all.get(&next) else { continue };
                let (Some(sa), Some(sb)) = (section(s), section(b)) else { continue };
                if let Some(t) = turned(s, sa, b, sb) {
                    if seen.insert(next) {
                        road.push((next, other != t));
                    }
                }
            }
        }
        // (the shorter part of it is the one that is wrong)
        let length = |which: bool| road.iter().filter(|r| r.1 == which).map(|r| all[&r.0].1.length).sum::<f64>();
        let wrong = length(true) <= length(false);
        let mut left: HashSet<i64> = road.iter().filter(|r| r.1 == wrong).map(|r| r.0).collect();
        // each run of it put right on its own
        for &(id, _) in road.iter().filter(|r| r.1 == wrong) {
            if !left.remove(&id) {
                continue;
            }
            let mut run = vec![id];
            let mut i = 0;
            while let Some(&id) = run.get(i) {
                i += 1;
                let s = all[&id].1;
                run.extend([s.prev_id, s.next_id].into_iter().filter(|n| left.remove(n)));
            }
            found += 1;
            if found > LIST {
                return;
            }
            let (k, s) = all[&id];
            let at = omsi_geometry::SplineCurve::from_map(s, tile_origin(k)).point_at(s.length * 0.5).truncate();
            let title = s.file.rsplit(['\\', '/']).next().unwrap_or(&s.file).to_string();
            let fix = Fix::Mirror(run.iter().map(|id| (all[id].0, *id, !all[id].1.mirror)).collect());
            out.push(Issue { severity: Severity::Warning, kind: Kind::MirrorOdd, title, detail: format!("{} {} · IDCode {id}", tr("pieces:"), run.len()), at: Some(at), sel: Some(Sel::Spline(k, id)), fix: Some(fix) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;
    use crate::selection::tests::{add_spline, flat_map};

    const K: TileKey = (0, 0);

    fn type_file(left: f64, right: f64, lanes: &[(f64, i32)]) -> String {
        let point = |x: f64| format!("[profilepnt]\n{x}\n0\n0\n0.1\n");
        let lanes: String = lanes.iter().map(|(x, d)| format!("[path]\n0\n{x}\n0\n3\n{d}\n\n")).collect();
        format!("[texture]\na.bmp\n\n[profile]\n0\n{}{}\n{lanes}", point(-left), point(right))
    }

    /// Five pieces of a road, 1 to 5 northwards, 40 m each but the third (10 m).
    fn road(file: &str, odd: &[i64]) -> Document {
        let mut doc = flat_map(1);
        let mut y = 20.0;
        for id in 1..=5 {
            let len = if id == 3 { 10.0 } else { 40.0 };
            add_spline(&mut doc, K, id, 100.0, y, 0.0, len, id - 1, if id == 5 { 0 } else { id + 1 });
            let s = doc.tiles.get_mut(&K).unwrap().tile.splines.last_mut().unwrap();
            s.file = file.into();
            s.mirror = odd.contains(&id);
            y += len;
        }
        doc
    }

    #[test]
    fn a_piece_mirrored_the_other_way_is_named_and_put_right() {
        let roots = crate::doc::tests::scratch("mirror-check");
        let dir = roots.content.join("Splines");
        std::fs::create_dir_all(&dir).unwrap();
        // one with a wider right side, a one-way street, and one alike turned about (a lane
        // each way)
        std::fs::write(dir.join("wide.sli"), type_file(4.0, 6.0, &[])).unwrap();
        std::fs::write(dir.join("lanes.sli"), type_file(4.0, 4.0, &[(2.0, 0), (-2.0, 0)])).unwrap();
        std::fs::write(dir.join("alike.sli"), type_file(4.0, 4.0, &[(2.0, 0), (-2.0, 1)])).unwrap();
        let check = |doc: &Document| {
            let mut out = Vec::new();
            issues(doc, &[roots.content.clone()], &mut out);
            out
        };
        for file in ["Splines\\wide.sli", "Splines\\lanes.sli"] {
            assert!(check(&road(file, &[])).is_empty() && check(&road(file, &[1, 2, 3, 4, 5])).is_empty(), "{file}");
            let doc = road(file, &[2, 3]);
            let found = check(&doc);
            assert_eq!(found.len(), 1, "{file}: the two are one run");
            let mut ed = Editor::default();
            ed.open(doc);
            assert!(crate::check::apply(&mut ed, found[0].fix.as_ref().unwrap()));
            let doc = ed.doc.as_ref().unwrap();
            assert!(doc.tiles[&K].tile.splines.iter().all(|s| !s.mirror));
            assert!(check(doc).is_empty());
        }
        assert!(check(&road("Splines\\alike.sli", &[2, 3])).is_empty());
        let _ = std::fs::remove_dir_all(&roots.content);
    }

    /// A piece laid the other way round has its right on the road's left: its sides and lanes
    /// are where they should be when it is mirrored.
    #[test]
    fn a_piece_laid_backwards_is_seen_from_its_road() {
        let (a, mut b) = (MapSpline { id: 1, next_id: 2, ..Default::default() }, MapSpline { id: 2, next_id: 1, ..Default::default() });
        let wide = Section { points: vec![(-80, 0), (120, 0)], lanes: Vec::new() };
        let one_way = Section { points: vec![(-80, 0), (80, 0)], lanes: vec![(-40, 0, 1), (40, 0, 1)] };
        assert_eq!((turned(&a, &wide, &b, &wide), turned(&a, &one_way, &b, &one_way)), (Some(true), Some(true)));
        b.mirror = true;
        assert_eq!((turned(&a, &wide, &b, &wide), turned(&a, &one_way, &b, &one_way)), (Some(false), Some(false)));
        // (another road type altogether, or not joined: nothing to say)
        assert_eq!(turned(&a, &wide, &b, &one_way), None);
        b.next_id = 0;
        assert_eq!(turned(&a, &wide, &b, &wide), None);
    }
}
