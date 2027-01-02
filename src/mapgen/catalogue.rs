//! What the installation offers the generator, read once on the main thread (the models must be
//! loaded to know their sizes): buildings with their ground plans and heights, trees with their
//! heights and leaf kind, the stop objects, the textures roads are made with.

use std::path::PathBuf;

use glam::DVec2;

use crate::assets::Assets;
use crate::library::{Asset, Category, Kind, Library};
use super::furniture::Prop;
use super::names::{self, Lang, Name, Words};

/// A building model.
#[derive(Clone, Debug)]
pub struct BuildingModel {
    pub rel: String,
    /// Width (its x), depth (its y), height (m).
    pub size: (f64, f64, f64),
    /// Its ground plan's middle in its own frame.
    pub centre: DVec2,
}

/// A tree model.
#[derive(Clone, Debug)]
pub struct TreeModel {
    pub rel: String,
    pub height: f64,
    /// Needle tree (fir, pine, spruce…), by its name.
    pub conifer: bool,
    /// A bush rather than a tree (low).
    pub bush: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    pub buildings: Vec<BuildingModel>,
    pub trees: Vec<TreeModel>,
    pub bus_stop: Option<String>,
    pub tram_stop: Option<String>,
    /// Track splines for tram lines and railways.
    pub tram_track: Option<String>,
    pub rail_track: Option<String>,
    /// Roadway and paving textures the road maker makes the streets' types with.
    pub asphalt: Option<PathBuf>,
    pub paving: Option<PathBuf>,
    /// Street furniture: the models of each kind (sorted; the first is the usual one).
    pub props: Vec<(super::furniture::Prop, String)>,
    /// Ground textures by kind (as the map names them: `Texture\...`).
    pub grounds: Vec<(super::ground::Ground, String)>,
    /// Fence and wall splines (decoration).
    pub fence: Option<String>,
    pub wall: Option<String>,
}

/// Words in a file's name that make it no tree whatever folder it lies in (a folder named
/// for a wood holds its houses too; "Baumarkt" has "baum" in it).
const NOT_TREE: &[&str] = &[
    "haus", "house", "markt", "market", "shop", "laden", "station", "sign", "schild", "kiosk", "garage", "halle", "zaun", "fence", "lamp", "laterne", "bench", "bank", "wall", "mauer", "kuebel", "kübel", "planter", "flowerpot", "blumenkasten", "potted", "pot_", "topf", "dach", "roof", "build", "gebaeude", "gebäude", "дом", "здан", "забор",
    // (an arbor is a garden plot with its shed and hedges, a "Laube"; a six-pack is six of them)
    "arbor_", "arbors", "laube", "garten", "garden", "allotment", "sixpack", "parzelle", "дача", "сад_",
];

/// Whether a model taken for a tree by its name is one: a `[tree]` billboard is; a mesh is when
/// its file's own name has no word of something else in it, and it is not a block wider than
/// it is tall (a house in a folder of trees).
fn plant_shaped(rel: &str, billboard: bool, (w, d, h): (f64, f64, f64)) -> bool {
    if billboard {
        return true;
    }
    let file = rel.rsplit(['\\', '/']).next().unwrap_or(rel);
    if has(file, NOT_TREE) {
        return false;
    }
    // (a length of hedge is no bush: put as one it lies across the road)
    let hedge = w.max(d) > 3.0 && w.max(d) > 2.5 * w.min(d) && w.max(d) > h;
    !hedge && !(h >= 4.0 && w.max(d) > h * 1.15)
}

fn has(name: &str, words: &[&str]) -> bool {
    let l = name.to_lowercase();
    words.iter().any(|w| l.contains(w))
}

/// An object this program made for some map: a building, a junction, a copy it scaled (one kind
/// many times over would crowd the others out of the few hundred kept). No catalogue.
fn own(rel: &str) -> bool {
    let l = rel.to_ascii_lowercase();
    crate::own::is_made(&l) || l.contains("_scaled_")
}

