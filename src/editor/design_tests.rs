//! A designed street network laid on hilly ground.

use glam::{DVec2, DVec3};
use tramo_roadnet as rn;

use super::design_build::DesignReport;
use super::helpers::surface_points;
use super::*;

/// The network of these ways over one tile of hills, laid; its folder (to be removed).
fn laid(tag: &str, ways: &[(&[(f64, f64)], &[(&str, &str)])]) -> (Editor, DesignReport, std::path::PathBuf) {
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
    let input = rn::Input { ways, clip: rn::geom::Bbox { min: DVec2::ZERO, max: DVec2::splat(300.0) }, region: rn::Region::LatinAmerica, seed: 4, ..Default::default() };
    let design = rn::design(&input, &rn::Options { paths: false, props: true });
    let roots = crate::install::Roots { omsi: omsi.clone(), content: content.clone() };
    let mut assets = Assets::new(omsi, content);
    let looks = DesignLooks { asphalt: asphalt.clone(), paving: asphalt, bus_word: "BUS".into(), ..Default::default() };
    let rep = ed.build_design(&mut assets, &roots, &design, &looks);
    assert_eq!(rep.streets, design.streets.len(), "{:?}", rep.problems);
    (ed, rep, dir)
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
