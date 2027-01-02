//! Taking water off the map: the lake or the river clicked, or all of it. OMSI's water is one
//! surface over a whole tile, seen where the ground lies below it: so the bed is filled up to
//! just above the water, and a tile with nothing left under its surface loses that too.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::helpers::{ground_cap, owners, road_points_near, set_world_sample, world_sample};
use super::*;

const N: i64 = (TERRAIN_SAMPLES - 1) as i64;
/// Ground this little under the water counts as its shore (m).
const SHORE: f32 = 0.02;
/// A filled bed ends this much above the water (m).
const ABOVE: f32 = 0.05;
/// How far from the water it may be clicked (terrain samples, 5 m each).
const NEAR: i64 = 2;

fn tiles_at(gx: i64, gy: i64) -> impl Iterator<Item = (i64, i64)> {
    owners(gx, N).into_iter().flat_map(move |x| owners(gy, N).into_iter().map(move |y| (x, y)))
}

/// The water's height at a sample of the map-wide grid (the higher one where two tiles meet).
fn level_at(doc: &Document, gx: i64, gy: i64) -> Option<f32> {
    tiles_at(gx, gy)
        .filter_map(|(tx, ty)| {
            let w = doc.tiles.get(&(tx as i32, ty as i32))?.water?;
            let (x, y) = ((gx - tx * N) as f32 / N as f32, (gy - ty * N) as f32 / N as f32);
            Some((w[0] * (1.0 - x) + w[1] * x) * (1.0 - y) + (w[2] * (1.0 - x) + w[3] * x) * y)
        })
        .max_by(f32::total_cmp)
}

/// The water's height where the ground lies under it.
fn wet(doc: &Document, gx: i64, gy: i64) -> Option<f32> {
    let level = level_at(doc, gx, gy)?;
    (world_sample(doc, gx, gy, N)? < level - SHORE).then_some(level)
}

/// The samples of a tile, its border included.
fn samples(k: TileKey) -> impl Iterator<Item = (i64, i64)> {
    let (x, y) = (k.0 as i64 * N, k.1 as i64 * N);
    (0..=N).flat_map(move |j| (0..=N).map(move |i| (x + i, y + j)))
}

/// The water round `p`: every wet sample that hangs together with the one nearest to it.
fn body(doc: &Document, p: DVec2) -> HashSet<(i64, i64)> {
    let cell = tile_size() / N as f64;
    let (cx, cy) = ((p.x / cell).round() as i64, (p.y / cell).round() as i64);
    let round = |x: i64, y: i64, r: i64| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (x + dx, y + dy)));
    let off = |g: &(i64, i64)| (DVec2::new(g.0 as f64, g.1 as f64) * cell - p).length();
    let Some(start) = round(cx, cy, NEAR).filter(|g| wet(doc, g.0, g.1).is_some()).min_by(|a, b| off(a).total_cmp(&off(b))) else { return HashSet::new() };
    let mut all = HashSet::from([start]);
    let mut next = vec![start];
    while let Some((x, y)) = next.pop() {
        for g in round(x, y, 1) {
            if !all.contains(&g) && wet(doc, g.0, g.1).is_some() {
                all.insert(g);
                next.push(g);
            }
        }
    }
    all
}

