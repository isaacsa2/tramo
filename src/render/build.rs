//! Spline meshes built on threads of their own: the frame sends what is to be built and
//! takes what is done, so opening a big map shows it at once and filling it in does not
//! hold the window up. A result that is no longer wanted (the spline changed again, the map
//! went) is dropped.

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

use glam::{DVec2, DVec3, Vec3};
use omsi_geometry::SplineCurve;
use omsi_map::MapSpline;

use super::cull::Aabb;
use super::{build_spline, SplineEntry};
use crate::assets::{Alpha, ObjectModel, SplineModel};
use crate::place::Pose;
use omsi_geometry::MeshData;
use crate::doc::TileKey;

pub type Key = (TileKey, i64);

/// A spline's entry, all of it but what lives on the GPU.
pub fn make_entry(model: &SplineModel, s: &MapSpline, org: DVec2, corner: Vec3, hash: u64) -> SplineEntry {
    let mesh = build_spline(model, s, org);
    let def = &model.def;
    // (a blended layer and wires overhead cut no ground; see openOMSI's cut_terrain)
    let overlay = !model.materials.is_empty() && model.materials.iter().all(|m| m.alpha == Alpha::Blend);
    let lowest = def.profiles.iter().flat_map(|p| p.points.iter()).map(|q| q.z).fold(f32::MAX, f32::min);
    let drivable = def.paths.iter().any(|p| p.kind == 0 || p.kind == 1);
    // (only one hanging wholly overhead stays out, unless it is a road or has height
    // profiles: openOMSI's `cuts_terrain`)
    let cuts = !overlay && (lowest < 2.0 || !def.height_profiles.is_empty() || drivable);
    let mode = s.terrain_align.map(|v| v as u8).or(s.terrain_align_flag.then_some(1)).filter(|m| *m > 0);
    let curve = SplineCurve::from_map(s, org);
    let (all_rims, segments) = match mode {
        Some(m) => omsi_geometry::spline_hole_rims_with_stations(def, &curve, s.mirror, m),
        None => (Vec::new(), 0),
    };
    let rims: Vec<Vec<DVec3>> = all_rims.iter().filter(|r| !omsi_geometry::outline_crosses_itself(&r.iter().map(|v| v.truncate()).collect::<Vec<_>>())).cloned().collect();
    // (the ground openOMSI fits under it instead of a hole, where it lies in a trough)
    let trough = mode.filter(|_| cuts && !rims.is_empty()).map(|m| {
        Arc::new(Trough {
            profile: omsi_geometry::build_spline_terrain_profile(def, &curve, s.mirror, m, &all_rims, DVec3::new(org.x, org.y, 0.0)),
            own_holes: !def.terrain_hole_profiles.is_empty(),
            segments,
        })
    });
    let mut bbox = Aabb::EMPTY;
    for p in mesh.iter().flat_map(|m| m.positions.iter()) {
        bbox.add_sphere(*p + corner, 0.0);
    }
    let bounds = if bbox.is_empty() { [0.0; 4] } else { [bbox.lo.x - corner.x, bbox.lo.y - corner.y, bbox.hi.x - corner.x, bbox.hi.y - corner.y] };
    SplineEntry {
        hash,
        mesh: None,
        cpu: mesh.map(Arc::new),
        bounds,
        bbox,
        cuts,
        drivable,
        technical: def.only_editor || !def.profiles.iter().any(|p| p.points.len() >= 2),
        hidden: false,
        rims,
        trough,
        materials: model.materials.clone(),
        instance: 0,
        in_chunk: false,
    }
}

/// What the ground under an aligned spline is fitted to (openOMSI's spline terrain profile),
/// whether its `.sli` gives its own `[terrainholeprofile]` (then it keeps its hole), and the
/// number of segments along its rims' sides.
pub struct Trough {
    pub profile: omsi_geometry::SplineTerrainProfile,
    pub own_holes: bool,
    pub segments: usize,
}

