use super::*;
use crate::selection::tests::{add_object, add_spline, flat_map};

const K: TileKey = (0, 0);

/// A stand-in for the generator: a street of pieces with a house each and a tree, and the
/// ground raised by it; `at`: how far north it lies, `n`: its pieces.
fn town(ed: &mut Editor, at: f64, n: usize, house: &str) -> Report {
    let doc = ed.doc.as_mut().unwrap();
    ed.history.begin("town");
    ed.history.touch_tile(doc, K);
    ed.history.touch_global(doc);
    let ids: Vec<i64> = (0..n).map(|_| doc.new_id()).collect();
    for (i, id) in ids.iter().enumerate() {
        let x = 20.0 + 40.0 * i as f64;
        add_spline(doc, K, *id, x, at, 90.0, 40.0, if i > 0 { ids[i - 1] } else { 0 }, ids.get(i + 1).copied().unwrap_or(0));
        doc.tiles.get_mut(&K).unwrap().tile.splines.last_mut().unwrap().file = "Splines\\Tramo\\rn_1a2b.sli".into();
        let id = doc.new_id();
        add_object(doc, K, id, x + 20.0, at + 15.0);
        doc.tiles.get_mut(&K).unwrap().tile.objects.last_mut().unwrap().file = format!("Sceneryobjects\\Tramo\\Buildings\\T\\{house}{i}.sco");
        let id = doc.new_id();
        add_object(doc, K, id, x + 5.0, at - 8.0);
        doc.tiles.get_mut(&K).unwrap().tile.objects.last_mut().unwrap().file = "Sceneryobjects\\tree_1.sco".into();
    }
    let t = doc.tiles.get_mut(&K).unwrap();
    for h in &mut t.terrain.heights[..200] {
        *h += 2.0;
    }
    t.touch_content();
    ed.history.commit();
    Report { roads: n, ..Default::default() }
}

struct Map {
    ed: Editor,
    assets: Assets,
}

impl Map {
    /// A map with an own house (IDCode 5) on it, generated once.
    fn new() -> Map {
        let mut doc = flat_map(2);
        add_object(&mut doc, K, 5, 250.0, 250.0);
        let mut ed = Editor::default();
        ed.open(doc);
        let none = std::env::temp_dir().join("tramo-again-none");
        let mut m = Map { ed, assets: Assets::new(none.clone(), none) };
        assert!(m.generate(100.0, 4, "B").is_none(), "nothing to keep the first time");
        m
    }

    fn generate(&mut self, at: f64, n: usize, house: &str) -> Option<Counts> {
        generate(&mut self.ed, &mut self.assets, &Plan::default(), &Options::default(), How::Again, &mut |ed, _| town(ed, at, n, house)).1
    }

    fn doc(&self) -> &Document {
        self.ed.doc.as_ref().unwrap()
    }

    fn tile(&mut self) -> &mut TileDoc {
        self.ed.doc.as_mut().unwrap().tiles.get_mut(&K).unwrap()
    }

    fn object(&self, id: i64) -> Option<&MapObject> {
        self.doc().tiles.values().flat_map(|t| &t.tile.objects).find(|o| o.id == id)
    }

    fn roads(&self) -> Vec<i64> {
        self.doc().tiles[&K].tile.splines.iter().map(|s| s.id).collect()
    }

    fn of(&self, file: &str) -> Vec<i64> {
        self.doc().tiles.values().flat_map(|t| &t.tile.objects).filter(|o| o.file.contains(file)).map(|o| o.id).collect()
    }
}

#[test]
fn the_same_plan_again_changes_nothing() {
    let mut m = Map::new();
    let before = m.doc().tiles.clone();
    let c = m.generate(100.0, 4, "B").unwrap();
    assert_eq!((c.added, c.renewed, c.gone, c.changed, c.yours), (0, 0, 0, 0, 0), "{c:?}");
    for (k, t) in &before {
        assert!(same_tile(t, &m.doc().tiles[k]), "{k:?}");
    }
    assert!(m.object(5).is_some());
}

