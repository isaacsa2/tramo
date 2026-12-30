//! What the cut of each tile's ground hangs on: the roads and plates that cut it, and nothing
//! else. A tile is cut again when one of those on it or beside it changed - not when a tree was
//! planted there, nor when some model was read for the catalogue.

use super::*;

/// What a model means to the ground: nothing yet, nothing at all, or a plate or a hole (the
/// model itself, so one read again counts as another).
#[derive(Clone, Default)]
enum Cutter {
    #[default]
    Unread,
    None,
    Some(Arc<ObjectModel>),
}

impl Cutter {
    fn mark(&self) -> u64 {
        match self {
            Cutter::Some(m) => Arc::as_ptr(m) as usize as u64,
            _ => 0,
        }
    }
}

struct Watched {
    /// (held, so another tile's contents never come to lie at the same address)
    tile: Arc<omsi_map::Tile>,
    /// Its objects: which file, and where they stand.
    objects: Vec<(u32, u64)>,
    models: u64,
    objects_sign: u64,
    sign: u64,
}

#[derive(Default)]
pub(super) struct CutWatch {
    ids: HashMap<String, u32>,
    files: Vec<(String, Cutter)>,
    /// Goes up when a file's `Cutter` became another.
    models: u64,
    assets_seen: (usize, usize, u64),
    tiles: HashMap<TileKey, Watched>,
}

impl CutWatch {
    /// Look at the shown tiles again. `spline`: what a spline does to the ground (None: nothing,
    /// or not built yet).
    pub fn look(&mut self, disp: &[(TileKey, Arc<omsi_map::Tile>)], assets_now: (usize, usize, u64), mut model: impl FnMut(&str) -> Option<Arc<ObjectModel>>, spline: impl Fn(TileKey, i64) -> Option<u64>) {
        if self.tiles.len() > disp.len() {
            let keep: std::collections::HashSet<TileKey> = disp.iter().map(|d| d.0).collect();
            self.tiles.retain(|k, _| keep.contains(k));
        }
        let known = self.files.len();
        for (k, t) in disp {
            if self.tiles.get(k).is_some_and(|w| Arc::ptr_eq(&w.tile, t)) {
                continue;
            }
            let objects = t
                .objects
                .iter()
                .map(|o| {
                    let id = match self.ids.get(&o.file) {
                        Some(id) => *id,
                        None => {
                            let id = self.files.len() as u32;
                            self.ids.insert(o.file.clone(), id);
                            self.files.push((o.file.clone(), Cutter::default()));
                            id
                        }
                    };
                    (id, hash_of(&(o.id, o.pos.map(f64::to_bits), o.rot.map(f64::to_bits))))
                })
                .collect();
            self.tiles.insert(*k, Watched { tile: t.clone(), objects, models: u64::MAX, objects_sign: 0, sign: 0 });
        }
        if assets_now != self.assets_seen || self.files.len() != known {
            self.assets_seen = assets_now;
            for (f, was) in &mut self.files {
                let now = match model(f) {
                    None => Cutter::Unread,
                    Some(m) if m.surface || !m.holes.is_empty() => Cutter::Some(m),
                    Some(_) => Cutter::None,
                };
                if now.mark() != was.mark() {
                    self.models += 1;
                }
                *was = now;
            }
        }
        for (k, t) in disp {
            let Some(w) = self.tiles.get_mut(k) else { continue };
            if w.models != self.models {
                w.models = self.models;
                w.objects_sign = w.objects.iter().fold(0, |h: u64, (id, pose)| match self.files[*id as usize].1.mark() {
                    0 => h,
                    m => hash_of(&(h, m, pose)),
                });
            }
            w.sign = t.splines.iter().filter(|s| !s.deleted).fold(w.objects_sign, |h, s| match spline(*k, s.id) {
                None => h,
                Some(v) => (h.rotate_left(9) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15),
            });
        }
    }

    /// The tile and the eight round it, as they were last looked at.
    pub fn round(&self, key: TileKey) -> [Option<u64>; 9] {
        std::array::from_fn(|i| self.tiles.get(&(key.0 + i as i32 % 3 - 1, key.1 + i as i32 / 3 - 1)).map(|w| w.sign))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(objects: &[(&str, f64)]) -> Arc<omsi_map::Tile> {
        let mut t = omsi_map::Tile::default();
        for (i, (f, x)) in objects.iter().enumerate() {
            t.objects.push(omsi_map::MapObject { file: f.to_string(), id: i as i64 + 1, pos: [*x, 10.0, 0.0], ..Default::default() });
        }
        t.splines.push(MapSpline { id: 50, ..Default::default() });
        Arc::new(t)
    }

    fn model(surface: bool) -> Arc<ObjectModel> {
        Arc::new(ObjectModel { surface, ..Default::default() })
    }

    #[test]
    fn a_tile_is_cut_again_for_a_plate_or_a_road_and_not_for_a_tree() {
        let (tree, plate) = (model(false), model(true));
        let mut w = CutWatch::default();
        let look = |w: &mut CutWatch, t: &Arc<omsi_map::Tile>, read: usize, road: Option<u64>| {
            let (tree, plate) = (tree.clone(), plate.clone());
            let n = read;
            w.look(&[((0, 0), t.clone())], (read, 0, 0), move |f| if n < 2 { None } else if f == "plate" { Some(plate.clone()) } else { Some(tree.clone()) }, |_, _| road);
            w.round((0, 0))[4]
        };
        let t = tile(&[("tree", 5.0), ("plate", 40.0)]);
        let unread = look(&mut w, &t, 1, None);
        let read = look(&mut w, &t, 2, None);
        assert_ne!(unread, read, "the plate's model came in");
        assert_eq!(look(&mut w, &t, 9, None), read, "models read for the catalogue are nothing to it");
        assert_eq!(look(&mut w, &tile(&[("tree", 90.0), ("plate", 40.0)]), 9, None), read, "a tree moved");
        assert_ne!(look(&mut w, &tile(&[("tree", 5.0), ("plate", 41.0)]), 9, None), read, "the plate moved");
        let road = look(&mut w, &t, 9, Some(7));
        assert_ne!(road, read, "a road was built");
        assert_ne!(look(&mut w, &t, 9, Some(8)), road, "and laid otherwise");
    }

    #[test]
    fn a_plate_read_again_is_another_and_a_neighbour_counts() {
        let mut w = CutWatch::default();
        let t = tile(&[("plate", 1.0)]);
        let (a, b) = (model(true), model(true));
        w.look(&[((0, 0), t.clone())], (1, 0, 0), |_| Some(a.clone()), |_, _| None);
        let before = w.round((1, 0));
        assert_eq!((before[3].is_some(), before[4]), (true, None), "the tile to the west of (1, 0)");
        w.look(&[((0, 0), t)], (1, 0, 1), |_| Some(b.clone()), |_, _| None);
        assert_ne!(w.round((1, 0)), before);
    }
}