/// A spline that cuts a tile's ground.
pub struct CutSpline {
    /// Its mesh, relative to its tile's corner `org`.
    pub mesh: Arc<MeshData>,
    pub org: DVec2,
    /// It carries traffic.
    pub drivable: bool,
    /// Its `[spline_terrain_align]` rims (world), and what is fitted instead.
    pub rims: Vec<Vec<DVec3>>,
    pub trough: Option<Arc<Trough>>,
}

/// A tile's ground cut, from what its and its neighbours' roads and surfaces are.
pub struct CutInput {
    pub key: TileKey,
    pub hash: u64,
    pub splines: Vec<CutSpline>,
    /// Surface objects and `[terrainhole]` cutters with where they stand, and which of its
    /// cutters lie buried (see [`hole_is_buried`]).
    pub objects: Vec<(Arc<ObjectModel>, Pose, Vec<bool>)>,
    pub terrain: Option<omsi_map::Terrain>,
    /// The ground of the tiles around, with their corners relative to this one's.
    pub neighbours: Vec<(omsi_map::Terrain, DVec2)>,
}

/// What a cut is: the ground's mask (rgba, `CUT` texels a side) and, where the tile has holes
/// or troughs, the ground itself: cut along the holes' rims and laid down on them, and fitted
/// to the aligned splines lying in troughs (tile-local).
pub struct CutDone {
    pub rgba: Vec<u8>,
    pub fitted: Option<MeshData>,
}