/// The objects of the library that may be buildings and trees (their models not read yet).
pub fn candidates(lib: &Library) -> (Vec<String>, Vec<String>) {
    let mut b = Vec::new();
    let mut t = Vec::new();
    for a in lib.assets.iter().filter(|a| a.kind == Kind::Object && a.category == Category::Objects && !own(&a.rel) || a.category == Category::Trees && !own(&a.rel)) {
        let name = Name::of(&a.rel, &a.name);
        let (plant, house) = (name.score(names::PLANT).0, name.score(names::BUILDING).0);
        if a.category == Category::Trees || plant > house {
            t.push(a.rel.clone());
        } else if house > name.score(names::NOT_BUILDING).0 && !name.second_rate() {
            b.push(a.rel.clone());
        }
    }
    // (a huge installation: the generator keeps to a few hundred of each, taken evenly through
    // the folders, not the first folders' only)
    (spread(b, 600), spread(t, 200))
}

/// At most `n` of `v`, sorted, taken evenly through it.
fn spread(mut v: Vec<String>, n: usize) -> Vec<String> {
    v.sort_unstable();
    if v.len() <= n {
        return v;
    }
    let len = v.len();
    (0..n).map(|k| v[k * len / n].clone()).collect()
}

/// Reads the catalogue a frame at a time (the models load on the assets' threads).
#[derive(Default)]
pub struct Reader {
    buildings: Vec<String>,
    trees: Vec<String>,
    props: Vec<(Prop, String)>,
    /// The street furniture asked for, the likeliest of each kind first.
    order: Vec<(Prop, String)>,
    pub cat: Catalogue,
    pub total: usize,
    started: bool,
}

impl Reader {
    /// `home`: the languages things are named in where the map lies.
    pub fn start(&mut self, lib: &Library, omsi: &std::path::Path, home: &[Lang]) {
        let (b, t) = candidates(lib);
        self.props = prop_candidates(lib, home);
        self.order = self.props.clone();
        self.total = b.len() + t.len() + self.props.len();
        self.buildings = b;
        self.trees = t;
        self.cat = Catalogue::default();
        self.cat.bus_stop = lib.find("Sceneryobjects\\Generic\\bus_stop.sco").map(|a| a.rel.clone()).or_else(|| lib.assets.iter().find(|a| a.is_bus_stop).map(|a| a.rel.clone()));
        self.cat.tram_stop = lib.assets.iter().find(|a| a.is_bus_stop && has(&a.rel, &["tram", "strab", "strassenbahn"])).map(|a| a.rel.clone()).or_else(|| self.cat.bus_stop.clone());
        let (tram, rail) = track_types(lib);
        self.cat.tram_track = tram;
        self.cat.rail_track = rail;
        (self.cat.asphalt, self.cat.paving) = road_pictures(omsi);
        let deco = |words: Words| -> Option<String> {
            let mut v: Vec<(i32, &str)> = lib.assets.iter().filter(|a| a.kind == Kind::Spline && a.category == Category::Decoration).map(|a| (-worth(a, words, home), a.rel.as_str())).filter(|x| x.0 < 0).collect();
            v.sort_unstable();
            v.first().map(|r| r.1.to_string())
        };
        self.cat.fence = deco(super::furniture::Barrier::Fence.words());
        self.cat.wall = deco(super::furniture::Barrier::Wall.words());
        self.cat.grounds = super::ground::Ground::ALL.iter().filter_map(|g| ground_texture(omsi, g.words()).map(|t| (*g, t))).collect();
        self.started = true;
    }

    pub fn started(&self) -> bool {
        self.started
    }

    /// How many are left to read.
    pub fn left(&self) -> usize {
        self.buildings.len() + self.trees.len() + self.props.len()
    }