impl Editor {
    /// Take away the lake or the river at `at`, or with none all the water of the map. With
    /// `water_fill` its bed is filled up; without, only the surfaces of its tiles go and the
    /// ground stays as it is. One undo step. Whether there was any.
    pub fn take_water(&mut self, assets: &mut Assets, at: Option<DVec2>) -> bool {
        let Some(doc) = self.doc.as_mut() else { return false };
        let gone: HashSet<(i64, i64)> = match at {
            Some(p) => body(doc, p),
            None => doc.tiles.iter().filter(|(_, t)| t.water.is_some()).flat_map(|(k, _)| samples(*k)).filter(|g| wet(doc, g.0, g.1).is_some()).collect(),
        };
        // (the tiles whose surface goes: those with no other water under it)
        let under: BTreeSet<TileKey> = match at {
            Some(_) => gone.iter().flat_map(|g| tiles_at(g.0, g.1)).map(|(x, y)| (x as i32, y as i32)).collect(),
            None => doc.tiles.keys().copied().collect(),
        };
        let bare: Vec<TileKey> = under
            .into_iter()
            .filter(|k| doc.tiles.get(k).is_some_and(|t| t.water.is_some()))
            .filter(|k| !self.water_fill || samples(*k).all(|g| gone.contains(&g) || wet(doc, g.0, g.1).is_none()))
            .collect();
        if gone.is_empty() && (at.is_some() || bare.is_empty()) {
            self.toast(tr("There is no water here"));
            return false;
        }
        self.history.begin(tr("Remove water"));
        if self.water_fill {
            let cell = tile_size() / N as f64;
            let mut by_tile: BTreeMap<TileKey, Vec<(i64, i64, f32)>> = BTreeMap::new();
            for (x, y) in gone {
                if let Some(level) = level_at(doc, x, y) {
                    by_tile.entry(((x.div_euclid(N)) as i32, (y.div_euclid(N)) as i32)).or_default().push((x, y, level + ABOVE));
                }
            }
            for (k, fill) in by_tile {
                // (never up through a road that runs low over the water)
                let roads = road_points_near(doc, assets, tile_origin(k) + DVec2::splat(tile_size() / 2.0), tile_size());
                for (x, y, h) in fill {
                    let Some(old) = world_sample(doc, x, y, N) else { continue };
                    let cap = ground_cap(&roads, DVec2::new(x as f64, y as f64) * cell, cell).unwrap_or(f64::MAX) as f32;
                    set_world_sample(doc, &mut self.history, x, y, N, h.min(cap.max(old)));
                }
            }
        }
        for k in bare {
            self.history.touch_tile(doc, k);
            if let Some(t) = doc.tiles.get_mut(&k) {
                t.water = None;
                t.touch_content();
            }
        }
        self.history.commit();
        self.toast(tr("Water removed"));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three tiles in a row on a flat ground: a lake on the first, a river over all of them.
    fn wet_map() -> Editor {
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(3));
        (ed.water_depth, ed.water_bank, ed.river_width) = (2.0, 10.0, 20.0);
        ed.water_shape = WaterShape::Lake;
        ed.water_pts = [(60.0, 60.0), (140.0, 60.0), (140.0, 140.0), (60.0, 140.0)].map(|(x, y)| DVec3::new(x, y, 0.0)).to_vec();
        assert!(ed.make_water());
        ed.water_shape = WaterShape::River;
        ed.water_pts = vec![DVec3::new(20.0, 220.0, 0.0), DVec3::new(880.0, 220.0, 0.0)];
        assert!(ed.make_water());
        ed
    }

    fn surfaces(ed: &Editor) -> Vec<bool> {
        (0..3).map(|x| ed.doc.as_ref().unwrap().tiles[&(x, 0)].water.is_some()).collect()
    }

    fn depth(ed: &Editor, x: f64, y: f64) -> f64 {
        ed.doc.as_ref().unwrap().ground(DVec2::new(x, y)) + 0.3
    }

    fn take(ed: &mut Editor, at: Option<DVec2>) -> bool {
        ed.take_water(&mut Assets::new(std::path::PathBuf::new(), std::path::PathBuf::new()), at)
    }

    #[test]
    fn the_water_clicked_goes_over_its_tiles_and_the_other_stays() {
        let mut ed = wet_map();
        assert_eq!(surfaces(&ed), [true; 3]);
        assert!(!take(&mut ed, Some(DVec2::new(250.0, 100.0))), "dry ground");
        assert!(take(&mut ed, Some(DVec2::new(150.0, 220.0))));
        // (the river is filled on all three tiles; the first keeps its surface for the lake)
        assert_eq!(surfaces(&ed), [true, false, false]);
        assert!([150.0, 300.0, 850.0].iter().all(|x| depth(&ed, *x, 220.0) > 0.0));
        assert!(depth(&ed, 100.0, 100.0) < -1.5);
        assert!(take(&mut ed, Some(DVec2::new(100.0, 100.0))));
        assert_eq!(surfaces(&ed), [false; 3]);
        // (an undo for each)
        for left in [[true, false, false], [true; 3]] {
            ed.history.undo(ed.doc.as_mut().unwrap());
            assert_eq!(surfaces(&ed), left);
        }
        assert!(depth(&ed, 150.0, 220.0) < -1.5);
    }

    #[test]
    fn all_of_it_goes_at_once_and_the_ground_stays_if_asked() {
        let mut ed = wet_map();
        ed.water_fill = false;
        assert!(take(&mut ed, None));
        assert_eq!(surfaces(&ed), [false; 3]);
        assert!(depth(&ed, 100.0, 100.0) < -1.5);
        assert!(!take(&mut ed, None));
        ed.history.undo(ed.doc.as_mut().unwrap());
        ed.water_fill = true;
        assert!(take(&mut ed, None));
        assert!(depth(&ed, 100.0, 100.0) > 0.0 && depth(&ed, 850.0, 220.0) > 0.0);
    }

    #[test]
    fn a_click_takes_the_water_under_the_mouse() {
        let mut ed = wet_map();
        let (mut assets, lib) = (Assets::new(std::path::PathBuf::new(), std::path::PathBuf::new()), Library::default());
        ed.set_tool(Tool::Terrain);
        ed.terrain_mode = TerrainMode::Water;
        ed.water_shape = WaterShape::Remove;
        ed.hover_point(&mut assets, &lib, DVec3::new(600.0, 220.0, -2.3));
        ed.left_press(&mut assets, &lib, false);
        assert_eq!(surfaces(&ed), [true, false, false]);
    }
}
