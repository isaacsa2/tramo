//! Houses where OpenStreetMap has streets but no buildings, as in most of Brazil: lots along
//! both sides of the streets people live on, each with one of a few dozen houses, shops along
//! the through streets. Only where nothing is mapped round about, and clear of roads, water,
//! parks, schools and whatever else is drawn there. The same few models stand again and again
//! (turned, of another colour), so a whole town of them loads about as fast as a street.

use std::collections::HashMap;

use glam::DVec2;
use tramo_roadnet as rn;

use rn::props::Keepout;
use rn::topo::Kind;

use super::buildings::{chance, BuildingPlan, HeightFrom, Kit, Roof, Use};
use super::{Evidence, Options, Plan};
use crate::roads;

/// So many mapped buildings within about 150 m and the place is taken as mapped: what is empty
/// there is empty.
const MAPPED: usize = 8;
/// The side of the squares they are counted in (3 × 3 of them, m).
const CELL: f64 = 100.0;
/// The different houses, and the different shops.
const HOUSES: i64 = 48;
const SHOPS: i64 = 20;

/// How a region's houses stand on their streets.
struct Custom {
    /// Fronts and depths (least, most), the room between two houses, and from the sidewalk.
    front: (f64, f64),
    depth: (f64, f64),
    gap: (f64, f64),
    back: (f64, f64),
    /// Shares of houses of one storey and of flat roofs.
    single: f64,
    flat: f64,
    /// Lots left empty.
    empty: f64,
    /// Shops along the through streets.
    shops: bool,
}

fn custom(region: rn::Region) -> Custom {
    match region {
        // (wall to wall, at the sidewalk or behind a small yard)
        rn::Region::LatinAmerica => Custom { front: (6.0, 11.0), depth: (9.0, 15.0), gap: (0.0, 1.0), back: (0.2, 2.5), single: 0.65, flat: 0.35, empty: 0.08, shops: true },
        rn::Region::NorthAmerica => Custom { front: (10.0, 15.0), depth: (9.0, 12.0), gap: (4.0, 8.0), back: (6.0, 7.5), single: 0.5, flat: 0.0, empty: 0.06, shops: false },
        _ => Custom { front: (8.0, 12.0), depth: (8.0, 11.0), gap: (4.0, 8.0), back: (3.0, 4.5), single: 0.35, flat: 0.05, empty: 0.08, shops: false },
    }
}

/// One of the houses (or shops).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Model {
    number: i64,
    front: f64,
    depth: f64,
    levels: u32,
    roof: Roof,
    shop: bool,
}

fn model(number: i64, shop: bool, c: &Custom, seed: u64) -> Model {
    let n = number + if shop { 1000 } else { 0 };
    let u = |salt: u64| chance(n, seed, 100 + salt);
    // (whole half metres: a few sizes)
    let between = |r: (f64, f64), v: f64| ((r.0 + (r.1 - r.0) * v) * 2.0).round() / 2.0;
    let levels = if shop { 1 + (u(3) * 2.6) as u32 } else if u(3) < c.single { 1 } else { 2 };
    let roof = if shop || u(4) < c.flat { Roof::Flat } else if u(5) < 0.6 { Roof::Gabled } else { Roof::Hipped };
    let (front, depth) = if shop { ((7.0, 15.0), (11.0, 16.0)) } else { (c.front, c.depth) };
    Model { number: -1 - n, front: between(front, u(1)), depth: between(depth, u(2)), levels, roof, shop }
}

/// The least of a house's points to look at: its corners and every 1.5 m between, inside too.
fn samples(q: &[DVec2; 4]) -> Vec<DVec2> {
    let (u, v) = (q[1] - q[0], q[3] - q[0]);
    let (n, m) = ((u.length() / 1.5).ceil().max(1.0) as usize, (v.length() / 1.5).ceil().max(1.0) as usize);
    (0..=n).flat_map(|i| (0..=m).map(move |k| q[0] + u * (i as f64 / n as f64) + v * (k as f64 / m as f64))).collect()
}

/// Areas nobody's house stands on.
fn taken(a: &super::osm::Area) -> bool {
    let set = |k: &str| !a.tag(k).is_empty() && a.tag(k) != "no";
    set("natural") || set("leisure") || set("water") || set("amenity") || set("area:highway") || set("man_made") || a.tag("place") == "square" || (set("landuse") && !matches!(a.tag("landuse"), "residential" | "retail" | "commercial"))
}