    /// Read what has loaded; true when everything is read.
    pub fn poll(&mut self, assets: &mut Assets) -> bool {
        assets.poll();
        let cat = &mut self.cat;
        self.buildings.retain(|rel| match assets.object(rel) {
            Some(m) => {
                let (w, d, h) = ((m.hi.x - m.lo.x) as f64, (m.hi.y - m.lo.y) as f64, (m.hi.z - m.lo.z) as f64);
                if m.tree.is_none() && !m.is_tree && !m.technical && w > 3.0 && d > 3.0 && h > 2.5 {
                    cat.buildings.push(BuildingModel { rel: rel.clone(), size: (w, d, h), centre: DVec2::new(((m.lo.x + m.hi.x) * 0.5) as f64, ((m.lo.y + m.hi.y) * 0.5) as f64) });
                }
                false
            }
            None => !assets.object_failed(rel),
        });
        self.trees.retain(|rel| match assets.object(rel) {
            Some(m) => {
                let h = m.tree.as_ref().map(|t| t.2 as f64).unwrap_or((m.hi.z - m.lo.z) as f64);
                let (w, d) = ((m.hi.x - m.lo.x) as f64, (m.hi.y - m.lo.y) as f64);
                if (m.tree.is_some() || m.is_tree) && h > 0.3 && plant_shaped(rel, m.tree.is_some(), (w, d, h)) {
                    cat.trees.push(TreeModel { rel: rel.clone(), height: h, conifer: named(rel, names::CONIFER), bush: named(rel, names::BUSH) || h < 2.5 });
                }
                false
            }
            None => !assets.object_failed(rel),
        });
        self.props.retain(|(kind, rel)| match assets.object(rel) {
            // (a car park has nothing to see, and its size says nothing)
            _ if *kind == Prop::Car => {
                cat.props.push((*kind, rel.clone()));
                false
            }
            Some(m) => {
                let size = ((m.hi.x - m.lo.x) as f64, (m.hi.y - m.lo.y) as f64, (m.hi.z - m.lo.z) as f64);
                if !m.technical && kind.fits(size) {
                    cat.props.push((*kind, rel.clone()));
                }
                false
            }
            None => !assets.object_failed(rel),
        });
        if self.buildings.is_empty() && self.trees.is_empty() && self.props.is_empty() {
            // (the same order every time, whatever order they loaded in: the same plan)
            cat.buildings.sort_by(|a, b| a.rel.cmp(&b.rel));
            cat.trees.sort_by(|a, b| a.rel.cmp(&b.rel));
            // (one model copied into many folders is one kind of tree: counted once, so the
            // choice among kinds is not one kind many times over)
            let mut seen = std::collections::HashSet::new();
            cat.trees.retain(|t| seen.insert(t.rel.rsplit(['\\', '/']).next().unwrap_or(&t.rel).to_lowercase()));
            // (the few best of each kind that turned out to have its size)
            let rank = |p: &(Prop, String)| self.order.iter().position(|q| q == p).unwrap_or(usize::MAX);
            cat.props.sort_by_cached_key(|p| (p.0, rank(p)));
            let mut count: std::collections::HashMap<Prop, usize> = Default::default();
            cat.props.retain(|(k, _)| {
                let c = count.entry(*k).or_default();
                *c += 1;
                *c <= 6
            });
            return true;
        }
        false
    }
}

/// How well an asset's names say it is one of `list` (0: not at all): one named in a language
/// of `home` before the others, a broken or snowed-in one last.
fn worth(a: &Asset, list: Words, home: &[Lang]) -> i32 {
    let name = Name::of(&a.rel, &a.name);
    let (s, lang) = name.score(list);
    if s == 0 {
        return 0;
    }
    (s * 2 + if lang.is_some_and(|l| home.contains(&l)) { 5 } else { 0 } - if name.second_rate() { 12 } else { 0 }).max(1)
}

fn named(rel: &str, list: Words) -> bool {
    names::any(&Name::of(rel, "").file, list)
}

