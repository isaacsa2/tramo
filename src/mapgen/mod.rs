//! The map generator (docs/mapgen.md): a whole map made from OpenStreetMap, LiDAR and terrain
//! data. The sources are read as evidence into one [`Plan`] on a worker thread (plain data, no
//! editor state, the same sources giving the same plan), the plan is shown, and [`lay`] puts it
//! on the map.

pub mod again;
pub mod buildings;
pub mod catalogue;
pub mod fill;
pub mod furniture;
pub mod green;
pub mod ground;
pub mod names;
pub mod osm;
pub mod roads;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use glam::DVec2;

use crate::doc::{tile_of, TileKey};
use crate::geo::Georef;
use crate::lidar::surface::Surface;

/// What the generator makes, and how.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    pub roads: bool,
    /// Which roads are made: motorways, trunk, primary and secondary roads (and their links)...
    pub main_roads: bool,
    /// ...tertiary and unclassified roads...
    pub minor_roads: bool,
    /// ...residential and living streets...
    pub residential: bool,
    /// ...service roads (yards, car parks' ways in, depots).
    pub service_roads: bool,
    /// Only the roads bus and trolleybus lines run on (the kinds above are not asked then): a
    /// roundabout on the way is made whole.
    pub bus_routes: bool,
    /// The lines whose roads are made (their numbers); none: every line's.
    pub bus_lines: Vec<String>,
    /// Junctions of a standard shape (the arms set square or on 15° steps, the corners as
    /// round as the roads' class wants, the roads bent onto them); off: a plate made to the
    /// roads' ends as they lie.
    pub junction_templates: bool,
    /// Footways and paths (not sidewalks: those are part of the roads).
    pub paths: bool,
    /// Railways and tram tracks.
    pub tracks: bool,
    pub buildings: bool,
    pub vegetation: bool,
    pub water: bool,
    pub stops: bool,
    /// The ground made from LiDAR (or left as it is).
    pub terrain: bool,
    /// Traffic keeps left (road markings, stops' sides).
    pub left_hand: bool,
    /// Buildings: the catalogue's models are used where one fits this well (0 none fits ever:
    /// every building made; 1 anything goes).
    pub model_fit: f64,
    /// Buildings no model fits are made (extruded footprints with roofs), else left out.
    pub make_buildings: bool,
    /// Houses along the streets where OSM has no buildings round about (see [`fill`]).
    pub fill_houses: bool,
    /// Trees: how dense woods are sown where LiDAR does not give the trees (trees a hectare).
    pub forest_density: f64,
    /// The randomness of the choices (models, turns), so a run can be made again exactly.
    pub seed: u64,
    /// Zebra crossings at junctions where OSM has a crossing.
    pub crossings: bool,
    /// Speed humps and the roads' speed limits, with their signs.
    pub calming: bool,
    /// Street lamps along the streets (and OSM's own).
    pub lamps: bool,
    /// Trees along residential streets, behind the sidewalk.
    pub street_trees: bool,
    /// Benches, bins, hydrants, bollards, post boxes and bicycle stands OSM has.
    pub furniture: bool,
    /// OSM's fences and walls, with the installation's fence and wall splines.
    pub barriers: bool,
    /// The ground painted by what is there: grass in parks, forest floor in woods, fields.
    pub ground: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            roads: true,
            main_roads: true,
            minor_roads: true,
            residential: true,
            service_roads: true,
            bus_routes: false,
            bus_lines: Vec::new(),
            junction_templates: true,
            paths: true,
            tracks: false,
            buildings: true,
            vegetation: true,
            water: true,
            stops: true,
            terrain: true,
            left_hand: false,
            model_fit: 0.0,
            make_buildings: true,
            fill_houses: true,
            forest_density: 400.0,
            seed: 1,
            crossings: true,
            calming: true,
            lamps: true,
            street_trees: true,
            furniture: true,
            barriers: true,
            ground: true,
        }
    }
}