#[test]
fn what_was_done_by_hand_stays_and_the_rest_follows_the_plan() {
    let mut m = Map::new();
    let (roads, houses, trees) = (m.roads(), m.of("Buildings"), m.of("tree_1"));
    let t = m.tile();
    // moved, given another file, deleted; one of the user's own hung on a house
    t.tile.objects.iter_mut().find(|o| o.id == houses[0]).unwrap().pos[0] += 3.0;
    t.tile.objects.iter_mut().find(|o| o.id == houses[1]).unwrap().file = "Sceneryobjects\\mine.sco".into();
    t.tile.objects.retain(|o| o.id != trees[2]);
    t.terrain.heights[7] += 1.5;
    add_object(m.ed.doc.as_mut().unwrap(), K, 9_000, 200.0, 40.0);
    // the houses are made anew under other names, and the street goes on
    let c = m.generate(100.0, 5, "C").unwrap();
    assert_eq!(m.roads()[..4], roads, "the streets keep their IDCodes");
    assert_eq!(m.roads().len(), 5);
    let (a, b, d) = (m.object(houses[0]).unwrap(), m.object(houses[1]).unwrap(), m.object(houses[2]).unwrap());
    assert!((a.pos[0] - 43.0).abs() < 1e-6 && a.file.ends_with("C0.sco"), "moved by the user, made anew by the plan: {a:?}");
    assert_eq!(b.file, "Sceneryobjects\\mine.sco");
    assert!(d.file.ends_with("C2.sco"));
    assert!(m.object(trees[2]).is_none() && m.of("tree_1").len() == 4, "a tree taken away stays away");
    assert!(m.object(9_000).is_some() && m.object(5).is_some());
    let h = &m.doc().tiles[&K].terrain.heights;
    assert!((h[7] - 3.5).abs() < 1e-4 && (h[8] - 2.0).abs() < 1e-4 && h[300] == 0.0, "{} {} {}", h[7], h[8], h[300]);
    assert_eq!((c.yours, c.changed, c.taken_away, c.added, c.gone), (1, 2, 1, 3, 0), "{c:?}");
    // the links run through the old pieces and the new one
    let s = &m.doc().tiles[&K].tile.splines;
    assert_eq!((s[3].next_id, s[4].prev_id), (s[4].id, s[3].id));
}

#[test]
fn it_holds_again_and_again() {
    let mut m = Map::new();
    let (houses, trees) = (m.of("Buildings"), m.of("tree_1"));
    let t = m.tile();
    t.tile.objects.iter_mut().find(|o| o.id == houses[0]).unwrap().pos[0] += 3.0;
    t.tile.objects.retain(|o| o.id != trees[2]);
    t.terrain.heights[7] += 1.5;
    for (n, house) in [(5, "C"), (3, "D"), (4, "E")] {
        m.generate(100.0, n, house).unwrap();
        let a = m.object(houses[0]).unwrap();
        assert!((a.pos[0] - 43.0).abs() < 1e-6 && a.file.ends_with(&format!("{house}0.sco")), "{a:?}");
        assert!((m.doc().tiles[&K].terrain.heights[7] - 3.5).abs() < 1e-4);
        assert_eq!(m.of("tree_1").len(), n - 1, "with {n} pieces");
        assert_eq!(m.roads().len(), n);
    }
}

#[test]
fn a_plan_without_a_thing_takes_it_away_unless_it_is_the_users() {
    let mut m = Map::new();
    let (roads, houses, trees) = (m.roads(), m.of("Buildings"), m.of("tree_1"));
    let t = m.tile();
    t.tile.objects.iter_mut().find(|o| o.id == houses[3]).unwrap().rot[0] = 30.0;
    t.tile.splines.iter_mut().find(|s| s.id == roads[3]).unwrap().length = 30.0;
    // (a stop of the timetable's counts as used, whatever the plan says)
    m.ed.doc.as_mut().unwrap().timetable.trips.push(omsi_timetable::Trip { stations: vec![trees[3]], ..Default::default() });
    let c = m.generate(100.0, 2, "B").unwrap();
    assert_eq!(m.roads(), [roads[0], roads[1], roads[3]]);
    assert_eq!(m.of("Buildings"), [houses[0], houses[1], houses[3]]);
    assert!(m.object(trees[2]).is_none() && m.object(trees[3]).is_some());
    assert_eq!((c.kept_over, c.gone), (3, 3), "{c:?}");
    // the kept piece hung on one that is gone now: its end is free
    let s = &m.doc().tiles[&K].tile.splines;
    assert_eq!((s[1].next_id, s[2].prev_id), (0, 0));
}