/// The objects of the library that may be street furniture, by their names, the likeliest of
/// each kind first (their sizes are checked once they are read).
pub fn prop_candidates(lib: &Library, home: &[Lang]) -> Vec<(Prop, String)> {
    let mut v: Vec<(Prop, i32, &str)> = Vec::new();
    for a in lib.assets.iter().filter(|a| a.kind == Kind::Object && !own(&a.rel)) {
        if a.is_car_park {
            // (a plain one for a car before one for buses or lorries)
            let other = has(&a.rel, &["bus", "lkw", "truck", "caminh", "onibus", "автобус"]);
            v.push((Prop::Car, if other { 1 } else { 2 }, &a.rel));
        }
        if a.category != Category::Objects {
            continue;
        }
        let best = Prop::ALL.iter().map(|k| (*k, worth(a, k.words(), home))).filter(|x| x.1 > 0).map(|(k, s)| (k, if k == Prop::Lamp && a.lamp { s + 6 } else { s })).max_by_key(|x| (x.1, std::cmp::Reverse(x.0)));
        // (what only lights the ground at night may be anything: a bar, a signal's pole. With
        // no lamp named as one Tramo's own is taken)
        let best = best.filter(|b| b.0 != Prop::Lamp || !has(&a.rel, &["signal", "ampel", "traffic", "semaf", "sinaleir", "светофор"]));
        if let Some((k, s)) = best {
            v.push((k, s, &a.rel));
        }
    }
    v.sort_by(|a, b| (a.0, -a.1, a.2).cmp(&(b.0, -b.1, b.2)));
    // (a dozen of each kind are read, as some will not have the size)
    let mut count: std::collections::HashMap<Prop, usize> = Default::default();
    v.retain(|(k, ..)| {
        let c = count.entry(*k).or_default();
        *c += 1;
        *c <= if *k == Prop::Car { 1 } else { 12 }
    });
    v.into_iter().map(|(k, _, r)| (k, r.to_string())).collect()
}

/// A ground texture of the installation's `Texture` folder whose name has one of the words,
/// as a map names it (`Texture\...`).
fn ground_texture(omsi: &std::path::Path, words: &[&str]) -> Option<String> {
    let dir = std::fs::read_dir(omsi).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().map(|f| f.to_string_lossy().eq_ignore_ascii_case("texture")).unwrap_or(false))?;
    let mut v: Vec<String> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|f| {
            let l = f.to_lowercase();
            [".bmp", ".dds", ".jpg", ".png", ".tga"].iter().any(|x| l.ends_with(x)) && has(f, words) && !["night", "_nm", "normal", "spec", "mask", "alpha"].iter().any(|w| l.contains(w))
        })
        .collect();
    v.sort();
    v.into_iter().next().map(|f| format!("Texture\\{f}"))
}

const TRAM: &[&str] = &["tram", "strab", "strassenbahn", "straßenbahn", "трам"];

/// The track splines for tram lines and for railways (a tram track by its name, a railway one
/// any other; each the other's stand-in when there is only one kind).
pub fn track_types(lib: &Library) -> (Option<String>, Option<String>) {
    let mut v: Vec<&str> = lib.assets.iter().filter(|a| a.kind == Kind::Spline && a.category == Category::Tracks).map(|a| a.rel.as_str()).collect();
    v.sort_unstable();
    let tram = v.iter().find(|r| has(r, TRAM)).map(|r| r.to_string());
    let rail = v.iter().find(|r| !has(r, TRAM)).map(|r| r.to_string());
    (tram.clone().or_else(|| rail.clone()), rail.or(tram))
}

/// The installation's pictures of asphalt and of paving the road types are made with.
pub fn road_pictures(omsi: &std::path::Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let asphalt = crate::junction::asphalt_texture(omsi).or_else(|| find_texture(omsi, &["asph", "asfalt", "asphalt", "tarmac", "bitum", "асфальт"]));
    (asphalt, find_texture(omsi, super::ground::Ground::Paving.words()))
}

