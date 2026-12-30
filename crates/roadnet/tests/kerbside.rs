//! What OSM says is at a street's kerbs (cycle lanes, parking lanes) and which lanes are the
//! buses': read, given room in the cross-section, and cars put in the bays.

use tramo_roadnet::geom::{Bbox, V2};
use tramo_roadnet::props::{bay_step, PropKind};
use tramo_roadnet::section::Section;
use tramo_roadnet::streets::Bays;
use tramo_roadnet::{design, Design, Input, Options, Region, Way};

/// A straight street 400 m long, east, with these tags.
fn street(tags: &[(&str, &str)], region: Region, left_hand: bool) -> Design {
    let mut t: Vec<(&str, &str)> = vec![("highway", "secondary"), ("name", "Rua A")];
    for (k, v) in tags {
        t.retain(|x| x.0 != *k);
        t.push((k, v));
    }
    let ways = vec![Way { id: 1, nodes: vec![1, 2], pts: vec![V2::new(-200.0, 0.0), V2::new(200.0, 0.0)], tags: t.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }];
    let input = Input { ways, clip: Bbox { min: V2::splat(-300.0), max: V2::splat(300.0) }, region, left_hand, seed: 3, ..Default::default() };
    design(&input, &Options { paths: true, props: true })
}

/// Its section, looking east.
fn section(d: &Design) -> Section {
    let st = &d.streets[0];
    if st.segs[0].heading > 180.0 { st.section.reversed() } else { st.section.clone() }
}

#[test]
fn a_cycle_lane_gets_its_room_on_its_side() {
    let s = section(&street(&[("lanes", "2"), ("cycleway:right", "lane"), ("cycleway:right:width", "1.8"), ("cycleway:right:surface:colour", "red"), ("parking:both", "no")], Region::CentralEurope, false));
    assert_eq!((s.sides[0].bike, s.sides[1].bike), (0.0, 1.8));
    assert!(s.sides[1].bike_colour.is_some());
    assert!(s.sides[1].shoulder >= 1.8 && s.sides[1].shoulder < 2.5);
    assert_eq!((s.sides[0].parking, s.sides[1].parking), (0.0, 0.0), "none where OSM says none");
    // on both sides of a two-way street, on its right of a one-way one
    let both = section(&street(&[("cycleway", "lane")], Region::CentralEurope, false));
    assert!(both.sides.iter().all(|s| s.bike == 1.5 && s.bike_colour.is_none()));
    let one = section(&street(&[("cycleway", "lane"), ("oneway", "yes")], Region::CentralEurope, false));
    assert_eq!((one.sides[0].bike, one.sides[1].bike), (0.0, 1.5));
    // a track beside the road or a shared bus lane is no lane of the roadway
    for v in ["track", "separate", "share_busway", "no", "shared_lane"] {
        let s = section(&street(&[("cycleway:both", v)], Region::CentralEurope, false));
        assert!(s.sides.iter().all(|s| s.bike == 0.0), "{v}");
    }
}

#[test]
fn parking_as_mapped_now_and_before_with_cars_in_its_bays() {
    let d = street(&[("lanes", "2"), ("parking:left", "lane"), ("parking:left:orientation", "diagonal"), ("parking:right", "lane")], Region::LatinAmerica, false);
    let s = section(&d);
    assert_eq!((s.sides[0].bays, s.sides[1].bays), (Bays::Diagonal, Bays::Parallel));
    assert!(s.sides[0].parking > 4.0 && s.sides[1].parking == 2.0);
    assert!(tramo_roadnet::check::check(&d).is_empty());
    let cars: Vec<_> = d.props.iter().filter(|p| p.kind == PropKind::Car).collect();
    assert!((20..90).contains(&cars.len()), "{} cars", cars.len());
    for c in &cars {
        // in the lane, not on the driving lanes nor over the kerb
        let (side, off) = if c.at.y > 0.0 { (0, c.at.y) } else { (1, -c.at.y) };
        let sd = &s.sides[side];
        let (inner, outer) = (s.kerb_offset(side) - sd.shoulder, s.kerb_offset(side));
        assert!(off > inner && off < outer, "{off} of {inner}..{outer}");
        // in the middle of a bay
        let along = c.street.unwrap().1 / bay_step(sd.bays);
        assert!((along.fract() - 0.5).abs() < 1e-6);
        // those on the right of an eastbound street face east
        if side == 1 {
            assert!((c.heading - 90.0).abs() < 1.0, "{}", c.heading);
        }
    }
    let old = section(&street(&[("lanes", "2"), ("parking:lane:both", "parallel")], Region::CentralEurope, false));
    assert!(old.sides.iter().all(|s| s.parking == 2.0));
    let none = street(&[("parking:lane:both", "no_stopping")], Region::CentralEurope, false);
    assert!(section(&none).sides.iter().all(|s| s.parking == 0.0) && !none.props.iter().any(|p| p.kind == PropKind::Car));
}