/// What the generator reads.
pub struct Evidence {
    pub osm: osm::OsmData,
    pub georef: Georef,
    /// The area made (world metres, the map's tiles that are there or will be).
    pub clip: (DVec2, DVec2),
    pub lidar: Option<Arc<Surface>>,
}

impl Evidence {
    pub fn world(&self, p: osm::LatLon) -> DVec2 {
        self.georef.world(p.0, p.1)
    }

    pub fn inside(&self, p: DVec2) -> bool {
        p.x >= self.clip.0.x && p.y >= self.clip.0.y && p.x <= self.clip.1.x && p.y <= self.clip.1.y
    }
}

/// How far the plan has come (0..1000) and what it is on; cancelled from the window.
#[derive(Default)]
pub struct Progress {
    pub permille: AtomicU32,
    pub step: std::sync::Mutex<String>,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn set(&self, permille: u32, step: &str) {
        self.permille.store(permille.min(1000), Ordering::Relaxed);
        if let Ok(mut s) = self.step.lock() {
            *s = step.to_string();
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// An area of water (world rings) with its islands.
#[derive(Clone, Debug)]
pub struct WaterPlan {
    pub outer: Vec<DVec2>,
    pub islands: Vec<Vec<DVec2>>,
}

/// A stop as OSM has it.
#[derive(Clone, Debug)]
pub struct StopPlan {
    pub at: DVec2,
    pub name: String,
    pub tram: bool,
}

/// The map to be made.
#[derive(Default)]
pub struct Plan {
    pub roads: Option<roads::RoadPlan>,
    pub buildings: Vec<buildings::BuildingPlan>,
    pub trees: Vec<green::TreePlan>,
    pub water: Vec<WaterPlan>,
    pub stops: Vec<StopPlan>,
    /// Street lamps and furniture.
    pub props: Vec<furniture::PropPlan>,
    /// Fences and walls.
    pub barriers: Vec<furniture::BarrierPlan>,
    /// The ground painted by land use.
    pub ground: Vec<ground::GroundPlan>,
    /// What was read and how (said in the window before anything is laid).
    pub notes: Vec<String>,
    /// The tiles it is laid on (None: every tile of the map): land added to a map.
    pub only: Option<std::collections::HashSet<TileKey>>,
}

impl Plan {
    /// Whether it is laid on this tile.
    pub fn lays(&self, k: TileKey) -> bool {
        self.only.as_ref().is_none_or(|o| o.contains(&k))
    }

    /// Only these tiles made: whatever stands elsewhere is taken out (the streets stay whole:
    /// what is laid of them is seen to when they are).
    pub fn keep_to(&mut self, only: std::collections::HashSet<TileKey>) {
        let on = |p: DVec2| only.contains(&tile_of(p));
        self.buildings.retain(|b| {
            // (a made house that reaches over the border may stand on one of the old land)
            let at = b.model.as_ref().map_or(b.outline[0], |m| m.at);
            on(at) && (b.kit.is_none() || b.outline.iter().all(|p| on(*p)))
        });
        self.trees.retain(|t| on(t.at));
        self.stops.retain(|s| on(s.at));
        self.props.retain(|p| on(p.at));
        self.only = Some(only);
    }

    /// One line of what it holds.
    pub fn summary(&self) -> String {
        use crate::i18n::tr;
        let (streets, divided) = self.roads.as_ref().map(|r| r.counts()).unwrap_or((0, 0));
        let made = self.buildings.iter().filter(|b| b.model.is_none()).count();
        let mut s = format!(
            "{streets} {} ({divided} {}), {} {} ({made} {}), {} {}, {} {}, {} {}",
            tr("roads"),
            tr("divided"),
            self.buildings.len(),
            tr("buildings"),
            tr("made"),
            self.trees.len(),
            tr("trees"),
            self.water.len(),
            tr("water areas"),
            self.stops.len(),
            tr("stops"),
        );
        let crossings = self.roads.as_ref().map(|r| r.crossings()).unwrap_or(0);
        if crossings > 0 {
            s += &format!(", {crossings} {}", tr("crossings"));
        }
        for k in furniture::Prop::ALL {
            let n = self.props.iter().filter(|p| p.kind == k).count();
            if n > 0 {
                s += &format!(", {n} {}", k.label());
            }
        }
        if !self.barriers.is_empty() {
            s += &format!(", {} {}", self.barriers.len(), tr("fences and walls"));
        }
        if !self.ground.is_empty() {
            s += &format!(", {} {}", self.ground.len(), tr("ground areas painted"));
        }
        s
    }
}

/// The plan made from the evidence (pure: a worker thread runs it).
pub fn interpret(ev: &Evidence, opt: &Options, cat: &catalogue::Catalogue, progress: &Progress) -> Plan {
    let mut plan = Plan::default();
    if opt.roads {
        progress.set(50, crate::i18n::tr("Roads"));
        let r = roads::plan(ev, opt);
        plan.notes.extend(r.notes.iter().cloned());
        plan.roads = Some(r);
    }
    if progress.cancelled() {
        return plan;
    }
    // (what the roads take up: nothing else goes there)
    let corridors = plan.roads.as_ref().map(|r| r.corridors()).unwrap_or_default();
    if opt.buildings {
        progress.set(350, crate::i18n::tr("Buildings"));
        plan.buildings = buildings::plan(ev, opt, cat, &corridors);
    }
    if progress.cancelled() {
        return plan;
    }
    if opt.water {
        progress.set(550, crate::i18n::tr("Water"));
        plan.water = water(ev);
    }
    if opt.buildings && opt.make_buildings && opt.fill_houses {
        let (lat, lon) = ev.georef.lat_lon((ev.clip.0 + ev.clip.1) * 0.5);
        let houses = fill::fill(ev, opt, tramo_roadnet::Region::at(lat, lon), &plan);
        if !houses.is_empty() {
            plan.notes.push(format!("{} {}", crate::i18n::tr("Houses along streets OpenStreetMap has no buildings on:"), houses.len()));
        }
        plan.buildings.extend(houses);
    }
    let footprints: Vec<Vec<DVec2>> = plan.buildings.iter().map(|b| b.outline.clone()).collect();
    let water: Vec<Vec<DVec2>> = plan.water.iter().map(|w| w.outer.clone()).collect();
    let plates = plan.roads.as_ref().map(|r| r.plates()).unwrap_or_default();
    let keep = green::Keep { corridors: &corridors, buildings: &footprints, water: &water, paved: &plates };
    if opt.vegetation {
        progress.set(650, crate::i18n::tr("Vegetation"));
        plan.trees = green::plan(ev, opt, cat, &keep);
    }
    if progress.cancelled() {
        return plan;
    }
    if opt.lamps || opt.furniture || opt.street_trees {
        progress.set(830, crate::i18n::tr("Street lamps, furniture and street trees"));
        let (props, mut avenue) = furniture::plan(ev, opt, cat, plan.roads.as_ref(), &keep);
        plan.props = props;
        // (a street tree where a tree of the woods or OSM's own stands already is left out)
        avenue.retain(|t| !plan.trees.iter().any(|o| (o.at - t.at).length() < 4.0));
        plan.trees.extend(avenue);
    }
    if opt.barriers {
        plan.barriers = furniture::barriers(ev, plan.roads.as_ref());
    }
    if opt.ground {
        progress.set(900, crate::i18n::tr("Ground"));
        plan.ground = ground::plan(ev);
    }
    if opt.stops {
        plan.stops = stops(ev);
        // (a tram stop without its tracks, and a stop by a road not made, would stand alone)
        plan.stops.retain(|s| !s.tram || opt.tracks);
        if let Some(r) = plan.roads.as_ref().filter(|_| opt.bus_routes || !(opt.main_roads && opt.minor_roads && opt.residential && opt.service_roads)) {
            plan.stops.retain(|s| r.near_street(s.at, 25.0));
        }
    }
    progress.set(1000, crate::i18n::tr("Plan ready"));
    plan
}

/// Water areas: `natural=water`, `water=*`, `waterway=riverbank`, `landuse=reservoir|basin`.
fn water(ev: &Evidence) -> Vec<WaterPlan> {
    let w = |p: &osm::LatLon| ev.world(*p);
    ev.osm
        .areas
        .iter()
        .filter(|a| a.tag("natural") == "water" || !a.tag("water").is_empty() || a.tag("waterway") == "riverbank" || matches!(a.tag("landuse"), "reservoir" | "basin"))
        .flat_map(|a| {
            let islands: Vec<Vec<DVec2>> = a.inner.iter().map(|r| r.iter().map(w).collect()).collect();
            a.outer.iter().map(move |r| WaterPlan { outer: r.iter().map(w).collect(), islands: islands.clone() }).collect::<Vec<_>>()
        })
        .filter(|p| p.outer.iter().any(|q| ev.inside(*q)))
        .collect()
}

/// Bus, trolleybus and tram stops (a platform and its stop position count once).
fn stops(ev: &Evidence) -> Vec<StopPlan> {
    let mut out: Vec<StopPlan> = Vec::new();
    for p in &ev.osm.points {
        let bus = p.tag("highway") == "bus_stop" || (p.tag("public_transport") == "platform" && (p.tag("bus") == "yes" || p.tag("trolleybus") == "yes"));
        let tram = p.tag("railway") == "tram_stop" || (p.tag("public_transport") == "platform" && p.tag("tram") == "yes");
        if !bus && !tram {
            continue;
        }
        let at = ev.world(p.at);
        if !ev.inside(at) {
            continue;
        }
        let name = p.tag("name").to_string();
        // (the same stop drawn twice, as a node and as a platform)
        if out.iter().any(|s| (s.at - at).length() < 15.0 && s.name == name) {
            continue;
        }
        out.push(StopPlan { at, name, tram });
    }
    out
}

/// What laying the plan made.
#[derive(Debug, Default, Clone)]
pub struct Report {
    pub roads: usize,
    /// Of them, the pieces up in the air that were made viaducts.
    pub viaducts: usize,
    pub junctions: usize,
    /// Of them, of a standard shape.
    pub templates: usize,
    pub buildings: usize,
    pub made_models: usize,
    pub trees: usize,
    pub water: usize,
    pub stops: usize,
    /// Rails and tram tracks laid (pieces).
    pub tracks: usize,
    /// Street lamps and furniture put.
    pub props: usize,
    /// Traffic lights' signals, and street name signs put.
    pub signals: usize,
    pub signs: usize,
    /// Speed humps, and signs for them and for the speed limits.
    pub humps: usize,
    pub traffic_signs: usize,
    /// Fences and walls laid (pieces).
    pub barriers: usize,
    /// Ground texels painted.
    pub painted: usize,
    pub tiles_added: usize,
    pub problems: Vec<String>,
}

impl Report {
    /// One line of what was laid (the toast after Generate).
    pub fn text(&self) -> String {
        use crate::i18n::tr;
        let mut t = format!("{} {} · {} {} · {} {} · {} {} · {} {}", tr("Roads:"), self.roads, tr("junctions:"), self.junctions, tr("buildings:"), self.buildings, tr("trees:"), self.trees, tr("stops:"), self.stops);
        for (n, label) in [(self.props, tr("lamps and furniture:")), (self.signals, tr("traffic light signals:")), (self.signs, tr("street signs:")), (self.humps, tr("speed humps:")), (self.traffic_signs, tr("traffic signs:")), (self.barriers, tr("fences and walls:")), (self.tracks, tr("tracks:")), (self.made_models, tr("buildings made:"))] {
            if n > 0 {
                t += &format!(" · {label} {n}");
            }
        }
        if self.painted > 0 {
            t += &format!(" · {}", tr("ground painted by land use"));
        }
        if let Some(p) = self.problems.first() {
            t += &format!(" · {p}");
        }
        t
    }
}

pub use lay::lay;

mod lay;