/// A texture of the installation's `Texture` folder whose name has one of the words.
fn find_texture(omsi: &std::path::Path, words: &[&str]) -> Option<PathBuf> {
    let dir = std::fs::read_dir(omsi).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().map(|f| f.to_string_lossy().eq_ignore_ascii_case("texture")).unwrap_or(false))?;
    let mut v: Vec<PathBuf> = std::fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file() && has(&p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(), words)).collect();
    v.sort();
    v.into_iter().next()
}

impl Catalogue {
    /// The tree model nearest in height (and kind) to what is wanted, and the scale it is put
    /// at; `pick` (0..1) chooses among those about as near.
    pub fn tree_for(&self, height: f64, conifer: Option<bool>, bush: bool, pick: f64) -> Option<(&TreeModel, f64)> {
        let fits = |t: &&TreeModel| t.bush == bush && conifer.map_or(true, |c| t.conifer == c);
        let pool: Vec<&TreeModel> = {
            let v: Vec<&TreeModel> = self.trees.iter().filter(fits).collect();
            if v.is_empty() { self.trees.iter().filter(|t| t.bush == bush).collect() } else { v }
        };
        // (no bush where a tree is wanted: a small tree does for a bush)
        let pool = if pool.is_empty() && bush { self.trees.iter().collect() } else { pool };
        // (any of those that can be scaled to the height asked without looking stretched: up
        // to half again or two thirds of it, the nearer the likelier; so a wood is of many kinds,
        // not of the one model nearest each height)
        let err = |t: &TreeModel| (t.height.max(0.1) / height.max(0.1)).ln().abs();
        let best = pool.iter().map(|t| err(t)).fold(f64::MAX, f64::min);
        let near: Vec<(&&TreeModel, f64)> = pool.iter().filter(|t| err(t) <= (best + 0.15).max(0.45)).map(|t| (t, 1.0 / (0.35 + err(t)))).collect();
        let total: f64 = near.iter().map(|x| x.1).sum();
        let mut at = pick.clamp(0.0, 0.999_999) * total;
        let t = near.iter().find(|x| {
            at -= x.1;
            at < 0.0
        }).or(near.last())?.0;
        let scale = (height / t.height.max(0.1)).clamp(0.6, 1.6);
        Some((t, scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_library_is_kept_to_a_few_taken_evenly() {
        let v: Vec<String> = (0..1000).map(|k| format!("{k:04}")).collect();
        let got = spread(v, 200);
        assert_eq!(got.len(), 200);
        assert_eq!((got[0].as_str(), got[199].as_str()), ("0000", "0995"));
    }

    #[test]
    fn a_garden_plot_or_a_house_is_no_tree() {
        assert!(!plant_shaped("Sceneryobjects\\Trees_MC\\arbor_1.sco", false, (8.0, 9.0, 8.0)));
        assert!(!plant_shaped("Sceneryobjects\\X\\Gartenhaus.sco", false, (3.0, 3.0, 3.0)));
        assert!(plant_shaped("Sceneryobjects\\Trees_MC\\tree_medium_01.sco", false, (6.0, 6.0, 9.0)));
        assert!(!plant_shaped("Sceneryobjects\\X\\hedge.sco", false, (8.0, 1.0, 1.6)));
        assert!(plant_shaped("Sceneryobjects\\X\\bush.sco", false, (1.5, 1.2, 1.4)));
    }

    fn library(list: &[(&str, &str, Category)]) -> Library {
        let mut lib = Library::default();
        for (rel, name, category) in list {
            lib.assets.push(Asset { rel: rel.to_string(), name: name.to_string(), category: *category, lamp: rel.contains("glow"), is_car_park: rel.contains("carpark"), ..crate::library::blank(Kind::Object) });
        }
        lib
    }

    #[test]
    fn a_brazilian_installation_is_understood() {
        use Category::*;
        let lib = library(&[
            ("Sceneryobjects\\Cidade\\1A_CASA 11.sco", "casa", Objects),
            ("Sceneryobjects\\Cidade\\padaria.sco", "", Objects),
            ("Sceneryobjects\\ARVORES\\ipe 2.sco", "", Objects),
            ("Sceneryobjects\\VEGETAÇOES\\x3.sco", "", Objects),
            ("Sceneryobjects\\Cidade\\orelhao.sco", "", Objects),
            ("Sceneryobjects\\Cidade\\placa casa.sco", "", Objects),
            ("Sceneryobjects\\Tramo\\casa.sco", "", Objects),
        ]);
        let (b, t) = candidates(&lib);
        assert_eq!(b, ["Sceneryobjects\\Cidade\\1A_CASA 11.sco", "Sceneryobjects\\Cidade\\padaria.sco"]);
        assert_eq!(t, ["Sceneryobjects\\ARVORES\\ipe 2.sco", "Sceneryobjects\\VEGETAÇOES\\x3.sco"]);
        assert_eq!(prop_candidates(&lib, &[]), [(Prop::PhoneBox, "Sceneryobjects\\Cidade\\orelhao.sco".to_string())]);
    }

    #[test]
    fn the_likeliest_lamp_comes_first() {
        use Category::*;
        let lib = library(&[
            ("Sceneryobjects\\Lampen\\bench.sco", "", Objects),
            ("Sceneryobjects\\A\\lamp_broken.sco", "", Objects),
            ("Sceneryobjects\\A\\street_lamp.sco", "", Objects),
            ("Sceneryobjects\\B\\poste.sco", "", Objects),
            ("Sceneryobjects\\C\\glow_lamp.sco", "", Objects),
            ("Sceneryobjects\\C\\glow_bar.sco", "", Objects),
            ("Sceneryobjects\\C\\signal_lamp.sco", "", Objects),
            ("Sceneryobjects\\G\\carpark_bus.sco", "", Technical),
            ("Sceneryobjects\\G\\carpark.sco", "", Technical),
        ]);
        let of = |home: &[Lang], k: Prop| -> Vec<String> { prop_candidates(&lib, home).into_iter().filter(|p| p.0 == k).map(|p| p.1.rsplit('\\').next().unwrap().to_string()).collect() };
        assert_eq!(of(&[Lang::En], Prop::Lamp), ["glow_lamp.sco", "street_lamp.sco", "poste.sco", "lamp_broken.sco"]);
        assert_eq!(of(&[Lang::Ibero], Prop::Lamp)[..2], ["glow_lamp.sco", "poste.sco"]);
        assert_eq!(of(&[], Prop::Bench), ["bench.sco"]);
        assert_eq!(of(&[], Prop::Car), ["carpark.sco"]);
    }

    #[test]
    fn trees_are_chosen_by_height_and_kind() {
        let t = |rel: &str, h: f64, conifer: bool| TreeModel { rel: rel.into(), height: h, conifer, bush: h < 2.5 };
        let c = Catalogue { trees: vec![t("oak", 15.0, false), t("birch", 8.0, false), t("fir", 18.0, true), t("bush", 1.5, false)], ..Default::default() };
        assert_eq!(c.tree_for(9.0, Some(false), false, 0.0).unwrap().0.rel, "birch");
        assert_eq!(c.tree_for(16.0, Some(true), false, 0.0).unwrap().0.rel, "fir");
        assert_eq!(c.tree_for(1.0, None, true, 0.0).unwrap().0.rel, "bush");
        let bushes = Catalogue { trees: vec![t("bush", 1.5, false)], ..Default::default() };
        assert!(bushes.tree_for(9.0, None, false, 0.0).is_none());
        let (_, s) = c.tree_for(30.0, Some(true), false, 0.0).unwrap();
        assert!((s - 1.6).abs() < 1e-9, "scaled at most 1.6");
    }
}
