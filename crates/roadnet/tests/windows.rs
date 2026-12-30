//! A town cut out anywhere: the area asked for ends in the middle of junctions, dual
//! carriageways and roundabouts, and OSM's ways end with it.

use tramo_roadnet::geom::{hash01, Bbox, V2};
use tramo_roadnet::{design, Input, Options, Way};

/// A dual carriageway crossing a grid of streets, and a roundabout with four arms.
fn town() -> Vec<Way> {
    let mut ways: Vec<Way> = Vec::new();
    let mut nodes: std::collections::HashMap<(i64, i64), i64> = Default::default();
    let mut way = |pts: &[(f64, f64)], tags: &[(&str, &str)]| {
        let ids = pts
            .iter()
            .map(|p| {
                let next = nodes.len() as i64 + 1;
                *nodes.entry(((p.0 * 100.0).round() as i64, (p.1 * 100.0).round() as i64)).or_insert(next)
            })
            .collect();
        ways.push(Way { id: ways.len() as i64 + 1, nodes: ids, pts: pts.iter().map(|p| V2::new(p.0, p.1)).collect(), tags: tags.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() });
    };
    let xs = [-240.0, -160.0, -80.0, 0.0, 80.0, 160.0];
    let (south, north) = (-6.0, 6.0);
    let cut = |y: f64| -> Vec<(f64, f64)> { xs.iter().map(|x| (*x, y)).collect() };
    way(&cut(south), &[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("name", "Avenue")]);
    way(&cut(north).into_iter().rev().collect::<Vec<_>>(), &[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("name", "Avenue")]);
    for x in xs {
        way(&[(x, -160.0), (x, -80.0), (x, south), (x, north), (x, 80.0), (x, 160.0)], &[("highway", "residential")]);
    }
    for y in [-160.0, -80.0, 80.0, 160.0] {
        way(&cut(y), &[("highway", if y == 80.0 { "tertiary" } else { "residential" })]);
    }
    let ring: Vec<(f64, f64)> = (0..=16).map(|k| (k as f64 * std::f64::consts::TAU / 16.0).sin_cos()).map(|(s, c)| (230.0 + 16.0 * c, 80.0 + 16.0 * s)).collect();
    way(&ring, &[("highway", "tertiary"), ("junction", "roundabout"), ("oneway", "yes")]);
    way(&[(160.0, 80.0), ring[8]], &[("highway", "tertiary")]);
    way(&[ring[0], (300.0, 80.0)], &[("highway", "tertiary")]);
    way(&[ring[4], (230.0, 160.0)], &[("highway", "residential")]);
    ways
}

#[test]
fn a_town_cut_anywhere_is_designed_and_every_junction_joins_something() {
    let town = town();
    for i in 0..400i64 {
        let h = |k| hash01(i, k, 5);
        let centre = V2::new(h(1) * 560.0 - 260.0, h(2) * 340.0 - 170.0);
        let half = V2::new(12.0 + h(3) * 120.0, 12.0 + h(4) * 120.0);
        let clip = Bbox { min: centre - half, max: centre + half };
        // (half of the time some streets are not asked for, and the ways end with the area)
        let keep = if h(5) < 0.5 { h(6) } else { 1.0 };
        let mut ways: Vec<Way> = town.iter().filter(|w| hash01(w.id, 9, i as u64) < keep).cloned().collect();
        if h(7) < 0.6 {
            ways.retain_mut(|w| {
                let inside: Vec<usize> = (0..w.pts.len()).filter(|j| clip.contains(w.pts[*j])).collect();
                let (Some(a), Some(b)) = (inside.first(), inside.last()) else { return false };
                let (a, b) = (a.saturating_sub(1), (b + 1).min(w.pts.len() - 1));
                w.pts = w.pts[a..=b].to_vec();
                w.nodes = w.nodes[a..=b].to_vec();
                w.pts.len() > 1
            });
        }
        let d = design(&Input { ways, clip, seed: i as u64, ..Default::default() }, &Options::default());
        for j in &d.layout.junctions {
            assert!(j.arms.len() >= 2, "window {i}: a junction of {} arms", j.arms.len());
        }
    }
}
