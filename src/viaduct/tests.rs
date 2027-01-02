use super::*;
use crate::selection::tests::{add_spline, flat_map};

const ROAD: &str = "[texture]\r\nroad.bmp\r\n\r\n[heightprofile]\r\n-5\r\n6\r\n0\r\n0\r\n\r\n[profile]\r\n0\r\n[profilepnt]\r\n-5\r\n0.1\r\n0\r\n0.1\r\n[profilepnt]\r\n6\r\n0.1\r\n1\r\n0.1\r\n\r\n[path]\r\n0\r\n2\r\n0\r\n3\r\n0\r\n\r\n[path]\r\n0\r\n-2\r\n0\r\n3\r\n1\r\n";
const T: TileKey = (0, 0);

/// A content folder with the road type above, 5 m wide on the left and 6 m on the right.
fn content(name: &str) -> (Roots, Assets) {
    let roots = crate::doc::tests::scratch(name);
    std::fs::create_dir_all(roots.content.join("Splines").join("texture")).unwrap();
    std::fs::write(roots.content.join("Splines").join("road.sli"), ROAD).unwrap();
    std::fs::write(roots.content.join("Splines").join("texture").join("road.bmp"), b"picture").unwrap();
    let mut a = Assets::new(roots.omsi.clone(), roots.content.clone());
    a.spline_wait("Splines\\road.sli", 5000).expect("it loads");
    (roots, a)
}

/// Road 1 running north through (150, 20), 250 m long, `z` up; road 2 on the ground, east
/// through (20, 150), under the middle of it.
fn editor(z: f64, mirror: bool) -> Editor {
    let mut doc = flat_map(1);
    add_spline(&mut doc, T, 1, 150.0, 20.0, 0.0, 250.0, 0, 0);
    add_spline(&mut doc, T, 2, 20.0, 150.0, 90.0, 260.0, 0, 0);
    let t = &mut doc.tiles.get_mut(&T).unwrap().tile;
    (t.splines[0].pos[2], t.splines[0].mirror) = (z, mirror);
    let mut ed = Editor::default();
    ed.open(doc);
    ed.set_selection(vec![Sel::Spline(T, 1)]);
    ed
}

/// Where the objects of these files stand on the map.
fn stand(ed: &Editor, wanted: fn(&str) -> bool) -> Vec<DVec3> {
    let doc = ed.doc.as_ref().unwrap();
    let t = &doc.tiles[&T].tile;
    let rows = crate::place::row_index(doc);
    let mut v: Vec<DVec3> = t.spline_attachments.iter().filter(|a| wanted(&a.file)).flat_map(|a| crate::place::row_objects(a, &t.splines, tile_origin(T), &rows)).map(|o| o.pose.pos).collect();
    v.sort_by(|a, b| a.y.total_cmp(&b.y));
    v
}

fn pillar(f: &str) -> bool {
    is_object(f) && !is_end(f)
}

/// The roads' files in the order they run.
fn files(ed: &Editor) -> Vec<(f64, String)> {
    let doc = ed.doc.as_ref().unwrap();
    let (mut id, mut out) = (1, Vec::new());
    while let Some(s) = doc.spline(T, id) {
        out.push((s.length, s.file.clone()));
        id = s.next_id;
    }
    out
}

fn segs(length: f64) -> Vec<Seg> {
    vec![Seg { start: DVec2::new(150.0, 20.0), heading: 0.0, length, radius: 0.0 }]
}

#[test]
fn a_viaduct_type_tells_what_it_was_made_from() {
    for deck in [false, true] {
        for (left, right) in [(false, false), (true, false), (false, true), (true, true)] {
            let p = Part { deck, left, right };
            let rel = p.of("splines/((BV)) Vale/road_2.SLI").unwrap();
            assert_eq!(read(&rel), Some(("Splines\\((BV)) Vale\\road_2.sli".to_string(), p)), "{rel}");
        }
    }
    assert_eq!(read("Splines\\road_deck_lr.sli"), None);
    assert_eq!(Part { deck: true, left: true, right: true }.of("Splines\\..\\road.sli"), None);
    assert!(is_end(&end_of("Splines\\road.sli", Part { deck: true, left: true, right: true }, true).unwrap()));
}