#[test]
fn a_street_the_user_took_away_or_moved_is_not_laid_again_beside() {
    let mut m = Map::new();
    let roads = m.roads();
    m.ed.doc.as_mut().unwrap().delete_spline(K, roads[1]);
    let t = m.tile();
    let s = t.tile.splines.iter_mut().find(|s| s.id == roads[2]).unwrap();
    (s.pos[1], s.length) = (101.0, 35.0);
    // the plan cuts the same street into other pieces: none of them is the old one, two lie on it
    let cut = |ed: &mut Editor| {
        town(ed, 100.0, 4, "B");
        let doc = ed.doc.as_mut().unwrap();
        let t = doc.tiles.get_mut(&K).unwrap();
        for s in t.tile.splines.iter_mut() {
            (s.pos[0], s.length) = (s.pos[0] + 5.0, 34.0);
        }
        Report::default()
    };
    let c = generate(&mut m.ed, &mut m.assets, &Plan::default(), &Options::default(), How::Again, &mut |ed, _| cut(ed)).1.unwrap();
    let left = m.roads();
    assert!(!left.contains(&roads[1]) && left.contains(&roads[2]));
    assert_eq!((left.len(), c.left_out), (3, 2), "{c:?} {left:?}");
}

#[test]
fn a_thing_moved_to_another_tile_is_one_thing_still() {
    let mut m = Map::new();
    let house = m.of("Buildings")[0];
    let doc = m.ed.doc.as_mut().unwrap();
    let t = doc.tiles.get_mut(&K).unwrap();
    let i = t.tile.objects.iter().position(|o| o.id == house).unwrap();
    let mut o = t.tile.objects.remove(i);
    o.pos[0] = 12.0;
    doc.tiles.get_mut(&(1, 0)).unwrap().tile.objects.push(o);
    for _ in 0..2 {
        m.generate(100.0, 4, "C").unwrap();
        let at: Vec<TileKey> = m.doc().tiles.iter().filter(|(_, t)| t.tile.objects.iter().any(|o| o.id == house)).map(|(k, _)| *k).collect();
        assert_eq!(at, [(1, 0)]);
        assert!(m.object(house).unwrap().file.ends_with("C0.sco"));
    }
}