/// Add them to the plan (its roads, buildings and water known).
pub fn fill(ev: &Evidence, opt: &Options, region: rn::Region, plan: &Plan) -> Vec<BuildingPlan> {
    let Some(r) = plan.roads.as_ref() else { return Vec::new() };
    let ways = custom(region);
    let paved = r.keepout();
    let mut mapped: HashMap<(i64, i64), usize> = HashMap::new();
    let cell = |p: DVec2| ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64);
    let mut stands = Keepout::new();
    for a in &ev.osm.areas {
        let building = !a.tag("building").is_empty() && a.tag("building") != "no";
        if !building && !taken(a) {
            continue;
        }
        for ring in &a.outer {
            let ring: Vec<DVec2> = ring.iter().map(|p| ev.world(*p)).collect();
            if ring.len() < 3 {
                continue;
            }
            if building {
                *mapped.entry(cell(ring.iter().copied().sum::<DVec2>() / ring.len() as f64)).or_default() += 1;
            }
            stands.add(ring);
        }
    }
    let known = |p: DVec2| {
        let (x, y) = cell(p);
        (-1..=1).flat_map(|i| (-1..=1).map(move |k| (x + i, y + k))).map(|c| mapped.get(&c).copied().unwrap_or(0)).sum::<usize>() >= MAPPED
    };
    // (tracks and streams are lines: a strip of each)
    for w in ev.osm.ways.iter().filter(|w| !w.tag("railway").is_empty() || !w.tag("waterway").is_empty()) {
        let line: Vec<DVec2> = w.pts.iter().map(|p| ev.world(*p)).collect();
        if line.len() >= 2 {
            stands.add(rn::geom::band(&line, 6.0, 6.0));
        }
    }
    let mut out: Vec<BuildingPlan> = Vec::new();
    let mut put = Keepout::new();
    // (the through streets first: the corner lots are theirs)
    let mut streets: Vec<_> = r.design.streets.iter().enumerate().collect();
    streets.sort_by_key(|(i, s)| (r.design.net.streets[s.street].kind.class(), *i));
    for (i, s) in streets {
        let st = &r.design.net.streets[s.street];
        let through = matches!(st.kind, Kind::Primary | Kind::Secondary | Kind::Tertiary);
        let lived = matches!(st.kind, Kind::Residential | Kind::LivingStreet) || (st.kind == Kind::Unclassified && !st.name.is_empty());
        if !(lived || through && (ways.shops || st.kind == Kind::Tertiary)) || st.tunnel || st.bridge || st.link || rn::section::class_of(st) == rn::section::StyleClass::Rural || r.design.lifts.get(i).is_some_and(|l| !l.is_empty()) {
            continue;
        }
        let axis = rn::geom::chain_points(&s.segs, 1.0);
        let len = rn::geom::length(&axis);
        for side in 0..2 {
            let mut t = 1.0;
            let mut n = 0i64;
            while t < len {
                n += 1;
                let id = (i as i64) << 20 | (side as i64) << 16 | n;
                let u = |salt: u64| chance(id, opt.seed, 200 + salt);
                let shop = ways.shops && u(1) < if through { 0.6 } else { 0.05 };
                let m = model((u(2) * if shop { SHOPS } else { HOUSES } as f64) as i64, shop, &ways, opt.seed);
                if t + m.front > len {
                    break;
                }
                let step = m.front + ways.gap.0 + (ways.gap.1 - ways.gap.0) * u(3);
                if u(4) < ways.empty {
                    t += step;
                    continue;
                }
                let (mid, along) = rn::geom::point_at(&axis, t + m.front / 2.0);
                let away = roads::right(roads::heading_of(along)) * if side == 0 { -1.0 } else { 1.0 };
                let heading = roads::heading_of(away);
                let back = if shop { 0.1 } else { ways.back.0 + (ways.back.1 - ways.back.0) * u(5) };
                let front = mid + away * (s.section.half_width(side) + back);
                let x = roads::right(heading);
                let c0 = front - x * (m.front / 2.0);
                let q = [c0, c0 + x * m.front, c0 + x * m.front + away * m.depth, c0 + away * m.depth];
                let pts = samples(&q);
                let free = !known(mid) && q.iter().all(|p| ev.inside(*p)) && !pts.iter().any(|p| paved.blocked(*p, 0.05) || put.blocked(*p, 0.0) || stands.blocked(*p, 1.0) || plan.water.iter().any(|w| super::buildings::inside(&w.outer, *p)));
                if !free {
                    t += 2.0;
                    continue;
                }
                put.add(q.to_vec());
                let storey = if m.shop { 3.4 } else { 3.0 };
                out.push(BuildingPlan {
                    osm_id: -id,
                    outline: q.to_vec(),
                    holes: Vec::new(),
                    height: storey * m.levels as f64,
                    roof_height: if m.roof == Roof::Flat { 0.0 } else { (m.front.min(m.depth) * 0.22).clamp(1.2, 2.6) },
                    levels: m.levels,
                    height_from: HeightFrom::Usual,
                    usage: if m.shop { Use::Commercial } else { Use::House },
                    roof: m.roof,
                    heading: roads::norm_deg(heading + 180.0),
                    model: None,
                    wall_colour: None,
                    roof_colour: None,
                    min_height: 0.0,
                    roof_direction: None,
                    roof_across: false,
                    roof_material: String::new(),
                    kit: Some(Kit { outline: vec![DVec2::ZERO, DVec2::new(m.front, 0.0), DVec2::new(m.front, m.depth), DVec2::new(0.0, m.depth)], heading, number: m.number }),
                });
                t += step;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A town of three streets, `mapped` buildings at its east end, a park along one side.
    fn town(mapped: usize) -> (Evidence, Options) {
        use super::super::osm::{Area, OsmData, Way};
        let georef = crate::geo::Georef::Local { at: DVec2::ZERO, lat: -12.27, lon: -38.95, rot: 0.0 };
        let ll = |x: f64, y: f64| georef.lat_lon(DVec2::new(x, y));
        let tags = |t: &[(&str, &str)]| t.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>();
        let way = |id: i64, pts: &[(f64, f64)], t: &[(&str, &str)]| Way { id, nodes: pts.iter().map(|p| (p.0 * 7919.0 + p.1) as i64).collect(), pts: pts.iter().map(|p| ll(p.0, p.1)).collect(), tags: tags(t) };
        let square = |id: i64, x: f64, y: f64, w: f64, h: f64, t: &[(&str, &str)]| Area { id, tags: tags(t), outer: vec![vec![ll(x, y), ll(x + w, y), ll(x + w, y + h), ll(x, y + h)]], inner: Vec::new() };
        let street = [("highway", "residential"), ("name", "Rua A")];
        let mut osm = OsmData { ways: vec![way(1, &[(0.0, 0.0), (300.0, 0.0)], &street), way(2, &[(300.0, 0.0), (900.0, 0.0)], &street), way(3, &[(300.0, 0.0), (300.0, 200.0)], &[("highway", "tertiary"), ("name", "Rua B")])], ..Default::default() };
        osm.areas.push(square(10, 20.0, 3.0, 200.0, 80.0, &[("leisure", "park")]));
        for k in 0..mapped {
            osm.areas.push(square(100 + k as i64, 700.0 + 12.0 * k as f64, 20.0, 10.0, 10.0, &[("building", "yes")]));
        }
        (Evidence { osm, georef, clip: (DVec2::splat(-50.0), DVec2::new(950.0, 250.0)), lidar: None }, Options { lamps: false, furniture: false, street_trees: false, ..Default::default() })
    }

    #[test]
    fn empty_streets_get_houses_clear_of_everything() {
        let (ev, opt) = town(0);
        let mut plan = Plan { roads: Some(super::super::roads::plan(&ev, &opt)), ..Default::default() };
        plan.buildings = fill(&ev, &opt, rn::Region::LatinAmerica, &plan);
        assert!(plan.buildings.len() > 80, "{}", plan.buildings.len());
        let paved = plan.roads.as_ref().unwrap().keepout();
        for (i, b) in plan.buildings.iter().enumerate() {
            let c = b.outline.iter().copied().sum::<DVec2>() / 4.0;
            assert!(!(21.0..219.0).contains(&c.x) || !(4.0..82.0).contains(&c.y), "in the park: {c}");
            assert!(b.outline.iter().all(|p| !paved.blocked(*p, 0.0)));
            assert!(plan.buildings[..i].iter().all(|o| !super::super::buildings::inside(&o.outline, c)));
            // its own frame laid down at its heading is the footprint it was given
            let k = b.kit.as_ref().unwrap();
            for (p, q) in k.outline.iter().zip(&b.outline) {
                let w = b.outline[0] + roads::right(k.heading) * p.x + roads::dir(k.heading) * p.y;
                assert!((w - *q).length() < 1e-6);
            }
        }
        // few models for many houses
        let models: std::collections::HashSet<i64> = plan.buildings.iter().map(|b| b.kit.as_ref().unwrap().number).collect();
        assert!(models.len() as i64 <= HOUSES + SHOPS);
        let keys: std::collections::HashSet<String> = plan.buildings.iter().map(|b| crate::building_gen::spec_of(b, 1).unwrap().key()).collect();
        assert!(keys.len() <= models.len());
    }

    #[test]
    fn a_mapped_place_is_left_as_it_is() {
        let (ev, opt) = town(12);
        let plan = Plan { roads: Some(super::super::roads::plan(&ev, &opt)), ..Default::default() };
        let houses = fill(&ev, &opt, rn::Region::LatinAmerica, &plan);
        assert!(houses.iter().any(|b| b.outline[0].x < 550.0));
        assert!(!houses.iter().any(|b| (700.0..850.0).contains(&b.outline[0].x)));
    }
}