#[test]
fn a_drawn_one_climbs_gently_clears_what_it_crosses_and_comes_down() {
    let flat = |_: DVec2| 0.0;
    let wish = Wish { height: 6.0, down: true, end: None };
    let c = climb(&segs(400.0), 0.0, wish, &flat, &[]).unwrap();
    assert!(!c.short && c.steepest < 6.5 && (c.top - 6.0).abs() < 0.05, "{} {}", c.steepest, c.top);
    let (first, last) = (c.joints[0], *c.joints.last().unwrap());
    assert!(first.0.abs() < 1e-6 && last.0.abs() < 1e-6 && first.1.abs() < 1.0 && last.1.abs() < 1.0, "{first:?} {last:?}");
    // a road in the way that needs more than was asked for
    let c = climb(&segs(400.0), 0.0, wish, &flat, &[(200.0, 8.5)]).unwrap();
    assert!(!c.short && c.top > 8.4, "{}", c.top);
    // left up there, to be drawn on; and on from there, level
    let c = climb(&segs(200.0), 0.0, Wish { down: false, ..wish }, &flat, &[]).unwrap();
    assert!((c.joints.last().unwrap().0 - 6.0).abs() < 0.05 && c.joints.last().unwrap().1.abs() < 0.1, "{:?}", c.joints.last());
    let c = climb(&segs(100.0), 6.0, Wish { down: false, ..wish }, &flat, &[]).unwrap();
    assert!(c.joints.iter().all(|j| (j.0 - 6.0).abs() < 0.05), "{:?}", c.joints);
    // no room: as high as it gets at 10 %, and told
    let c = climb(&segs(70.0), 0.0, wish, &flat, &[]).unwrap();
    assert!(c.short && c.steepest < 10.5 && c.top > 2.0 && c.top < 4.0, "{} {}", c.steepest, c.top);
}

#[test]
fn the_heights_told_are_the_heights_laid() {
    let flat = |_: DVec2| 0.0;
    let c = climb(&segs(300.0), 0.0, Wish { height: 6.0, down: true, end: None }, &flat, &[]).unwrap();
    let mut before: Option<f64> = None;
    let mut steepest = 0.0f64;
    for (i, p) in c.pieces.iter().enumerate() {
        let s = omsi_map::MapSpline { pos: [p.start.x, p.start.y, c.joints[i].0], length: p.length, grad_start: c.joints[i].1, grad_end: c.joints[i + 1].1, delta_h: Some(c.joints[i + 1].0 - c.joints[i].0), is_h: true, ..Default::default() };
        let curve = SplineCurve::from_map(&s, DVec2::ZERO);
        let n = (p.length / 2.0) as usize;
        for j in 0..n {
            steepest = steepest.max((curve.slope_at(p.length * j as f64 / n as f64) * 100.0).abs());
        }
        let z = curve.point_at(0.0).z;
        assert!(before.is_none_or(|b| (b - z).abs() < 0.01), "a step at joint {i}");
        before = Some(curve.point_at(p.length).z);
    }
    assert!(steepest < 8.0, "{steepest}");
}

#[test]
fn a_road_up_in_the_air_gets_a_deck_and_pillars_clear_of_the_road_below() {
    for mirror in [false, true] {
        let (roots, mut assets) = content(if mirror { "viaduct-m" } else { "viaduct" });
        let mut ed = editor(7.0, mirror);
        assert_eq!(ed.viaduct_selected(&mut assets, true), 1);
        let file = ed.doc.as_ref().unwrap().spline(T, 1).unwrap().file.clone();
        assert_eq!(read(&file), Some(("Splines\\road.sli".into(), Part { deck: true, left: true, right: true })));
        // told as wide as the road is, drawn with its parapets
        let m = assets.spline_wait(&file, 5000).expect("the deck loads");
        assert_eq!((m.half_width, m.def.profiles.len()), (6.0, 1));
        assert!(!m.extra.is_empty() && m.whole().profiles.len() == 1 + m.extra.len());
        let p = stand(&ed, pillar);
        // (also at the two ends, which stop up there)
        assert!((9..=12).contains(&p.len()) && p[0].y < 22.0 && p[p.len() - 1].y > 268.0, "{p:?}");
        for q in &p {
            // the road below runs from y = 144 to 155
            assert!(!(142.5..=156.5).contains(&q.y), "a pillar on the road: {q:?}");
            assert!((q.x - if mirror { 149.5 } else { 150.5 }).abs() < 0.01 && (q.z - 7.0).abs() < 0.01, "under its middle: {q:?}");
        }
        assert!(p.windows(2).all(|w| w[1].y - w[0].y < 40.0), "{p:?}");
        assert_eq!(stand(&ed, is_end).len(), 2);
        for a in &ed.doc.as_ref().unwrap().tiles[&T].tile.spline_attachments {
            assert!(assets.object_wait(&a.file, 5000).is_some(), "{} loads", a.file);
        }
        ed.undo();
        assert_eq!(files(&ed), [(250.0, "Splines\\road.sli".to_string())]);
        assert!(stand(&ed, is_object).is_empty(), "one undo takes all of it back");
        let _ = std::fs::remove_dir_all(&roots.content);
    }
}

