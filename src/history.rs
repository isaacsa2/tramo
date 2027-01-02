//! Undo and redo: every edit keeps the tiles it changed (and the global settings, the
//! timetable) as they were before it, and stepping back swaps them in again.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use omsi_map::GlobalCfg;

use crate::collab::merge::{self, Sides};
use crate::doc::{next_rev, Document, TileDoc, TileKey};

#[derive(Clone)]
struct Step {
    label: String,
    /// Each tile before the edit (None: it did not exist).
    tiles: BTreeMap<TileKey, Option<TileDoc>>,
    global: Option<(GlobalCfg, Vec<TileKey>)>,
    timetable: Option<crate::timetable::Timetable>,
    traffic: Option<crate::traffic::Traffic>,
    descriptions: Option<crate::descriptions::Descriptions>,
    groups: Option<Vec<crate::mapgroups::MapGroup>>,
    generated: Option<crate::mapgen::again::Generated>,
    /// The map's `ai_back_out.cfg`, kept by the window that edits it, and what it was.
    back_out: Option<(crate::back_out::Shared, crate::back_out::BackOut)>,
    /// When it was made (edits of one kind in quick succession are one step).
    at: std::time::Instant,
    /// The tiles it did not change are dropped from it (see `History::settle`).
    settled: bool,
    /// The memory it holds, about (0: not weighed yet).
    bytes: usize,
}

/// What a window's edit changed, as it was before (see `History::push_snapshot`).
#[derive(Default)]
pub struct Snapshot {
    pub global: Option<(GlobalCfg, Vec<TileKey>)>,
    pub timetable: Option<crate::timetable::Timetable>,
    pub traffic: Option<crate::traffic::Traffic>,
    pub descriptions: Option<crate::descriptions::Descriptions>,
    pub groups: Option<Vec<crate::mapgroups::MapGroup>>,
}

/// Snapshots of one kind closer together than this make one step (typing a name, dragging
/// a value).
const MERGE: std::time::Duration = std::time::Duration::from_millis(1500);

/// The parts of the map the kept edits, undos and redos changed (multiplayer passes them on).
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Changed {
    pub tiles: BTreeSet<TileKey>,
    pub global: bool,
    pub timetable: bool,
    pub traffic: bool,
    pub descriptions: bool,
    pub groups: bool,
}

impl Changed {
    pub fn is_empty(&self) -> bool {
        *self == Changed::default()
    }

    fn add(&mut self, s: &Step) {
        // (a step not settled yet tells its tiles once it is: until then it holds them all)
        if s.settled {
            self.tiles.extend(s.tiles.keys().copied());
        }
        self.global |= s.global.is_some();
        self.timetable |= s.timetable.is_some();
        self.traffic |= s.traffic.is_some();
        self.descriptions |= s.descriptions.is_some();
        self.groups |= s.groups.is_some();
    }