#[test]
fn a_width_too_small_for_them_keeps_the_driving_lanes() {
    let s = section(&street(&[("lanes", "2"), ("width", "7"), ("parking:both", "lane"), ("cycleway:both", "lane")], Region::CentralEurope, false));
    assert!(s.sides.iter().all(|s| s.parking == 0.0 && s.bike == 0.0));
    let s = section(&street(&[("lanes", "2"), ("width", "14"), ("parking:both", "lane"), ("cycleway:both", "lane")], Region::CentralEurope, false));
    // (the gutters take a little of the parking lanes)
    assert!(s.sides.iter().all(|s| s.parking > 1.75 && s.parking <= 2.0 && s.bike == 1.5), "{:?}", s.sides);
    assert!((s.roadway_width() - 14.0).abs() < 0.6, "{}", s.roadway_width());
}

#[test]
fn the_buses_lanes() {
    let bus = |tags: &[(&str, &str)], lh: bool| section(&street(tags, Region::LatinAmerica, lh)).bus;
    // each lane said, from the left
    assert_eq!(bus(&[("oneway", "yes"), ("lanes", "4"), ("bus:lanes", "|||designated")], false), [0b1000, 0]);
    assert_eq!(bus(&[("oneway", "yes"), ("lanes", "3"), ("psv:lanes", "designated||")], false), [0b001, 0]);
    assert_eq!(bus(&[("lanes", "4"), ("bus:lanes:forward", "yes|designated"), ("bus:lanes:backward", "yes|designated")], false), [0b10, 0b10]);
    // a side, or only how many
    assert_eq!(bus(&[("oneway", "yes"), ("lanes", "3"), ("busway:right", "lane"), ("lanes:bus", "1")], false), [0b100, 0]);
    assert_eq!(bus(&[("oneway", "yes"), ("lanes", "3"), ("busway:left", "lane")], false), [0b001, 0]);
    assert_eq!(bus(&[("lanes", "4"), ("busway", "lane")], false), [0b10, 0b10]);
    assert_eq!(bus(&[("lanes", "4"), ("busway", "lane")], true), [0b01, 0b01]);
    assert_eq!(bus(&[("oneway", "yes"), ("lanes", "2"), ("lanes:bus", "1")], false), [0b10, 0]);
    assert_eq!(bus(&[("lanes", "4"), ("lanes:bus", "2")], false), [0b10, 0b10]);
    assert_eq!(bus(&[("lanes", "4"), ("lanes:bus:backward", "1")], false), [0, 0b10]);
    // "yes" is only allowed there, not the buses' own; and nothing said is nothing
    assert_eq!(bus(&[("lanes", "4"), ("bus:lanes:forward", "yes|yes")], false), [0, 0]);
    // a lane the street has not: its outermost
    assert_eq!(bus(&[("oneway", "yes"), ("lanes", "2"), ("bus:lanes", "||||designated")], false), [0b10, 0]);
}

#[test]
fn a_divided_road_keeps_each_ways_lanes_and_kerbs() {
    let w = |id: i64, a: (f64, f64), b: (f64, f64), n: [i64; 2]| Way {
        id,
        nodes: n.to_vec(),
        pts: vec![V2::new(a.0, a.1), V2::new(b.0, b.1)],
        tags: [("highway", "primary"), ("name", "Avenida B"), ("oneway", "yes"), ("lanes", "3"), ("busway:right", "lane"), ("cycleway:right", if id == 1 { "lane" } else { "no" })].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    };
    let ways = vec![w(1, (-250.0, -7.0), (250.0, -7.0), [1, 2]), w(2, (250.0, 7.0), (-250.0, 7.0), [3, 4])];
    let input = Input { ways, clip: Bbox { min: V2::splat(-200.0), max: V2::splat(200.0) }, region: Region::LatinAmerica, seed: 1, ..Default::default() };
    let d = design(&input, &Options { paths: true, props: false });
    assert!(d.net.streets.iter().any(|s| s.divided.is_some()), "one divided road");
    let st = d.streets.iter().find(|s| d.net.streets[s.street].divided.is_some()).unwrap();
    let s = if st.segs[0].heading > 180.0 { st.section.reversed() } else { st.section.clone() };
    assert_eq!(s.bus, [0b100, 0b100]);
    // (the eastbound carriageway is the southern one: the right looking east)
    assert_eq!((s.sides[0].bike, s.sides[1].bike > 0.0), (0.0, true));
}

#[test]
fn places_know_their_region() {
    for (lat, lon, want) in [
        (-23.55, -46.63, Region::LatinAmerica),
        (-34.6, -58.4, Region::LatinAmerica),
        (19.43, -99.13, Region::LatinAmerica),
        (25.67, -100.31, Region::LatinAmerica),
        (25.76, -80.19, Region::NorthAmerica),
        (29.76, -95.37, Region::NorthAmerica),
        (40.71, -74.0, Region::NorthAmerica),
        (52.52, 13.4, Region::CentralEurope),
        (38.72, -9.14, Region::SouthernEurope),
    ] {
        assert_eq!(Region::at(lat, lon), want, "{lat} {lon}");
    }
}