pub fn make_cut(c: &CutInput) -> CutDone {
    let key = c.key;
    let ts = crate::doc::tile_size();
    let corner = DVec3::new(key.0 as f64 * ts, key.1 as f64 * ts, 0.0);
    let neighbours: Vec<(&omsi_map::Terrain, DVec2)> = c.neighbours.iter().map(|(t, o)| (t, *o)).collect();
    let mut surf = omsi_geometry::TileSurface::new(super::CUT);
    let mut any = false;
    // (the rims the ground is cut along and comes down to, as in openOMSI: no
    // raster and no walls of soil between the two)
    let mut rims: Vec<Vec<DVec3>> = Vec::new();
    // (the aligned splines the ground is fitted to instead of cut, as openOMSI does since
    // 0.3.42: one in a trough; one in a cutting - the hill more than a metre over its rim -
    // or whose `.sli` gives its own hole keeps Omsi.exe's hole)
    let mut troughs: Vec<(&omsi_geometry::SplineTerrainProfile, DVec3)> = Vec::new();
    let mut fitted: Vec<&CutSpline> = Vec::new();
    for sp in &c.splines {
        let origin = DVec3::new(sp.org.x, sp.org.y, 0.0);
        surf.rasterize_kind(&sp.mesh, &glam::Mat4::IDENTITY, origin, key.0, key.1, sp.drivable);
        any |= omsi_geometry::road_cut();
        if let (Some(t), Some(terrain)) = (&sp.trough, &c.terrain) {
            if !t.own_holes && !omsi_geometry::profile_in_cutting(&t.profile, origin - corner, terrain, &neighbours) {
                troughs.push((&t.profile, origin - corner));
                fitted.push(sp);
                continue;
            }
        }
        rims.extend(sp.rims.iter().map(|r| r.iter().map(|v| *v - corner).collect()));
    }
    let ground_at = |x: f64, y: f64| {
        let p = DVec2::new(x, y) - corner.truncate();
        let on = |p: DVec2| p.x >= 0.0 && p.y >= 0.0 && p.x <= ts && p.y <= ts;
        let near = neighbours.iter().map(|(t, o)| (*t, p - *o));
        c.terrain.iter().map(|t| (t, p)).chain(near).find(|(_, p)| on(*p)).map(|(t, p)| t.sample(p.x as f32, p.y as f32) as f64)
    };
    for (model, pose, buried) in &c.objects {
        for (hm, _) in model.holes.iter().zip(buried).filter(|(_, b)| !**b) {
            let own: Vec<Vec<DVec3>> = omsi_geometry::hole_mesh_rims(hm, &pose.rot, pose.pos).iter().map(|r| omsi_geometry::inset_rim(r)).collect();
            if !own.is_empty() && omsi_geometry::rims_above_ground(&own, &ground_at) {
                continue;
            }
            let clean = |r: &Vec<DVec3>| !omsi_geometry::outline_crosses_itself(&r.iter().map(|v| v.truncate()).collect::<Vec<_>>());
            if !own.is_empty() && own.iter().all(clean) {
                rims.extend(own.iter().map(|r| r.iter().map(|v| *v - corner).collect::<Vec<_>>()));
                continue;
            }
            surf.rasterize_hole(hm, &pose.rot, pose.pos, key.0, key.1);
            any = true;
        }
        if model.surface {
            for p in &model.parts {
                surf.rasterize_kind(&p.mesh, &pose.rot, pose.pos, key.0, key.1, true);
            }
            any |= omsi_geometry::road_cut();
        }
    }
    surf.finish();
    let mut fitted_ground = match &c.terrain {
        Some(terrain) if !troughs.is_empty() => {
            // (the road surfaces bound the fitted ground; the troughs' own backing does not)
            let roads: Vec<(&MeshData, DVec3)> = c.splines.iter().filter(|s| s.drivable || s.trough.is_none()).map(|s| (&*s.mesh, DVec3::new(s.org.x, s.org.y, 0.0) - corner)).collect();
            match omsi_geometry::try_build_fitted_terrain_mesh_with_roads(terrain, &troughs, &neighbours, &roads) {
                Ok(m) => Some(m),
                Err(e) => {
                    // (the saved ground, with the holes of the splines it comes up over)
                    log::warn!("tile {key:?}: cannot fit the ground to its aligned splines: {e}");
                    let raster = &surf;
                    let covered: Vec<&Vec<DVec3>> = fitted
                        .iter()
                        .flat_map(|sp| {
                            let segments = sp.trough.as_ref().map(|t| t.segments).unwrap_or(0);
                            sp.rims.iter().filter(move |r| ground_over_spline(raster, terrain, r, segments, corner))
                        })
                        .collect();
                    for rim in covered {
                        rims.push(rim.iter().map(|v| *v - corner).collect());
                    }
                    None
                }
            }
        }
        _ => None,
    };
    if let Some(terrain) = c.terrain.as_ref().filter(|_| !rims.is_empty()) {
        let mesh = fitted_ground.get_or_insert_with(|| omsi_geometry::build_terrain_mesh(terrain));
        omsi_geometry::merge_flat_ground(mesh, &rims);
        omsi_geometry::lay_ground_on_rims(mesh, &rims);
    }
    let terrain_at = |x: f32, y: f32| c.terrain.as_ref().map(|t| t.sample(x, y)).unwrap_or(0.0);
    let rgba = if any && surf.cuts_anything(&terrain_at, super::FLUSH) { surf.mask_image(&terrain_at, super::FLUSH) } else { vec![255u8; super::CUT * super::CUT * 4] };
    CutDone { rgba, fitted: fitted_ground }
}

/// How far (m) the ground may stand over an aligned spline before its hole is cut after all
/// where the fit failed (openOMSI's `GROUND_OVER_SPLINE`).
const GROUND_OVER_SPLINE: f32 = 0.05;

