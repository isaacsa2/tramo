//! A designed street network laid on hilly ground.

use glam::{DVec2, DVec3};
use tramo_roadnet as rn;

use super::design_build::DesignReport;
use super::helpers::surface_points;
use super::*;

/// The network of these ways over one tile of hills, laid; its folder (to be removed).
fn laid(tag: &str, ways: &[(&[(f64, f64)], &[(&str, &str)])]) -> (Editor, DesignReport, std::path::PathBuf) {
    let (ed, rep, _, dir) = laid_with(tag, ways, &[]);
    (ed, rep, dir)
}

/// The same with single points (`traffic_calming=*`).
fn laid_with(tag: &str, ways: &[(&[(f64, f64)], &[(&str, &str)])], calming: &[(f64, f64, &str)]) -> (Editor, DesignReport, rn::Design, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("tramo-design-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (omsi, content) = (dir.join("omsi"), dir.join("content"));
    std::fs::create_dir_all(omsi.join("Texture")).unwrap();
    std::fs::create_dir_all(content.join("maps")).unwrap();
    let asphalt = omsi.join("Texture").join("str_asphdrk.bmp");
    image::RgbImage::from_pixel(16, 16, image::Rgb([70, 70, 72])).save(&asphalt).unwrap();
    let mut doc = crate::selection::tests::flat_map(1);
    doc.dir = content.join("maps").join("Hills");
    for t in doc.tiles.values_mut() {
        let n = (t.terrain.heights.len() as f64).sqrt() as usize;
        for (i, h) in t.terrain.heights.iter_mut().enumerate() {
            let (x, y) = ((i % n) as f32 * 300.0 / (n - 1) as f32, (i / n) as f32 * 300.0 / (n - 1) as f32);
            *h = 30.0 + 7.0 * (x / 31.0).sin() * (y / 27.0).cos() + 0.04 * x;
        }
    }
    let mut ed = Editor::default();
    ed.content_dir = Some(content.clone());
    ed.open(doc);
    let mut nodes: std::collections::HashMap<(i64, i64), i64> = Default::default();
    let ways = ways
        .iter()
        .enumerate()
        .map(|(i, (pts, tags))| rn::Way {
            id: i as i64 + 1,
            nodes: pts
                .iter()
                .map(|p| {
                    let next = nodes.len() as i64 + 1;
                    *nodes.entry((p.0 as i64, p.1 as i64)).or_insert(next)
                })
                .collect(),
            pts: pts.iter().map(|p| DVec2::new(p.0, p.1)).collect(),
            tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        })
        .collect();
    let points = calming.iter().enumerate().map(|(i, p)| rn::Point { id: 1000 + i as i64, at: DVec2::new(p.0, p.1), tags: [("traffic_calming".to_string(), p.2.to_string())].into_iter().collect() }).collect();
    let input = rn::Input { ways, points, clip: rn::geom::Bbox { min: DVec2::ZERO, max: DVec2::splat(300.0) }, region: rn::Region::LatinAmerica, seed: 4, ..Default::default() };
    let design = rn::design(&input, &rn::Options { paths: false, props: true });
    let roots = crate::install::Roots { omsi: omsi.clone(), content: content.clone() };
    let mut assets = Assets::new(omsi, content);
    let looks = DesignLooks { asphalt: asphalt.clone(), paving: asphalt, bus_word: "BUS".into(), ..Default::default() };
    let rep = ed.build_design(&mut assets, &roots, &design, &looks);
    assert_eq!(rep.streets, design.streets.len(), "{:?}", rep.problems);
    (ed, rep, design, dir)
}

/// How far the ground stands over each road's surface, and lies under it: (the highest it
/// comes through, the deepest it lies), over the points `of` keeps.
fn through(ed: &Editor, half: f64, of: impl Fn(DVec3) -> bool) -> (f64, f64) {
    let doc = ed.doc.as_ref().unwrap();
    let mut out = (f64::MIN, f64::MIN);
    for (k, t) in &doc.tiles {
        for s in t.tile.splines.iter().filter(|s| !s.deleted && s.file.contains("rn_")) {
            let c = omsi_geometry::SplineCurve::from_map(s, crate::doc::tile_origin(*k));
            for p in surface_points(&c, half).filter(|p| of(*p)) {
                let Some(h) = doc.height_at(p.truncate()) else { continue };
                out = (out.0.max(h as f64 - p.z), out.1.max(p.z - h as f64));
            }
        }
    }
    assert!(out.0 > f64::MIN, "no road there");
    out
}

const STREET: &[(&str, &str)] = &[("highway", "residential")];

#[test]
fn streets_side_by_side_on_a_hill_stay_above_the_ground() {
    let (ed, rep, dir) = laid("hill", &[
        (&[(20.0, 150.0), (150.0, 150.0), (280.0, 150.0)], &[("highway", "secondary"), ("lanes", "4"), ("parking:both", "lane")]),
        (&[(150.0, 20.0), (150.0, 150.0), (150.0, 195.0), (150.0, 280.0)], STREET),
        (&[(20.0, 195.0), (150.0, 195.0), (280.0, 195.0)], STREET),
        // (a lane close beside the main road, a yard's way in)
        (&[(20.0, 132.0), (130.0, 134.0)], &[("highway", "service")]),
    ]);
    assert!(rep.junctions >= 2, "{} {:?}", rep.junctions, rep.problems);
    let (over, _) = through(&ed, 4.0, |_| true);
    assert!(over < 0.0, "the ground comes {over:.2} m through");
    // what stands on a street stands on its surface
    let q = DVec2::new(60.0, 150.0);
    let top = rep.top.at(q, None).expect("on the street");
    let ground = ed.doc.as_ref().unwrap().height_at(q).unwrap() as f64;
    assert!((0.1..1.0).contains(&(top - ground)), "{top} over {ground}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn under_a_bridge_the_ground_stays_where_it_was() {
    let (ed, _, dir) = laid("bridge", &[
        (&[(150.0, 20.0), (150.0, 280.0)], STREET),
        (&[(20.0, 150.0), (100.0, 150.0)], STREET),
        (&[(100.0, 150.0), (200.0, 150.0)], &[("highway", "residential"), ("bridge", "yes"), ("layer", "1")]),
        (&[(200.0, 150.0), (280.0, 150.0)], STREET),
    ]);
    let (over, _) = through(&ed, 3.0, |_| true);
    assert!(over < 0.0, "the ground comes {over:.2} m through");
    let (_, under) = through(&ed, 1.0, |p| (p.x - 150.0).abs() < 20.0 && (p.y - 150.0).abs() < 1.5);
    assert!(under > 4.0, "the bridge is only {under:.2} m up");
    // the hill beside them as it was
    let q = DVec2::new(60.0, 60.0);
    let was = 30.0 + 7.0 * (60.0f64 / 31.0).sin() * (60.0f64 / 27.0).cos() + 0.04 * 60.0;
    assert!((ed.doc.as_ref().unwrap().height_at(q).unwrap() as f64 - was).abs() < 0.4);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The limits on a map's roads, by where their middles are: (along x, km/h, how many lanes).
fn limits(ed: &Editor) -> Vec<(f64, f64, usize)> {
    let mut v: Vec<(f64, f64, usize)> = Vec::new();
    for (k, t) in &ed.doc.as_ref().unwrap().tiles {
        for s in t.tile.splines.iter().filter(|s| !s.deleted && s.file.contains("rn_")) {
            let c = omsi_geometry::SplineCurve::from_map(s, crate::doc::tile_origin(*k));
            let x = c.point_at(s.length * 0.5).x;
            let of: Vec<f64> = s.rules.iter().filter(|r| r.kind == "speedlimit").map(|r| r.value).collect();
            assert!(of.windows(2).all(|w| w[0] == w[1]), "one limit for all of a road's lanes");
            v.push((x as f64, of.first().copied().unwrap_or(0.0), of.len()));
        }
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

#[test]
fn a_streets_limit_is_on_its_lanes_and_a_lower_one_at_its_hump() {
    let road: &[(&str, &str)] = &[("highway", "residential"), ("maxspeed", "40")];
    let (ed, _, d, dir) = laid_with("calm", &[(&[(20.0, 150.0), (280.0, 150.0)], road)], &[(150.0, 150.4, "hump"), (155.0, 150.0, "bump"), (100.0, 200.0, "hump")]);
    // one of the two that are 5 m apart; none off the road
    assert_eq!(d.humps.len(), 1, "{:?}", d.humps);
    let v = limits(&ed);
    assert!(v.iter().all(|r| r.2 == 2), "both lanes: {v:?}");
    let slow: Vec<_> = v.iter().filter(|r| r.1 == 30.0).collect();
    assert_eq!(slow.len(), 1, "{v:?}");
    assert!((slow[0].0 - 150.0).abs() < 1.0, "{slow:?}");
    assert!(v.iter().filter(|r| r.1 == 40.0).count() >= 2, "{v:?}");
    // the signs: the hump's and the limit's, for each way, beside the road and not on it
    let signs = crate::street_calm::signs(&d, false);
    let of = |s: crate::street_calm::Sign| signs.iter().filter(|q| q.sign == s).collect::<Vec<_>>();
    for s in [crate::street_calm::Sign::Hump, crate::street_calm::Sign::Limit(40)] {
        let v = of(s);
        assert_eq!(v.len(), 2, "{signs:?}");
        for q in v {
            // (who drives east has it on the right, south of the road, and the other way round)
            assert_eq!((q.heading - 90.0).abs() < 1.0, q.at.y < 150.0, "{q:?}");
            assert!((q.at.y - 150.0).abs() > d.streets[0].section.roadway_width() * 0.5 + 0.3);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_street_without_a_limit_is_left_as_it_is() {
    let (ed, _, d, dir) = laid_with("nolimit", &[(&[(20.0, 150.0), (280.0, 150.0)], STREET)], &[]);
    assert!(d.net.streets[d.streets[0].street].maxspeed.is_some() || limits(&ed).iter().all(|r| r.2 == 0));
    let _ = std::fs::remove_dir_all(&dir);
}