#[test]
fn the_record_goes_with_undo_the_files_and_the_map() {
    let mut m = Map::new();
    let first = m.doc().generated.clone();
    let house = m.of("Buildings")[0];
    m.tile().tile.objects.iter_mut().find(|o| o.id == house).unwrap().pos[0] += 3.0;
    m.generate(100.0, 5, "C").unwrap();
    assert!(!m.doc().generated.same(&first));
    // one step
    m.ed.history.undo(m.ed.doc.as_mut().unwrap());
    assert!(m.doc().generated.same(&first) && m.roads().len() == 4);
    m.generate(100.0, 4, "C").unwrap();
    assert!((m.object(house).unwrap().pos[0] - 43.0).abs() < 1e-6);
    // written and read
    let dir = std::env::temp_dir().join(format!("tramo-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(crate::own::FOLDER)).unwrap();
    crate::doc::safe::commit(&[m.doc().generated.plan(&dir).unwrap()]).unwrap();
    let back = Generated::load(&dir);
    let doc = m.ed.doc.as_mut().unwrap();
    let (a, b) = (back.record.as_ref().unwrap().unpack(doc).unwrap(), doc.generated.record.as_ref().unwrap().unpack(doc).unwrap());
    assert!(a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| same_tile(&a.1.after, &b.1.after) && same_tile(&a.1.before, &b.1.before)));
    // a map put back from before it is not what the record is about
    doc.generated = back;
    doc.global.next_id_code = 50;
    assert!(record_of(doc).is_none());
    // a broken file is no record
    let f = file(&dir);
    let bytes = std::fs::read(&f).unwrap();
    std::fs::write(&f, &bytes[..bytes.len() / 2]).unwrap();
    assert!(Generated::load(&dir).record.is_none_or(|r| r.unpack(m.doc()).is_none()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn paint_stays_where_it_was_painted_and_follows_its_layer() {
    let mut m = Map::new();
    let layer = |n: &str| omsi_map::GroundTex { texture: n.into(), ..Default::default() };
    let doc = m.ed.doc.as_mut().unwrap();
    doc.global.ground_textures = vec![layer("base.bmp"), layer("grass.bmp")];
    doc.sync_mask_slots();
    let size = crate::doc::mask_size(&doc.global.ground_textures[1]).pow(2);
    let lay = |v: u8| move |ed: &mut Editor, _: &mut Assets| {
        let doc = ed.doc.as_mut().unwrap();
        let i = doc.global.ground_textures.iter().position(|g| g.texture == "grass.bmp").unwrap();
        doc.tiles.get_mut(&K).unwrap().masks[i] = Some(vec![v; size]);
        town(ed, 100.0, 4, "B")
    };
    let go = |m: &mut Map, v: u8| generate(&mut m.ed, &mut m.assets, &Plan::default(), &Options::default(), How::Again, &mut lay(v)).1.unwrap();
    go(&mut m, 100);
    m.tile().masks[1].as_mut().unwrap()[3] = 7;
    // (and a layer put before it)
    let doc = m.ed.doc.as_mut().unwrap();
    doc.global.ground_textures.insert(1, layer("sand.bmp"));
    for t in doc.tiles.values_mut() {
        t.masks.insert(1, None);
    }
    go(&mut m, 200);
    let t = &m.doc().tiles[&K];
    let g = t.masks[2].as_ref().unwrap();
    assert_eq!((g[2], g[3], g[4]), (200, 7, 200));
    assert!(t.masks[1].is_none());
}

#[test]
fn new_land_adds_to_the_record() {
    let mut m = Map::new();
    let house = m.of("Buildings")[0];
    m.tile().tile.objects.iter_mut().find(|o| o.id == house).unwrap().pos[0] += 3.0;
    let mut plan = Plan::default();
    plan.only = Some([(1, 0)].into());
    let mut new = 0;
    let (_, c) = generate(&mut m.ed, &mut m.assets, &plan, &Options::default(), How::Again, &mut |ed, _| {
        let doc = ed.doc.as_mut().unwrap();
        ed.history.begin("land");
        ed.history.touch_tile(doc, (1, 0));
        new = doc.new_id();
        add_object(doc, (1, 0), new, 50.0, 50.0);
        doc.tiles.get_mut(&(1, 0)).unwrap().touch_content();
        ed.history.commit();
        Report::default()
    });
    assert!(c.is_none());
    assert_eq!(record_of(m.doc()).unwrap().head.tiles, [(0, 0), (1, 0)]);
    // the whole of it again, without what stood on the new land
    m.generate(100.0, 4, "B").unwrap();
    assert!(m.object(new).is_none(), "the generator's, and no longer in the plan");
    assert!((m.object(house).unwrap().pos[0] - 43.0).abs() < 1e-6, "still the user's");
}

#[test]
fn a_building_does_not_go_where_the_users_stands() {
    let obj = |id: i64, file: &str, x: f64, y: f64| Obj { k: K, hung: false, o: MapObject { id, file: file.into(), pos: [x, y, 0.0], ..Default::default() } };
    let tile = |l: Vec<Obj>| -> Tiles {
        let mut t = TileDoc::new_flat(0.0);
        t.tile.objects = l.into_iter().map(|o| o.o).collect();
        [(K, t)].into()
    };
    let around = Around { large: ["a.sco", "b.sco"].map(|f| (f.to_string(), (DVec2::ZERO, DVec2::new(20.0, 10.0)))).into(), ..Default::default() };
    // (the new one's middle at 65, 55 is on the user's, 50..70 by 48..58; the other's is not)
    let (out, c) = join(&tile(vec![]), &tile(vec![obj(1, "a.sco", 50.0, 48.0)]), &tile(vec![obj(2, "b.sco", 55.0, 50.0), obj(3, "b.sco", 90.0, 50.0)]), &around);
    assert_eq!(out[&K].tile.objects.iter().map(|o| o.id).collect::<Vec<_>>(), [1, 3]);
    assert_eq!((c.yours, c.left_out, c.added), (1, 1, 1));
}

#[test]
fn things_are_known_again_by_their_sort() {
    for (a, b) in [("Sceneryobjects\\Tramo\\Town\\cj_0a1b\\cj_0a1b.sco", "Sceneryobjects\\Tramo\\Town\\cj_ffee\\cj_ffee.sco"), ("Splines\\Tramo\\rn_12.sli", "Splines\\Tramo\\rn_ab.sli"), ("Sceneryobjects\\Tramo\\Buildings\\T\\Bfa1.sco", "Sceneryobjects\\Tramo\\Buildings\\T\\B09c.sco"), ("Sceneryobjects\\Trees\\Oak_10.sco", "Sceneryobjects\\Trees2\\oak_12.sco")] {
        assert_eq!(kind(a), kind(b));
    }
    assert_ne!(kind("Sceneryobjects\\Tramo\\Props\\Humps\\H1\\H1.sco"), kind("Sceneryobjects\\Tramo\\Props\\TrafficSign\\S1\\TrafficSign_S1.sco"));
    assert_ne!(kind("Sceneryobjects\\Tramo\\Town\\rn_end_1\\rn_end_1.sco"), kind("Sceneryobjects\\Tramo\\Town\\cj_1\\cj_1.sco"));
}