#[test]
fn the_concrete_looks_out_on_every_side() {
    let (roots, mut assets) = content("viaduct-out");
    for (deck, name) in [(true, "deck"), (false, "ramp")] {
        let part = Part { deck, left: true, right: true };
        write(&roots, "Splines\\road.sli", &[part]).unwrap();
        let m = assets.spline_wait(&part.of("Splines\\road.sli").unwrap(), 5000).expect(name);
        let s = omsi_map::MapSpline { length: 20.0, ..Default::default() };
        let mesh = omsi_geometry::build_spline_mesh(&m.whole(), &SplineCurve::from_map(&s, DVec2::ZERO), false, DVec3::ZERO);
        let face = |x: f32, z: f32, want: Vec3| {
            mesh.indices.chunks(3).any(|t| {
                let p: Vec<Vec3> = t.iter().map(|i| mesh.positions[*i as usize]).collect();
                let n = mesh.normals[t[0] as usize];
                let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
                n.dot(want) > 0.9 && lo.x - 0.01 <= x && x <= hi.x + 0.01 && lo.z - 0.01 <= z && z <= hi.z + 0.01
            })
        };
        let (e, w, up) = (Vec3::X, Vec3::NEG_X, Vec3::Z);
        assert!(face(6.3, 0.2, e) && face(-5.3, 0.2, w), "{name}: outside");
        assert!(face(6.0, 0.6, w) && face(-5.0, 0.6, e), "{name}: the parapets' inner sides");
        assert!(face(6.15, 1.0, up) && face(-5.15, 1.0, up), "{name}: their tops");
        assert!(face(0.0, 0.1, up), "{name}: the road");
        assert_eq!(face(0.5, 0.1 - DEPTH as f32, Vec3::NEG_Z), deck, "{name}: the underside");
        assert_eq!(face(6.3, -3.0, e), !deck, "{name}: the walls");
    }
    let _ = std::fs::remove_dir_all(&roots.content);
}

#[test]
fn a_climbing_road_is_cut_into_plain_ramp_and_deck() {
    let (roots, mut assets) = content("viaduct-climb");
    let mut ed = editor(0.0, false);
    let s = &mut ed.doc.as_mut().unwrap().tiles.get_mut(&T).unwrap().tile.splines[0];
    // (4 %: 10 m up at its end)
    (s.grad_start, s.grad_end) = (4.0, 4.0);
    ed.viaduct_selected(&mut assets, true);
    let kinds: Vec<Option<bool>> = files(&ed).iter().map(|f| read(&f.1).map(|r| r.1.deck)).collect();
    assert_eq!(kinds, [None, Some(false), Some(true)], "{:?}", files(&ed));
    let cuts: Vec<f64> = files(&ed).iter().map(|f| f.0).collect();
    assert!((cuts.iter().sum::<f64>() - 250.0).abs() < 1e-6 && cuts[0] < 12.0 && (75.0..95.0).contains(&(cuts[0] + cuts[1])), "{cuts:?}");
    // the ramp's two ends and the deck's far one
    let ends = stand(&ed, is_end);
    assert_eq!(ends.len(), 3, "{ends:?}");
    // once more changes nothing but the pillars' row numbers; off gives the plain road back
    let (was, p) = (files(&ed), stand(&ed, pillar).len());
    ed.viaduct_selected(&mut assets, true);
    assert_eq!((files(&ed), stand(&ed, pillar).len()), (was, p));
    ed.viaduct_selected(&mut assets, false);
    assert!(files(&ed).iter().all(|f| f.1 == "Splines\\road.sli") && stand(&ed, is_object).is_empty());
    let _ = std::fs::remove_dir_all(&roots.content);
}