    /// Whether the step changed any of these.
    fn meets(&self, s: &Step) -> bool {
        s.tiles.keys().any(|k| self.tiles.contains(k)) || (self.global && s.global.is_some()) || (self.timetable && s.timetable.is_some()) || (self.traffic && s.traffic.is_some()) || (self.descriptions && s.descriptions.is_some()) || (self.groups && s.groups.is_some())
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    open: Option<Step>,
    /// How many steps were ever kept (for `mark` / `merge_since`).
    kept: u64,
    /// What changed since `take_changed`.
    changed: Changed,
    /// Whether `built` is kept (some road type has traffic rules to give the roads built).
    pub watch_built: bool,
    /// For each edit kept since `take_built`: the tiles it changed and the splines on them
    /// before it (what it built is what is there now and was not).
    built: Vec<(Vec<TileKey>, HashSet<i64>)>,
}

const LIMIT: usize = 100;

/// The memory the steps may hold together: past it the oldest go, as past `LIMIT`. (A step on a
/// whole map of a thousand tiles takes a good part of it by itself.)
const MEMORY: usize = if cfg!(target_os = "android") { 128 << 20 } else { 512 << 20 };

impl History {
    /// Start an edit (ends one still open).
    pub fn begin(&mut self, label: &str) {
        self.commit();
        self.open = Some(Step { label: label.to_string(), tiles: BTreeMap::new(), global: None, timetable: None, traffic: None, descriptions: None, groups: None, generated: None, back_out: None, at: std::time::Instant::now(), settled: false, bytes: 0 });
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Keep a tile as it is now, before the open edit changes it (once per edit).
    pub fn touch_tile(&mut self, doc: &Document, k: TileKey) {
        self.settle(doc);
        if let Some(s) = &mut self.open {
            s.tiles.entry(k).or_insert_with(|| doc.tiles.get(&k).cloned());
        }
    }

    /// Keep the global settings and the tile list.
    pub fn touch_global(&mut self, doc: &Document) {
        self.settle(doc);
        if let Some(s) = &mut self.open {
            if s.global.is_none() {
                s.global = Some((doc.global.clone(), doc.order.clone()));
            }
        }
    }

    /// Keep the record of what the map generator made.
    pub fn touch_generated(&mut self, doc: &Document) {
        if let Some(s) = &mut self.open {
            s.generated.get_or_insert_with(|| doc.generated.clone());
        }
    }

    /// Keep the traffic files as they are (the trolleybus wire changed with the tiles that show
    /// it: one step).
    pub fn touch_traffic(&mut self, doc: &Document) {
        if let Some(s) = &mut self.open {
            if s.traffic.is_none() {
                s.traffic = Some(doc.traffic.clone());
            }
        }
    }

    /// Drop from the steps kept since the last call the tiles they did not change: many edits
    /// keep every tile of the map, as they cannot tell beforehand which they will reach, and
    /// each such step would else hold a copy of the whole map.
    pub fn settle(&mut self, doc: &Document) {
        for s in self.undo.iter_mut().filter(|s| !s.settled) {
            s.tiles.retain(|k, old| !unchanged(old.as_ref(), doc.tiles.get(k)));
            s.settled = true;
            self.changed.tiles.extend(s.tiles.keys().copied());
        }
    }

    /// `settle`, and forget the oldest steps while all of them hold more than `MEMORY`; the last
    /// one always stays. Not for the middle of a run of edits that are to be one step
    /// (`merge_since`): what was there before the run is in its first steps.
    pub fn trim(&mut self, doc: &Document) {
        self.trim_to(doc, MEMORY);
    }

    fn trim_to(&mut self, doc: &Document, most: usize) {
        self.settle(doc);
        for s in self.undo.iter_mut().chain(&mut self.redo).filter(|s| s.bytes == 0) {
            s.bytes = weigh(s);
        }
        let mut held: usize = self.undo.iter().chain(&self.redo).map(|s| s.bytes).sum();
        let mut gone = 0;
        while held > most && gone + 1 < self.undo.len() {
            held -= self.undo[gone].bytes;
            gone += 1;
        }
        if gone > 0 {
            self.undo.drain(..gone);
            log::info!("undo: the {gone} oldest step(s) forgotten, {} left hold about {} MB", self.undo.len(), held >> 20);
        }
    }

    /// Drop the open edit unkept (it changed nothing).
    pub fn cancel(&mut self) {
        self.open = None;
    }

    /// Drop the open edit and put back what it touched, as it was when the edit began (for a
    /// tool that found out half-way that it cannot finish).
    pub fn rollback(&mut self, doc: &mut Document) {
        if let Some(s) = self.open.take() {
            let back = apply(doc, s);
            self.changed.add(&back);
        }
    }

    /// Close the open edit (nothing kept: it is dropped).
    pub fn commit(&mut self) {
        if let Some(s) = self.open.take() {
            if s.tiles.is_empty() && s.global.is_none() && s.timetable.is_none() && s.traffic.is_none() && s.descriptions.is_none() && s.groups.is_none() && s.generated.is_none() && s.back_out.is_none() {
                return;
            }
            self.changed.add(&s);
            if self.watch_built && !s.tiles.is_empty() {
                let ids = s.tiles.values().flatten().flat_map(|t| t.tile.splines.iter().map(|p| p.id)).collect();
                self.built.push((s.tiles.keys().copied().collect(), ids));
                if self.built.len() > LIMIT {
                    self.built.remove(0);
                }
            }
            self.undo.push(s);
            self.kept += 1;
            if self.undo.len() > LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    /// Where the history stands now, for `merge_since`.
    pub fn mark(&mut self) -> u64 {
        self.commit();
        self.kept
    }

    /// The steps kept since `mark` made one, under `label` (a run of edits that belong
    /// together: undone at once). Each thing is kept as it was before the first of them.
    pub fn merge_since(&mut self, mark: u64, label: &str) {
        self.commit();
        let n = (self.kept.saturating_sub(mark) as usize).min(self.undo.len());
        if n < 2 {
            if let (1, Some(last)) = (n, self.undo.last_mut()) {
                last.label = label.to_string();
            }
            return;
        }
        let steps: Vec<Step> = self.undo.split_off(self.undo.len() - n);
        let mut merged = Step { label: label.to_string(), tiles: BTreeMap::new(), global: None, timetable: None, traffic: None, descriptions: None, groups: None, generated: None, back_out: None, at: std::time::Instant::now(), settled: false, bytes: 0 };
        for s in steps {
            for (k, t) in s.tiles {
                merged.tiles.entry(k).or_insert(t);
            }
            merged.global = merged.global.or(s.global);
            merged.timetable = merged.timetable.or(s.timetable);
            merged.traffic = merged.traffic.or(s.traffic);
            merged.descriptions = merged.descriptions.or(s.descriptions);
            merged.groups = merged.groups.or(s.groups);
            merged.generated = merged.generated.or(s.generated);
            merged.back_out = merged.back_out.or(s.back_out);
        }
        self.undo.push(merged);
        // (they count as one step now: a mark taken before them, for a merge round this one,
        // must not reach past them into the steps before)
        self.kept -= n as u64 - 1;
    }

    /// A finished edit of a window, given as the state before it: one undo step, or part of
    /// the last one when that was of the same kind a moment ago.
    pub fn push_snapshot(&mut self, label: &str, before: Snapshot) {
        self.commit();
        self.changed.global |= before.global.is_some();
        self.changed.timetable |= before.timetable.is_some();
        self.changed.traffic |= before.traffic.is_some();
        self.changed.descriptions |= before.descriptions.is_some();
        self.changed.groups |= before.groups.is_some();
        if let Some(last) = self.undo.last_mut() {
            let same = last.label == label && last.tiles.is_empty() && last.global.is_some() == before.global.is_some() && last.timetable.is_some() == before.timetable.is_some() && last.traffic.is_some() == before.traffic.is_some() && last.descriptions.is_some() == before.descriptions.is_some() && last.groups.is_some() == before.groups.is_some();
            if same && self.redo.is_empty() && last.at.elapsed() < MERGE {
                last.at = std::time::Instant::now();
                return;
            }
        }
        if before.global.is_none() && before.timetable.is_none() && before.traffic.is_none() && before.descriptions.is_none() && before.groups.is_none() {
            return;
        }
        self.undo.push(Step { label: label.to_string(), tiles: BTreeMap::new(), global: before.global, timetable: before.timetable, traffic: before.traffic, descriptions: before.descriptions, groups: before.groups, generated: None, back_out: None, at: std::time::Instant::now(), settled: true, bytes: 0 });
        self.kept += 1;
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// The same for the map's `ai_back_out.cfg`.
    pub fn push_back_out(&mut self, label: &str, shared: &crate::back_out::Shared, before: crate::back_out::BackOut) {
        self.commit();
        if let Some(last) = self.undo.last_mut().filter(|s| s.back_out.is_some() && s.at.elapsed() < MERGE) {
            if self.redo.is_empty() {
                last.at = std::time::Instant::now();
                return;
            }
        }
        self.begin(label);
        if let Some(s) = &mut self.open {
            s.back_out = Some((shared.clone(), before));
        }
        self.commit();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.open.is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The steps undo goes back through (the latest last), and those redo brings again (the
    /// next first).
    pub fn steps(&self) -> (Vec<&str>, Vec<&str>) {
        let mut undo: Vec<&str> = self.undo.iter().map(|s| s.label.as_str()).collect();
        if let Some(o) = &self.open {
            undo.push(o.label.as_str());
        }
        (undo, self.redo.iter().rev().map(|s| s.label.as_str()).collect())
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    pub fn undo(&mut self, doc: &mut Document) {
        self.commit();
        self.settle(doc);
        if let Some(s) = self.undo.pop() {
            let back = apply(doc, s);
            self.changed.add(&back);
            self.redo.push(back);
        }
    }

    pub fn redo(&mut self, doc: &mut Document) {
        self.commit();
        if let Some(s) = self.redo.pop() {
            let back = apply(doc, s);
            self.changed.add(&back);
            self.undo.push(back);
        }
    }

    /// The object files the tiles kept for undo and redo name (what a step can bring back).
    pub fn object_files(&self) -> impl Iterator<Item = &str> {
        self.undo.iter().chain(&self.redo).chain(&self.open).flat_map(|s| s.tiles.values().flatten()).flat_map(|t| t.tile.objects.iter().map(|o| o.file.as_str()))
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.open = None;
        self.changed = Changed::default();
        self.built.clear();
    }

    /// The edits kept since the last call (when `watch_built`): the tiles each changed and the
    /// IDCodes of the splines on them before it.
    pub fn take_built(&mut self) -> Vec<(Vec<TileKey>, HashSet<i64>)> {
        std::mem::take(&mut self.built)
    }

    /// A tile changed after the step that changed it was kept, as part of it (the step keeps
    /// it as it was before, so an undo takes this back too): passed on as changed.
    pub fn changed_after(&mut self, k: TileKey) {
        self.changed.tiles.insert(k);
    }

    /// What the kept edits, undos and redos changed since the last call.
    pub fn take_changed(&mut self, doc: &Document) -> Changed {
        self.settle(doc);
        std::mem::take(&mut self.changed)
    }

    /// Somebody else changed a tile from `old` to `new`: the steps that keep it take their
    /// change too, so undoing one puts back this editor's own work only. A step on the very
    /// thing they changed cannot, and every step on that tile is forgotten then. `sent`: `old`
    /// as it reads after going over the network (`new` is compared with that).
    pub fn rebase_tile(&mut self, k: TileKey, old: Option<&TileDoc>, sent: Option<&TileDoc>, new: Option<&TileDoc>) {
        let mut ok = true;
        for kept in self.undo.iter_mut().chain(&mut self.redo).filter_map(|s| s.tiles.get_mut(&k)) {
            let joined = match (old, sent, new, kept.as_ref()) {
                (Some(old), Some(sent), Some(new), Some(kept)) => merge::tile(Sides { my_base: old, mine: kept, their_base: sent, theirs: new }).filter(|j| j.1 == 0),
                _ => None,
            };
            match joined {
                Some((t, _)) => *kept = Some(t),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            self.forget(&Changed { tiles: [k].into(), ..Default::default() });
        }
    }

    /// The same for the global settings and the tile list.
    pub fn rebase_global(&mut self, old: (&GlobalCfg, &Vec<TileKey>), sent: &GlobalCfg, new: &GlobalCfg) {
        let mut ok = true;
        for (g, order) in self.undo.iter_mut().chain(&mut self.redo).filter_map(|s| s.global.as_mut()) {
            let joined = merge::global(Sides { my_base: old.0, mine: g, their_base: sent, theirs: new });
            let listed = merge::order(Sides { my_base: old.1, mine: order, their_base: &sent.raw_tiles, theirs: &new.raw_tiles });
            match (joined, listed) {
                (Some(j), Some(l)) => (*g, *order) = (j, l),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            self.forget(&Changed { global: true, ..Default::default() });
        }
    }

    /// Forget every step that changed any of these (somebody else changed them: undoing such a
    /// step would put back what was there before their edit). The edit still open goes too.
    pub fn forget(&mut self, parts: &Changed) {
        if parts.is_empty() {
            return;
        }
        if self.open.as_ref().map(|s| parts.meets(s)).unwrap_or(false) {
            self.open = None;
        }
        self.undo.retain(|s| !parts.meets(s));
        self.redo.retain(|s| !parts.meets(s));
    }
}

/// The memory a step holds, about: its tiles' ground, paint and things; the rest by the length
/// of it written out (the generator's record is shared, not copied).
fn weigh(s: &Step) -> usize {
    use std::fmt::Write;
    struct Written(usize);
    impl Write for Written {
        fn write_str(&mut self, t: &str) -> std::fmt::Result {
            self.0 += t.len();
            Ok(())
        }
    }
    let mut w = Written(s.tiles.values().flatten().map(tile_bytes).sum());
    let _ = write!(w, "{:?}{:?}{:?}{:?}{:?}", s.global, s.timetable, s.traffic, s.descriptions, s.groups);
    w.0
}

fn tile_bytes(t: &TileDoc) -> usize {
    use std::mem::size_of;
    let texts = |v: &[String]| v.iter().map(|s| size_of::<String>() + s.len()).sum::<usize>();
    let things = |t: &omsi_map::Tile| {
        let objects: usize = t.objects.iter().chain(&t.attach_objects).map(|o| size_of::<omsi_map::MapObject>() + o.file.len() + texts(&o.extra)).sum();
        let rows: usize = t.spline_attachments.iter().map(|a| size_of::<omsi_map::SplineAttachment>() + a.file.len() + texts(&a.strings)).sum();
        objects + rows + t.splines.iter().map(|s| size_of::<omsi_map::MapSpline>() + s.file.len()).sum::<usize>()
    };
    let ground = t.terrain.heights.len() * size_of::<f32>() + t.masks.iter().flatten().map(Vec::len).sum::<usize>();
    size_of::<TileDoc>() + ground + things(&t.tile) + t.chrono.iter().map(things).sum::<usize>()
}

/// Whether a tile is still as it was kept: nothing has given it a new revision since, and its
/// contents are the same (an edit that forgot to give it one still counts as a change).
fn unchanged(old: Option<&TileDoc>, now: Option<&TileDoc>) -> bool {
    let (Some(a), Some(b)) = (old, now) else { return old.is_none() && now.is_none() };
    (a.content_rev, a.terrain_rev, a.mask_rev) == (b.content_rev, b.terrain_rev, b.mask_rev) && a.water == b.water && a.tile == b.tile && a.terrain == b.terrain && a.masks == b.masks
}

/// Put a step's state into the document; returns the state it replaced (the opposite step).
fn apply(doc: &mut Document, s: Step) -> Step {
    let mut back = Step { label: s.label.clone(), tiles: BTreeMap::new(), global: None, timetable: None, traffic: None, descriptions: None, groups: None, generated: None, back_out: None, at: s.at, settled: true, bytes: 0 };
    for (k, t) in s.tiles {
        // (a tile the step kept but did not change stays as it is: marked changed, it would
        // be written again on the next save and lose its light map)
        if unchanged(t.as_ref(), doc.tiles.get(&k)) {
            continue;
        }
        let now = match t {
            Some(mut t) => {
                // new revisions: whatever shows the tile builds it again
                t.terrain_rev = next_rev();
                t.mask_rev = next_rev();
                t.content_rev = next_rev();
                t.dirty = true;
                doc.tiles.insert(k, t)
            }
            None => doc.tiles.remove(&k),
        };
        back.tiles.insert(k, now);
    }
    if let Some((g, order)) = s.global {
        // (IDCodes given out stay given out: junction files are named by them)
        let next = doc.global.next_id_code.max(g.next_id_code);
        back.global = Some((std::mem::replace(&mut doc.global, g), std::mem::replace(&mut doc.order, order)));
        doc.global.next_id_code = next;
        doc.global_rev = next_rev();
    }
    if let Some(t) = s.timetable {
        let old = std::mem::replace(&mut doc.timetable, t);
        doc.timetable.restored(&old);
        back.timetable = Some(old);
    }
    if let Some(t) = s.traffic {
        back.traffic = Some(std::mem::replace(&mut doc.traffic, t));
        doc.traffic.restored();
    }
    if let Some(d) = s.descriptions {
        let old = std::mem::replace(&mut doc.descriptions, d);
        doc.descriptions.restored(&old);
        back.descriptions = Some(old);
    }
    if let Some(g) = s.groups {
        back.groups = Some(std::mem::replace(&mut doc.groups, g));
    }
    if let Some(g) = s.generated {
        back.generated = Some(std::mem::replace(&mut doc.generated, g));
        doc.generated.dirty = true;
    }
    if let Some((shared, was)) = s.back_out {
        let now = std::mem::replace(&mut *crate::back_out::lock(&shared), was);
        back.back_out = Some((shared, now));
    }
    doc.global_dirty = true;
    back
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IDCodes handed out stay used after an undo: a junction made again would else get the
    /// number of the one undone and write over its files (which a saved map may still name).
    #[test]
    fn undo_does_not_hand_out_an_idcode_again() {
        let mut doc = crate::selection::tests::flat_map(1);
        let mut h = History::default();
        h.begin("t");
        h.touch_tile(&doc, (0, 0));
        h.touch_global(&doc);
        let first = doc.new_id();
        h.commit();
        h.undo(&mut doc);
        assert!(doc.new_id() > first);
        h.redo(&mut doc);
        assert!(doc.new_id() > first + 1);
    }

    /// Steps past the memory allowed go from the oldest on; the last one stays however big it is.
    #[test]
    fn the_oldest_steps_go_when_they_hold_too_much() {
        let mut doc = crate::selection::tests::flat_map(1);
        let mut h = History::default();
        for v in 1..=5 {
            h.begin("e");
            h.touch_tile(&doc, (0, 0));
            let t = doc.tiles.get_mut(&(0, 0)).unwrap();
            t.terrain.heights[0] = v as f32;
            t.touch_terrain();
            h.commit();
        }
        h.trim_to(&doc, usize::MAX);
        assert_eq!(h.undo.len(), 5);
        let one = h.undo[0].bytes;
        assert!(one > doc.tiles[&(0, 0)].terrain.heights.len() * 4, "the ground at least");
        h.trim_to(&doc, one * 3 + one / 2);
        assert_eq!(h.undo.len(), 3);
        // (undone, a step counts on: it can be done again)
        h.undo(&mut doc);
        h.trim_to(&doc, one * 2 + one / 2);
        assert_eq!((h.undo.len(), h.redo.len()), (1, 1));
        h.redo(&mut doc);
        h.trim_to(&doc, 1);
        assert_eq!(h.undo.len(), 1);
        h.undo(&mut doc);
        assert_eq!(doc.tiles[&(0, 0)].terrain.heights[0], 4.0, "the last edit alone is taken back");
    }

    #[test]
    fn what_changed_is_told_once() {
        let mut doc = crate::selection::tests::flat_map(2);
        let mut h = History::default();
        h.begin("e");
        h.touch_tile(&doc, (1, 0));
        doc.tiles.get_mut(&(1, 0)).unwrap().terrain.heights[0] = 5.0;
        // (an edit still open is not told)
        assert!(h.take_changed(&doc).is_empty());
        h.commit();
        let c = h.take_changed(&doc);
        assert_eq!(c.tiles.iter().copied().collect::<Vec<_>>(), vec![(1, 0)]);
        assert!(!c.global && h.take_changed(&doc).is_empty());
        h.undo(&mut doc);
        assert_eq!(h.take_changed(&doc).tiles.len(), 1);
        h.push_snapshot("g", Snapshot { groups: Some(Vec::new()), ..Default::default() });
        assert!(h.take_changed(&doc).groups);
    }

    /// The back-out file of the window comes back with an undo, and again with a redo.
    #[test]
    fn the_back_out_file_is_undone() {
        use crate::back_out::{lock, BackOut, Shared};
        let mut doc = crate::selection::tests::flat_map(1);
        let shared = Shared::default();
        let mut h = History::default();
        let before = lock(&shared).clone();
        lock(&shared).turn(true);
        h.push_back_out("b", &shared, before);
        doc.global_dirty = false;
        h.undo(&mut doc);
        assert_eq!(*lock(&shared), BackOut::default());
        assert!(doc.global_dirty);
        h.redo(&mut doc);
        assert!(lock(&shared).on);
    }

    /// An edit that keeps every tile (it cannot tell beforehand which it will reach) holds and
    /// tells only those it changed, and undoing it leaves the others as they are: marked
    /// changed, they would all be written again on the next save, losing their light maps.
    #[test]
    fn tiles_kept_but_not_changed_are_left_alone() {
        let mut doc = crate::selection::tests::flat_map(3);
        doc.tiles.values_mut().for_each(|t| t.dirty = false);
        let revs = |doc: &Document, k: TileKey| (doc.tiles[&k].content_rev, doc.tiles[&k].terrain_rev, doc.tiles[&k].mask_rev);
        let before = revs(&doc, (0, 0));
        let mut h = History::default();
        h.begin("road");
        for k in doc.tiles.keys().copied().collect::<Vec<_>>() {
            h.touch_tile(&doc, k);
        }
        let t = doc.tiles.get_mut(&(1, 0)).unwrap();
        t.terrain.heights[0] = 5.0;
        t.touch_terrain();
        h.commit();
        assert_eq!(h.take_changed(&doc).tiles.into_iter().collect::<Vec<_>>(), vec![(1, 0)]);
        assert_eq!(h.undo[0].tiles.len(), 1, "the step holds only the tile it changed");
        h.undo(&mut doc);
        assert_eq!(doc.tiles[&(1, 0)].terrain.heights[0], 0.0);
        assert!(!doc.tiles[&(0, 0)].dirty && !doc.tiles[&(2, 0)].dirty, "the tiles not changed are not to be saved again");
        assert_eq!(revs(&doc, (0, 0)), before, "nor built again");
        h.redo(&mut doc);
        assert_eq!(doc.tiles[&(1, 0)].terrain.heights[0], 5.0);
    }

    #[test]
    fn steps_on_tiles_somebody_else_changed_are_forgotten() {
        let mut doc = crate::selection::tests::flat_map(2);
        let mut h = History::default();
        for k in [(0, 0), (1, 0), (0, 0)] {
            h.begin("e");
            h.touch_tile(&doc, k);
            doc.tiles.get_mut(&k).unwrap().terrain.heights[0] += 1.0;
            h.commit();
        }
        h.forget(&Changed { tiles: [(0, 0)].into(), ..Default::default() });
        // (the edit of tile 1, 0 alone stays)
        assert_eq!(h.steps().0.len(), 1);
        h.undo(&mut doc);
        assert_eq!(doc.tiles[&(1, 0)].terrain.heights[0], 0.0);
        assert_eq!(doc.tiles[&(0, 0)].terrain.heights[0], 2.0);
    }

    #[test]
    fn edits_merged_are_undone_at_once() {
        let mut doc = crate::selection::tests::flat_map(2);
        let mut h = History::default();
        let height = |doc: &Document, k: TileKey| doc.tiles[&k].terrain.heights[0];
        h.begin("before");
        h.touch_tile(&doc, (0, 0));
        doc.tiles.get_mut(&(0, 0)).unwrap().terrain.heights[0] = 1.0;
        h.commit();
        let mark = h.mark();
        for (k, v) in [((0, 0), 2.0), ((1, 0), 3.0), ((0, 0), 4.0)] {
            h.begin("part");
            h.touch_tile(&doc, k);
            doc.tiles.get_mut(&k).unwrap().terrain.heights[0] = v;
            h.commit();
        }
        h.merge_since(mark, "all");
        assert_eq!(h.steps().0.len(), 2);
        h.undo(&mut doc);
        // (each tile as it was before the first of them)
        assert_eq!((height(&doc, (0, 0)), height(&doc, (1, 0))), (1.0, 0.0));
        h.redo(&mut doc);
        assert_eq!((height(&doc, (0, 0)), height(&doc, (1, 0))), (4.0, 3.0));
        // a merge inside a merge: the outer one takes in only what came after its mark
        let outer = h.mark();
        for _ in 0..2 {
            let inner = h.mark();
            for v in [5.0, 6.0, 7.0] {
                h.begin("inner part");
                h.touch_tile(&doc, (0, 0));
                doc.tiles.get_mut(&(0, 0)).unwrap().terrain.heights[0] = v;
                h.commit();
            }
            h.merge_since(inner, "inner");
        }
        h.merge_since(outer, "outer");
        assert_eq!(h.steps().0, vec!["before", "all", "outer"]);
        h.undo(&mut doc);
        assert_eq!(height(&doc, (0, 0)), 4.0, "the outer step undone, the one before it kept");
    }
}