/// Whether the saved ground comes up over an aligned spline anywhere across its rim (a ditch,
/// a trough), asked at a quarter, half and three quarters of the way across at every station
/// of the rim on this tile; true where no point of it can be asked (openOMSI's
/// `ground_over_spline`).
fn ground_over_spline(surf: &omsi_geometry::TileSurface, terrain: &omsi_map::Terrain, rim: &[DVec3], segments: usize, corner: DVec3) -> bool {
    if segments == 0 || rim.len() < 2 * segments + 2 {
        return true;
    }
    // (the closed ring runs right, far cap, left, near cap)
    let inner = segments - 1;
    let cap = rim.len() / 2 - inner;
    let near_left = rim.len() - cap;
    let pairs = std::iter::once((rim[rim.len() - 1], rim[near_left])).chain((0..=inner).map(|i| (rim[i], rim[near_left - 1 - i])));
    let side = crate::doc::tile_size();
    let mut asked = false;
    for p in pairs.flat_map(|(a, b)| [a.lerp(b, 0.25), a.lerp(b, 0.5), a.lerp(b, 0.75)]) {
        let l = p - corner;
        if !(0.0..=side).contains(&l.x) || !(0.0..=side).contains(&l.y) {
            continue;
        }
        let Some((x, y, surface)) = surf.sample_at_texel_center(l.x as f32, l.y as f32) else { continue };
        asked = true;
        if terrain.sample(x, y) > surface + GROUND_OVER_SPLINE {
            return true;
        }
    }
    !asked
}

/// How far (m) under the lowest ground of its footprint the top of a `[terrainhole]` cutter
/// must lie for it to cut nothing: far more than a tunnel's or an underpass's roof.
const BURIED_HOLE: f64 = 10.0;

/// Whether a `[terrainhole]` cutter lies wholly that far under the ground (openOMSI's
/// `hole_is_buried`): a junction a mapper left at height zero under a hill cut a pit thirty
/// metres deep (Berlin-Spandau). Where the ground is not known it is not buried.
pub fn hole_is_buried(hole: &MeshData, pose: &Pose, ground_at: impl Fn(f64, f64) -> Option<f64>) -> bool {
    if hole.positions.is_empty() {
        return false;
    }
    let (mut top, mut ground) = (f64::NEG_INFINITY, f64::INFINITY);
    for v in &hole.positions {
        let w = pose.rot.transform_point3(*v).as_dvec3() + pose.pos;
        let Some(g) = ground_at(w.x, w.y) else { return false };
        top = top.max(w.z);
        ground = ground.min(g);
    }
    top + BURIED_HOLE < ground
}

enum Done {
    Spline(Key, u64, u64, SplineEntry),
    Cut(TileKey, u64, u64, CutDone),
}

type Work = Box<dyn FnOnce() -> Done + Send>;

/// A spline that could not be built: nothing of it is drawn, and it cuts no ground.
fn no_entry(hash: u64) -> SplineEntry {
    SplineEntry { hash, mesh: None, cpu: None, bounds: [0.0; 4], bbox: Aabb::EMPTY, cuts: false, drivable: false, technical: false, hidden: false, rims: Vec::new(), trough: None, materials: Vec::new(), instance: 0, in_chunk: false }
}

pub struct Builder {
    tx: mpsc::Sender<Work>,
    rx: mpsc::Receiver<Done>,
    /// Asked for and not back yet: the revision asked for.
    pending: HashMap<Key, u64>,
    cuts: HashMap<TileKey, u64>,
    /// Counts up when the map (or where it is drawn from) changes: older results go.
    pub generation: u64,
    /// Results back and still wanted, waiting to be taken.
    splines_done: Vec<(Key, SplineEntry)>,
    cuts_done: Vec<(TileKey, u64, CutDone)>,
}

