//! A bus stop put down with one click: on the right footway, the right way round.

use std::sync::Arc;

use omsi_scenery::{sli::HeightProfile, PathDef, Spline};

use super::*;
use crate::assets::{Slot, SplineModel};
use crate::selection::tests::{add_spline, flat_map};

/// A road type of `lanes` (x, direction) 3.5 m wide and `heights` (from, to, height).
fn road(lanes: &[(f32, i32)], heights: &[(f32, f32, f32)]) -> SplineModel {
    SplineModel {
        def: Spline {
            paths: lanes.iter().map(|&(x, direction)| PathDef { kind: 0, start: [x, 0.0, 0.0], width: 3.5, direction, ..Default::default() }).collect(),
            height_profiles: heights.iter().map(|&(x0, x1, z)| HeightProfile { x0, x1, z0: z, z1: z }).collect(),
            ..Default::default()
        },
        materials: Vec::new(),
        half_width: 9.0, extra: Vec::new(),
    }
}

/// Two lanes with a parking lane beside each (the kerb 3.5 m from the lane's middle) and
/// footways 20 cm up.
fn street() -> SplineModel {
    road(&[(2.0, 0), (-2.0, 1)], &[(-5.5, 5.5, 0.0), (5.5, 8.5, 0.2), (-8.5, -5.5, 0.2)])
}

/// The Game logic tool with a stop in hand, on a map whose roads (x, mirrored) of type `m`
/// run north for 160 m.
fn setup(m: SplineModel, roads: &[(f64, bool)]) -> (Editor, Assets, Library) {
    let mut doc = flat_map(1);
    for (i, (x, mirror)) in roads.iter().enumerate() {
        add_spline(&mut doc, (0, 0), 3 + i as i64, *x, 20.0, 0.0, 160.0, 0, 0);
        doc.tiles.get_mut(&(0, 0)).unwrap().tile.splines[i].mirror = *mirror;
    }
    let mut assets = Assets::new(std::path::PathBuf::new(), std::path::PathBuf::new());
    assets.splines.insert("splines\\road.sli".into(), Slot::Ready(Arc::new(m)));
    let mut lib = crate::library::roads_for_tests(&[("stop.sco", 0.0)]);
    lib.assets[0].is_bus_stop = true;
    let mut ed = Editor::default();
    ed.open(doc);
    ed.set_tool(Tool::Logic);
    ed.set_logic(LogicMode::Stops);
    ed.object_type = Some("stop.sco".into());
    (ed, assets, lib)
}

/// One click at (`x`, `y`): the stops there are then (x, y, height, heading), the last first.
fn click(ed: &mut Editor, assets: &mut Assets, lib: &Library, x: f64, y: f64) -> Vec<[f64; 4]> {
    ed.hover_point(assets, lib, DVec3::new(x, y, 0.0));
    ed.left_press(assets, lib, false);
    ed.tick(assets, 0.0, false);
    let round = |v: f64| (v * 100.0).round() / 100.0;
    ed.doc.as_ref().unwrap().tiles[&(0, 0)].tile.objects.iter().rev().map(|o| [round(o.pos[0]), round(o.pos[1]), round(o.pos[2]), round(o.rot[0].rem_euclid(360.0)) % 360.0]).collect()
}

#[test]
fn a_stop_goes_onto_the_footway_of_the_side_clicked_facing_its_traffic() {
    let (mut ed, mut assets, lib) = setup(street(), &[(100.0, false)]);
    ed.stop_both_sides = false;
    // (on the asphalt or out on the grass: a metre behind the kerb, as high as the footway)
    let right = [106.5, 100.0, 0.2, 0.0];
    assert_eq!(click(&mut ed, &mut assets, &lib, 103.0, 100.0), [right]);
    assert_eq!(click(&mut ed, &mut assets, &lib, 112.0, 130.0)[0], [106.5, 130.0, 0.2, 0.0]);
    assert_eq!(click(&mut ed, &mut assets, &lib, 94.0, 100.0)[0], [93.5, 100.0, 0.2, 180.0]);
}

#[test]
fn one_click_places_the_pair_and_one_undo_takes_it_back() {
    let (mut ed, mut assets, lib) = setup(street(), &[(100.0, false)]);
    assert_eq!(click(&mut ed, &mut assets, &lib, 107.0, 100.0), [[93.5, 100.0, 0.2, 180.0], [106.5, 100.0, 0.2, 0.0]]);
    let names: Vec<String> = crate::stops::all(ed.doc.as_ref().unwrap()).into_iter().map(|s| s.name).collect();
    assert_eq!(names[0], names[1]);
    ed.undo();
    assert!(ed.doc.as_ref().unwrap().tiles[&(0, 0)].tile.objects.is_empty());
}

#[test]
fn the_kerb_is_found_on_mirrored_and_left_hand_roads() {
    // a type with its kerbs 5.5 m to its right and 4 m to its left, laid mirrored
    let m = road(&[(2.0, 0), (-2.0, 1)], &[(-4.0, 5.5, 0.0), (5.5, 8.5, 0.2)]);
    let (mut ed, mut assets, lib) = setup(m, &[(100.0, true)]);
    ed.stop_both_sides = false;
    // (nothing beyond the kerb: on the ground)
    assert_eq!(click(&mut ed, &mut assets, &lib, 103.0, 100.0), [[105.0, 100.0, 0.0, 0.0]]);
    assert_eq!(click(&mut ed, &mut assets, &lib, 97.0, 100.0)[0], [93.5, 100.0, 0.2, 180.0]);
    let (mut ed, mut assets, lib) = setup(road(&[(2.0, 1), (-2.0, 0)], &[(-5.5, 5.5, 0.0)]), &[(100.0, false)]);
    ed.doc.as_mut().unwrap().global.left_hand_traffic = true;
    ed.stop_both_sides = false;
    assert_eq!(click(&mut ed, &mut assets, &lib, 103.0, 100.0), [[106.5, 100.0, 0.0, 180.0]]);
}

#[test]
fn a_lane_driven_both_ways_has_the_stop_on_the_side_clicked() {
    let (mut ed, mut assets, lib) = setup(road(&[(0.0, 2)], &[(-2.0, 2.0, 0.0)]), &[(100.0, false)]);
    ed.stop_both_sides = false;
    assert_eq!(click(&mut ed, &mut assets, &lib, 102.0, 100.0), [[103.0, 100.0, 0.0, 0.0]]);
    assert_eq!(click(&mut ed, &mut assets, &lib, 98.0, 130.0)[0], [97.0, 130.0, 0.0, 180.0]);
    ed.stop_both_sides = true;
    assert_eq!(click(&mut ed, &mut assets, &lib, 102.0, 60.0)[..2], [[97.0, 60.0, 0.0, 180.0], [103.0, 60.0, 0.0, 0.0]]);
}

#[test]
fn a_stop_never_stands_on_the_lane_beside() {
    // (a one-way carriageway of two roads laid side by side)
    let lane = || road(&[(0.0, 0)], &[(-1.75, 1.75, 0.0)]);
    let (mut ed, mut assets, lib) = setup(lane(), &[(100.0, false), (103.5, false)]);
    assert_eq!(click(&mut ed, &mut assets, &lib, 99.0, 100.0), [[106.25, 100.0, 0.0, 0.0]]);
    // a road type that says nothing of its height: as far from the lane as ever
    let (mut ed, mut assets, lib) = setup(road(&[(0.0, 0)], &[]), &[(100.0, false)]);
    assert_eq!(click(&mut ed, &mut assets, &lib, 99.0, 100.0), [[103.2, 100.0, 0.0, 0.0]]);
}