#[test]
fn a_parapet_is_left_out_where_another_road_lies_beside() {
    let (roots, mut assets) = content("viaduct-beside");
    let mut ed = editor(7.0, false);
    // a second carriageway, 11 m to the right, over the first 100 m only
    let doc = ed.doc.as_mut().unwrap();
    add_spline(doc, T, 3, 161.0, 20.0, 0.0, 100.0, 0, 0);
    doc.tiles.get_mut(&T).unwrap().tile.splines.last_mut().unwrap().pos[2] = 7.0;
    ed.viaduct_selected(&mut assets, true);
    let f = files(&ed);
    let sides: Vec<(bool, bool)> = f.iter().map(|f| read(&f.1).map(|r| (r.1.left, r.1.right)).unwrap()).collect();
    assert_eq!(sides, [(true, false), (true, true)], "{f:?}");
    assert!((98.0..112.0).contains(&f[0].0), "{f:?}");
    let _ = std::fs::remove_dir_all(&roots.content);
}

#[test]
fn a_road_on_the_ground_is_left_as_it_is() {
    let (roots, mut assets) = content("viaduct-ground");
    let mut ed = editor(0.1, false);
    ed.viaduct_selected(&mut assets, true);
    assert_eq!(files(&ed), [(250.0, "Splines\\road.sli".to_string())]);
    assert!(stand(&ed, is_object).is_empty());
    let _ = std::fs::remove_dir_all(&roots.content);
}

#[test]
fn a_piece_deleted_closes_the_end_it_leaves() {
    let (roots, mut assets) = content("viaduct-cut");
    let mut ed = editor(7.0, false);
    ed.viaduct_selected(&mut assets, true);
    ed.cut_spline(T, 1, 100.0);
    let second = ed.doc.as_ref().unwrap().spline(T, 1).unwrap().next_id;
    ed.set_selection(vec![Sel::Spline(T, second)]);
    ed.delete_selected();
    let ends = stand(&ed, is_end);
    assert!(ends.len() == 2 && (ends[1].y - 119.99).abs() < 0.01, "{ends:?}");
    let _ = std::fs::remove_dir_all(&roots.content);
}

#[test]
fn a_viaduct_drawn_on_from_another_has_no_long_gap_between_their_pillars() {
    let (roots, mut assets) = content("viaduct-on");
    let mut ed = editor(7.0, false);
    ed.cut_spline(T, 1, 120.0);
    let second = ed.doc.as_ref().unwrap().spline(T, 1).unwrap().next_id;
    for id in [1, second, second] {
        ed.set_selection(vec![Sel::Spline(T, id)]);
        ed.viaduct_selected(&mut assets, true);
    }
    let p = stand(&ed, pillar);
    assert!(p.windows(2).all(|w| (10.0..40.0).contains(&(w[1].y - w[0].y))), "{p:?}");
    assert_eq!(stand(&ed, is_end).len(), 2, "none where they meet");
    let _ = std::fs::remove_dir_all(&roots.content);
}

#[test]
fn pillars_keep_off_a_junction_whose_type_was_not_read_yet() {
    let (roots, mut assets) = content("viaduct-plate");
    let dir = roots.content.join("Sceneryobjects").join("plate");
    std::fs::create_dir_all(&dir).unwrap();
    let arm = |x: f64, y: f64| format!("[splinehelper]\r\nSplines\\road.sli\r\n{x}\r\n0\r\n{y}\r\n0\r\n0.1\r\n0\r\n\r\n");
    std::fs::write(dir.join("plate.sco"), format!("[friendlyname]\r\njunction\r\n\r\n[path]\r\n-10\r\n0\r\n0\r\n90\r\n0\r\n20\r\n0\r\n0\r\n0\r\n3\r\n0\r\n0\r\n\r\n{}{}", arm(-10.0, 0.0), arm(10.0, 0.0))).unwrap();
    let mut ed = editor(7.0, false);
    // where a pillar would stand
    ed.viaduct_selected(&mut assets, true);
    let was = stand(&ed, pillar)[3];
    ed.undo();
    let doc = ed.doc.as_mut().unwrap();
    let o = omsi_map::MapObject { id: 50, file: "Sceneryobjects\\plate\\plate.sco".into(), pos: [was.x, was.y, 0.0], ..Default::default() };
    doc.tiles.get_mut(&T).unwrap().tile.objects.push(o);
    ed.set_selection(vec![Sel::Spline(T, 1)]);
    ed.viaduct_selected(&mut assets, true);
    let p = stand(&ed, pillar);
    // (off its one lane, 3 m wide across the viaduct, and no farther than it must)
    let least = p.iter().map(|q| (q.y - was.y).abs()).fold(f64::MAX, f64::min);
    assert!((2.5..8.0).contains(&least), "{was:?} {p:?}");
    let _ = std::fs::remove_dir_all(&roots.content);
}