impl Builder {
    pub fn new() -> Builder {
        let (tx, jobs) = mpsc::channel::<Work>();
        let (done, rx) = mpsc::channel();
        let jobs = Arc::new(Mutex::new(jobs));
        // (a few: the asset loader has threads of its own)
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).saturating_sub(2).clamp(1, 4);
        for _ in 0..n {
            let jobs = jobs.clone();
            let done = done.clone();
            std::thread::spawn(move || loop {
                let job = { jobs.lock().unwrap_or_else(|e| e.into_inner()).recv() };
                let Ok(work) = job else { break };
                if done.send(work()).is_err() {
                    break;
                }
            });
        }
        Builder { tx, rx, pending: HashMap::new(), cuts: HashMap::new(), generation: 0, splines_done: Vec::new(), cuts_done: Vec::new() }
    }

    /// Ask for a spline to be built at this revision (once).
    pub fn request(&mut self, key: Key, hash: u64, model: Arc<SplineModel>, spline: &MapSpline, org: DVec2, corner: Vec3) {
        if self.pending.get(&key) == Some(&hash) {
            return;
        }
        self.pending.insert(key, hash);
        let generation = self.generation;
        let spline = spline.clone();
        let _ = self.tx.send(Box::new(move || {
            let e = crate::logging::or_else(&spline.file, || make_entry(&model, &spline, org, corner, hash), || no_entry(hash));
            Done::Spline(key, hash, generation, e)
        }));
    }

    /// Ask for a tile's ground cut. One at a time for a tile: while its roads are still
    /// coming in, what it depends on changes from frame to frame, and the cut on its way is
    /// shown when done and asked for again after.
    pub fn request_cut(&mut self, input: CutInput) {
        if self.cuts.contains_key(&input.key) {
            return;
        }
        self.cuts.insert(input.key, input.hash);
        let generation = self.generation;
        let _ = self.tx.send(Box::new(move || {
            let cut = crate::logging::or_else(&format!("the ground cut of tile {:?}", input.key), || make_cut(&input), || CutDone { rgba: vec![255u8; super::CUT * super::CUT * 4], fitted: None });
            Done::Cut(input.key, input.hash, generation, cut)
        }));
    }

    /// Whether a cut of this tile is on its way.
    pub fn cut_pending(&self, key: TileKey) -> bool {
        self.cuts.contains_key(&key)
    }

    /// Forget what is on its way (the map changed).
    pub fn reset(&mut self) {
        self.pending.clear();
        self.cuts.clear();
        self.splines_done.clear();
        self.cuts_done.clear();
        self.generation += 1;
    }

    /// Splines and cuts still being made.
    pub fn busy(&self) -> usize {
        self.pending.len() + self.cuts.len()
    }

    fn poll(&mut self) {
        while let Ok(d) = self.rx.try_recv() {
            match d {
                Done::Spline(key, hash, generation, entry) => {
                    if generation == self.generation && self.pending.get(&key) == Some(&hash) {
                        self.pending.remove(&key);
                        self.splines_done.push((key, entry));
                    }
                }
                Done::Cut(key, hash, generation, cut) => {
                    if generation == self.generation && self.cuts.get(&key) == Some(&hash) {
                        self.cuts.remove(&key);
                        self.cuts_done.push((key, hash, cut));
                    }
                }
            }
        }
    }

    /// The splines that came back and are still wanted.
    pub fn take(&mut self) -> Vec<(Key, SplineEntry)> {
        self.poll();
        std::mem::take(&mut self.splines_done)
    }

    /// The cuts that came back and are still wanted (tile, revision).
    pub fn take_cuts(&mut self) -> Vec<(TileKey, u64, CutDone)> {
        self.poll();
        std::mem::take(&mut self.cuts_done)
    }

    /// Not wanted any more (built at once, or gone).
    pub fn forget(&mut self, key: &Key) {
        self.pending.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(z: f32) -> MeshData {
        MeshData { positions: vec![Vec3::new(-5.0, -5.0, z), Vec3::new(5.0, -5.0, z), Vec3::new(5.0, 5.0, z), Vec3::new(-5.0, 5.0, z)], ..Default::default() }
    }

    #[test]
    fn a_cutter_thirty_metres_down_is_buried_and_a_shallow_one_is_not() {
        let ground = |_: f64, _: f64| Some(30.0);
        let at = |z: f64| Pose { pos: DVec3::new(100.0, 100.0, z), rot: glam::Mat4::IDENTITY };
        assert!(hole_is_buried(&square(0.0), &at(0.0), ground));
        // (an underpass or a tunnel a few metres down still cuts, and one reaching the ground)
        assert!(!hole_is_buried(&square(0.0), &at(25.0), ground));
        let mut slope = square(0.0);
        slope.positions[0].z = 30.0;
        assert!(!hole_is_buried(&slope, &at(0.0), ground));
        assert!(!hole_is_buried(&square(0.0), &at(-50.0), |_, _| None));
    }

    /// What cannot be built is left out and answered all the same: one waited for for ever kept
    /// its tile's ground cut, and the whole scene, from ever being finished.
    #[test]
    fn what_cannot_be_built_is_still_answered() {
        assert_eq!(crate::logging::or_else("x", || 1, || 2), 1);
        assert_eq!(crate::logging::or_else("x", || panic!("an odd file"), || 2), 2);
        let e = no_entry(7);
        assert!(e.hash == 7 && e.cpu.is_none() && !e.cuts && e.bbox.is_empty());
    }

    /// A cut of tile (0, 0) with one aligned road 8 m wide running north across it at height
    /// 0, its ground everywhere at `ground`.
    fn aligned_road_cut(ground: f32) -> CutDone {
        let model = SplineModel {
            def: omsi_scenery::Spline {
                profiles: vec![omsi_scenery::SplineProfile {
                    texture: 0,
                    points: vec![omsi_scenery::SplineProfilePoint { x: -4.0, z: 0.0, ..Default::default() }, omsi_scenery::SplineProfilePoint { x: 4.0, z: 0.0, ..Default::default() }],
                }],
                ..Default::default()
            },
            materials: Vec::new(),
            half_width: 4.0, extra: Vec::new(),
        };
        let s = MapSpline { file: "Splines\\road.sli".into(), id: 1, pos: [150.0, 100.0, 0.0], length: 100.0, terrain_align_flag: true, ..Default::default() };
        let e = make_entry(&model, &s, DVec2::ZERO, Vec3::ZERO, 0);
        assert!(e.trough.is_some() && !e.rims.is_empty());
        let mut terrain = omsi_map::Terrain::flat();
        terrain.heights.iter_mut().for_each(|h| *h = ground);
        let spline = CutSpline { mesh: e.cpu.clone().unwrap(), org: DVec2::ZERO, drivable: e.drivable, rims: e.rims.clone(), trough: e.trough.clone() };
        make_cut(&CutInput { key: (0, 0), hash: 0, splines: vec![spline], objects: Vec::new(), terrain: Some(terrain), neighbours: Vec::new() })
    }

    /// An aligned road lying on the ground gets the ground fitted under it and cuts no hole,
    /// as in openOMSI; one in a cutting (the hill 5 m over it) keeps Omsi.exe's hole.
    #[test]
    fn an_aligned_road_in_a_trough_has_ground_fitted_and_one_in_a_cutting_a_hole() {
        let _map = crate::doc::one_map();
        let trough = aligned_road_cut(0.0);
        assert!(trough.fitted.is_some_and(|m| !m.indices.is_empty()));
        assert!(trough.rgba.iter().all(|&b| b == 255));
        let cutting = aligned_road_cut(5.0);
        assert!(cutting.rgba.iter().all(|&b| b == 255));
        // (the ground is open over the road, which runs north at x 150, and comes down to its
        // edges: nothing of it is left across, and its lowest lies at the road's height, 10 cm under it)
        let ground = cutting.fitted.unwrap();
        let over = |x: f32, y: f32| {
            ground.indices.chunks_exact(3).any(|t| {
                let p = [0, 1, 2].map(|i| ground.positions[t[i] as usize].truncate());
                let side = |a: glam::Vec2, b: glam::Vec2| (b - a).perp_dot(glam::Vec2::new(x, y) - a);
                let s = [side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0])];
                s.iter().all(|v| *v > 0.0) || s.iter().all(|v| *v < 0.0)
            })
        };
        assert!(!over(150.3, 150.7) && over(120.3, 150.7) && over(180.3, 150.7));
        let low = ground.indices.iter().map(|i| ground.positions[*i as usize].z).fold(f32::MAX, f32::min);
        assert!((-0.11..=0.0).contains(&low), "{low}");
    }
}
