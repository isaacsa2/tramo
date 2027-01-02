//! A map generated again without losing what was edited by hand since. Each generation leaves a
//! record beside the map (`<map>/Tramo/generated.bin`): the tiles as they were before it, and as
//! it made them. To generate again, the new plan is laid on the tiles as they were before, and
//! three states of the map are joined: as generated (`was`), as it is now, and the new one
//! (`fresh`). What the user changed stays theirs, field by field; what they took away stays away;
//! what they added is kept; the rest follows the new plan.
//!
//! The way of going about it (keep what was generated, tell a thing again by its place and kind,
//! carry the difference of the ground over) is that of Feditor by FelixAyram
//! (https://github.com/FelixAyram/Feditor-OMSI-2); the code is Tramo's own.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::DVec2;
use omsi_map::{MapObject, MapSpline, SplineAttachment, Tile};
use serde::{Deserialize, Serialize};

use super::{Options, Plan, Report};
use crate::assets::Assets;
use crate::collab::codec;
use crate::doc::{next_rev, tile_origin, Document, TileDoc, TileKey};
use crate::editor::Editor;
use crate::i18n::tr;

type Tiles = BTreeMap<TileKey, TileDoc>;

const MAGIC: &[u8; 4] = b"TGR1";
/// The record's file in the map's own Tramo folder.
const FILE: &str = "generated.bin";

/// What a record says of itself.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Head {
    /// The IDCode the map handed out next right after: a map that hands out a lower one is
    /// older than its record (put back from a backup), and the record is not about it.
    pub next_id: i64,
    /// Seconds since 1970.
    pub time: u64,
    /// How it was made, so the same is ticked the next time.
    pub opt: Options,
    /// The ground layers the tiles' painting is counted in.
    layers: Vec<String>,
    tiles: Vec<TileKey>,
}

/// What the generator made of a map, packed as its file has it.
#[derive(Debug)]
pub struct Record {
    pub head: Head,
    bytes: Vec<u8>,
}

/// The record a map has, and whether its file is still to be written.
#[derive(Debug, Clone, Default)]
pub struct Generated {
    pub record: Option<Arc<Record>>,
    pub dirty: bool,
}

impl Generated {
    pub fn load(map_dir: &Path) -> Generated {
        let record = std::fs::read(file(map_dir)).ok().and_then(|b| {
            let r = Record::parse(b);
            if r.is_none() {
                log::warn!("{}: not a record of a generated map", file(map_dir).display());
            }
            r
        });
        Generated { record: record.map(Arc::new), dirty: false }
    }

    /// What saving it writes or takes away.
    pub fn plan(&self, map_dir: &Path) -> Option<crate::doc::safe::Op> {
        use crate::doc::safe::Op;
        let at = file(map_dir);
        self.dirty.then(|| match &self.record {
            Some(r) => Op::Write(at, r.bytes.clone()),
            None => Op::Remove(at),
        })
    }

    /// The same record (nothing new since it was copied).
    pub fn same(&self, o: &Generated) -> bool {
        match (&self.record, &o.record) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

/// Where a map's record is kept.
pub fn file(map_dir: &Path) -> PathBuf {
    map_dir.join(crate::own::FOLDER).join(FILE)
}

/// The record the map can be generated again from.
pub fn record_of(doc: &Document) -> Option<&Arc<Record>> {
    doc.generated.record.as_ref().filter(|r| doc.global.next_id_code >= r.head.next_id)
}

/// The two states of a tile a record has.
struct Kept {
    before: TileDoc,
    after: TileDoc,
}

impl Record {
    fn parse(bytes: Vec<u8>) -> Option<Record> {
        let mut r = flate2::read::DeflateDecoder::new(bytes.strip_prefix(MAGIC.as_slice())?);
        let head = serde_json::from_slice(&section(&mut r)?).ok()?;
        Some(Record { head, bytes })
    }

    fn pack(head: Head, tiles: &BTreeMap<TileKey, Kept>) -> std::io::Result<Record> {
        let mut z = flate2::write::DeflateEncoder::new(MAGIC.to_vec(), flate2::Compression::fast());
        let mut put = |b: &[u8]| {
            z.write_all(&(b.len() as u32).to_le_bytes())?;
            z.write_all(b)
        };
        put(&serde_json::to_vec(&head)?)?;
        for t in tiles.values() {
            put(&codec::tile_bytes(&t.before))?;
            put(&codec::tile_bytes(&t.after))?;
        }
        Ok(Record { head, bytes: z.finish()? })
    }

    /// The tiles of it, their painting counted in `layers`; None when it does not read.
    fn unpack(&self, doc: &Document) -> Option<BTreeMap<TileKey, Kept>> {
        let mut r = flate2::read::DeflateDecoder::new(self.bytes.strip_prefix(MAGIC.as_slice())?);
        section(&mut r)?;
        let names = layers(doc);
        let mut out = BTreeMap::new();
        for k in &self.head.tiles {
            let mut one = || {
                let mut t = codec::tile_from(&section(&mut r)?, Vec::new())?;
                t.masks = relayered(std::mem::take(&mut t.masks), &self.head.layers, &names, doc);
                Some(t)
            };
            let kept = Kept { before: one()?, after: one()? };
            out.insert(*k, kept);
        }
        Some(out)
    }
}

fn section(r: &mut impl Read) -> Option<Vec<u8>> {
    let mut n = [0; 4];
    r.read_exact(&mut n).ok()?;
    let n = u32::from_le_bytes(n) as u64;
    let mut out = Vec::new();
    // (read as far as there is something: a broken length does not ask for its room)
    r.take(n).read_to_end(&mut out).ok()?;
    (out.len() as u64 == n).then_some(out)
}

/// The ground layers by name (one there twice told apart by its count).
fn layers(doc: &Document) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    doc.global
        .ground_textures
        .iter()
        .map(|g| {
            let t = g.texture.to_lowercase();
            let n = seen.entry(t.clone()).or_default();
            *n += 1;
            format!("{t}#{n}")
        })
        .collect()
}

/// A tile's masks counted in the layers `old`, for the layers the map has now.
fn relayered(mut masks: Vec<Option<Vec<u8>>>, old: &[String], names: &[String], doc: &Document) -> Vec<Option<Vec<u8>>> {
    masks.resize(old.len(), None);
    names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let m = masks[old.iter().position(|o| o == n)?].take()?;
            let (from, want) = ((m.len() as f64).sqrt().round() as usize, crate::doc::mask_size(&doc.global.ground_textures[i]));
            Some(if from == want { m } else { crate::doc::resample_mask(&m, from, want) })
        })
        .collect()
}

/// What became of the map's things when it was generated again.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Counts {
    /// Of the user's: put there by them, changed by them, taken away by them.
    pub yours: usize,
    pub changed: usize,
    pub taken_away: usize,
    /// Changed by the user, or used by something of theirs, and no longer in the plan: kept.
    pub kept_over: usize,
    /// Of the generator's: new, made anew, no longer there.
    pub added: usize,
    pub renewed: usize,
    pub gone: usize,
    /// New, but where something of the user's is (or was taken away by them): left out.
    pub left_out: usize,
}

impl Counts {
    pub fn text(&self) -> String {
        [
            (tr("yours kept:"), self.yours),
            (tr("changed by you, kept:"), self.changed),
            (tr("removed by you, still gone:"), self.taken_away),
            (tr("kept though no longer in the plan:"), self.kept_over),
            (tr("new:"), self.added),
            (tr("made anew:"), self.renewed),
            (tr("no longer there:"), self.gone),
            (tr("left out in favour of yours:"), self.left_out),
        ]
        .iter()
        .filter(|x| x.1 > 0)
        .map(|(l, n)| format!("{l} {n}"))
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

/// How a plan is put on a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum How {
    /// In place of what the generator made before, keeping what is the user's. (A map with no
    /// record of a generation, and new land: laid onto what is there.)
    #[default]
    Again,
    /// Onto everything there is.
    OnTop,
}

/// Lay a plan on the editor's map with `lay` (and what an edit is followed by: the road types'
/// traffic rules), as `how` says, and keep the record of it. One undo step.
pub fn generate(ed: &mut Editor, assets: &mut Assets, plan: &Plan, opt: &Options, how: How, lay: &mut dyn FnMut(&mut Editor, &mut Assets) -> Report) -> (Report, Option<Counts>) {
    let Some(doc) = ed.doc.as_ref() else { return (Report::default(), None) };
    let record = record_of(doc).cloned();
    let kept = record.as_ref().and_then(|r| {
        let k = r.unpack(doc);
        if k.is_none() {
            log::warn!("the record of the last generation does not read: generated onto what is there");
        }
        k
    });
    match kept {
        Some(kept) if how == How::Again && plan.only.is_none() => {
            let (rep, counts) = again(ed, assets, kept, opt, lay);
            (rep, Some(counts))
        }
        kept => (on_top(ed, assets, kept.unwrap_or_default(), plan, opt, lay), None),
    }
}

/// Put the record of `kept` in the map, as part of the edit made since `mark`.
fn keep(ed: &mut Editor, mark: u64, kept: BTreeMap<TileKey, Kept>, opt: &Options, label: &str) {
    let Some(doc) = ed.doc.as_mut() else { return };
    let head = Head {
        next_id: doc.global.next_id_code,
        time: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        opt: opt.clone(),
        layers: layers(doc),
        tiles: kept.keys().copied().collect(),
    };
    ed.history.begin(label);
    ed.history.touch_generated(doc);
    let record = Record::pack(head, &kept).map_err(|e| log::warn!("record of the generation: {e}")).ok();
    doc.generated = Generated { record: record.map(Arc::new), dirty: true };
    ed.history.commit();
    ed.history.merge_since(mark, label);
}

fn on_top(ed: &mut Editor, assets: &mut Assets, mut kept: BTreeMap<TileKey, Kept>, plan: &Plan, opt: &Options, lay: &mut dyn FnMut(&mut Editor, &mut Assets) -> Report) -> Report {
    let was: Tiles = ed.doc.as_ref().map(|d| d.tiles.clone()).unwrap_or_default();
    let mark = ed.history.mark();
    let rep = lay(ed, assets);
    let Some(doc) = ed.doc.as_mut() else { return rep };
    doc.sync_mask_slots();
    // (the layers this one added count for the older tiles too)
    let n = doc.global.ground_textures.len();
    let was: Tiles = was.into_iter().map(|(k, mut t)| (k, { t.masks.resize(n, None); read_back(&t) })).collect();
    let now: Tiles = doc.tiles.iter().map(|(k, t)| (*k, read_back(t))).collect();
    let mut after: Tiles = kept.iter_mut().map(|(k, t)| {
        t.before.masks.resize(n, None);
        t.after.masks.resize(n, None);
        (*k, std::mem::replace(&mut t.after, TileDoc::new_flat(0.0)))
    }).collect();
    kept.retain(|k, _| now.contains_key(k));
    after.retain(|k, _| now.contains_key(k));
    // what this one did, done to what the ones before had made
    let (base, fresh): (Tiles, Tiles) = (after.keys().filter_map(|k| Some((*k, was.get(k)?.clone()))).collect(), after.keys().map(|k| (*k, now[k].clone())).collect());
    let (joined, _) = join(&base, &after, &fresh, &Around { exact: true, ..Default::default() });
    for (k, t) in joined {
        if let Some(e) = kept.get_mut(&k) {
            e.after = t;
        }
    }
    for (k, t) in now {
        let Some(old) = was.get(&k).filter(|_| !kept.contains_key(&k)) else { continue };
        // (new land only: a tile not of it counts when a road of the new one joined its own)
        if plan.lays(k) || !same_tile(old, &t) {
            kept.insert(k, Kept { before: old.clone(), after: t });
        }
    }
    let label = if plan.only.is_some() { tr("New land generated") } else { tr("Map generator") };
    keep(ed, mark, kept, opt, label);
    rep
}

fn again(ed: &mut Editor, assets: &mut Assets, mut kept: BTreeMap<TileKey, Kept>, opt: &Options, lay: &mut dyn FnMut(&mut Editor, &mut Assets) -> Report) -> (Report, Counts) {
    ed.select(None);
    let mark = ed.history.mark();
    let Some(doc) = ed.doc.as_mut() else { return Default::default() };
    // (IDCodes given out from here on are none of those the record or the map has)
    let highest = kept.values().flat_map(|t| ids(&t.before.tile).chain(ids(&t.after.tile))).max().unwrap_or(0);
    doc.global.next_id_code = doc.global.next_id_code.max(highest + 1);
    doc.new_id();
    ed.history.begin(tr("Map generator"));
    ed.history.touch_global(doc);
    for k in doc.tiles.keys().copied().collect::<Vec<_>>() {
        ed.history.touch_tile(doc, k);
    }
    kept.retain(|k, _| doc.tiles.contains_key(k));
    // 1. the map as it was before the generator: the tiles of the record as they were, any other
    // as it is now (without what the user brought there from one of those)
    let recorded: HashSet<i64> = kept.values().flat_map(|t| ids(&t.before.tile).chain(ids(&t.after.tile))).collect();
    let now = std::mem::take(&mut doc.tiles);
    let mut base = Tiles::new();
    for (k, t) in &now {
        let mut b = match kept.get(k) {
            Some(e) => TileDoc { chrono: t.chrono.clone(), unread: t.unread.clone(), ..e.before.clone() },
            None => {
                let mut b = t.clone();
                strip(&mut b.tile, &recorded);
                b
            }
        };
        (b.terrain_rev, b.mask_rev, b.content_rev, b.dirty) = (next_rev(), next_rev(), next_rev(), true);
        base.insert(*k, b);
    }
    doc.tiles = base.clone();
    doc.sync_mask_slots();
    ed.history.commit();
    // 2. the new plan on it
    let rep = lay(ed, assets);
    let Some(doc) = ed.doc.as_mut() else { return (rep, Counts::default()) };
    doc.sync_mask_slots();
    let n = doc.global.ground_textures.len();
    let fit = |t: &TileDoc| {
        let mut t = t.clone();
        t.masks.resize(n, None);
        read_back(&t)
    };
    // 3. the three states joined, the new one's things under the IDCodes of those they stand for
    let mut fresh: Tiles = doc.tiles.iter().map(|(k, t)| (*k, read_back(t))).collect();
    let was: Tiles = now.keys().map(|k| (*k, kept.get(k).map_or_else(|| fit(&base[k]), |e| fit(&e.after)))).collect();
    let before: HashSet<i64> = base.values().flat_map(|t| ids(&t.tile)).collect();
    let same = pair(&was, &fresh, &before);
    for t in fresh.values_mut() {
        crate::vcs::merge::renumber(&mut t.tile, &same);
    }
    let mine: Tiles = now.iter().map(|(k, t)| (*k, fit(t))).collect();
    let around = Around::of(doc, assets, &before, [&was, &mine, &fresh]);
    let (joined, counts) = join(&was, &mine, &fresh, &around);
    ed.history.begin(tr("Map generator"));
    for (k, mut t) in now {
        let Some(j) = joined.get(&k) else { continue };
        ed.history.touch_tile(doc, k);
        // (a tile that comes out as it was keeps what else is known of it: its light map)
        if same_tile(&mine[&k], j) {
            t.masks.resize(n, None);
            doc.tiles.insert(k, t);
            continue;
        }
        let mut j = j.clone();
        (j.chrono, j.unread) = (t.chrono, t.unread);
        (j.tile.path, j.tile.terrain_from, j.tile.water_from) = (t.tile.path, t.tile.terrain_from, t.tile.water_from);
        doc.tiles.insert(k, j);
    }
    doc.global_dirty = true;
    ed.history.commit();
    // (what was built is dealt with: the pieces put back under their old IDCodes are not new)
    ed.history.take_built();
    // 4. the record: the same start, what the generator makes now
    for (k, f) in fresh {
        match kept.get_mut(&k) {
            Some(e) => {
                e.before.masks.resize(n, None);
                e.after = f;
            }
            None => {
                let b = fit(&base[&k]);
                if !same_tile(&b, &f) {
                    kept.insert(k, Kept { before: b, after: f });
                }
            }
        }
    }
    log::info!("generated again: {counts:?}");
    keep(ed, mark, kept, opt, tr("Map generated again"));
    (rep, counts)
}

/// A tile as its files read back: the numbers as the text has them, as the record's are.
fn read_back(t: &TileDoc) -> TileDoc {
    codec::tile_from(&codec::tile_bytes(t), t.chrono.clone()).unwrap_or_else(|| t.clone())
}

fn ids(t: &Tile) -> impl Iterator<Item = i64> + '_ {
    t.objects.iter().chain(&t.attach_objects).map(|o| o.id).chain(t.splines.iter().map(|s| s.id)).chain(t.spline_attachments.iter().map(|a| a.id))
}

/// Take the things with these IDCodes out of a tile.
fn strip(t: &mut Tile, gone: &HashSet<i64>) {
    if !ids(t).any(|i| gone.contains(&i)) {
        return;
    }
    let mut rows = rows(t);
    rows.retain(|r| !gone.contains(&r.a.id) && r.on.as_ref().map_or(true, |on| !gone.contains(on)));
    t.objects.retain(|o| !gone.contains(&o.id));
    t.attach_objects.retain(|o| !gone.contains(&o.id));
    t.splines.retain(|s| !gone.contains(&s.id));
    put_rows(t, rows);
}

/// A row of objects with the spline it stands on by IDCode.
#[derive(Clone, PartialEq, Debug)]
struct Row {
    a: SplineAttachment,
    on: Result<i64, i32>,
}

impl Row {
    fn same(&self, o: &Row) -> bool {
        let of = |a: &SplineAttachment| [a.offset[0], a.offset[1], a.offset[2], a.rot[0], a.rot[1], a.rot[2], a.interval, a.range];
        let bare = |a: &SplineAttachment| SplineAttachment { offset: [0.0; 3], rot: [0.0; 3], interval: 0.0, range: 0.0, ..a.clone() };
        self.on == o.on && of(&self.a).iter().zip(of(&o.a)).all(|(a, b)| near(*a, b)) && bare(&self.a) == bare(&o.a)
    }
}

fn rows(t: &Tile) -> Vec<Row> {
    t.spline_attachments
        .iter()
        .map(|a| Row {
            a: SplineAttachment { spline_index: 0, ..a.clone() },
            on: usize::try_from(a.spline_index).ok().and_then(|i| t.splines.get(i)).map(|s| s.id).ok_or(a.spline_index),
        })
        .collect()
}

/// Put rows on a tile's splines (one whose spline is not there is left out).
fn put_rows(t: &mut Tile, rows: Vec<Row>) {
    let at: HashMap<i64, i32> = t.splines.iter().enumerate().map(|(i, s)| (s.id, i as i32)).collect();
    t.spline_attachments = rows
        .into_iter()
        .filter_map(|r| {
            let spline_index = match r.on {
                Ok(id) => *at.get(&id)?,
                Err(i) => i,
            };
            Some(SplineAttachment { spline_index, ..r.a })
        })
        .collect();
}

fn same_tile(a: &TileDoc, b: &TileDoc) -> bool {
    a.tile.objects == b.tile.objects && a.tile.attach_objects == b.tile.attach_objects && a.tile.splines == b.tile.splines && a.tile.spline_attachments == b.tile.spline_attachments && a.terrain == b.terrain && a.water == b.water && clear(&a.masks) == clear(&b.masks)
}

/// Masks with a layer nothing is painted on as none.
fn clear(m: &[Option<Vec<u8>>]) -> Vec<Option<&Vec<u8>>> {
    m.iter().map(|m| m.as_ref().filter(|m| m.iter().any(|&a| a > 0))).collect()
}

/// Numbers of a place that count as the same (metres, degrees): less than a hand moves a thing.
const NEAR: f64 = 0.002;
const TURN: f64 = 0.02;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= NEAR
}

fn turned(a: f64, b: f64) -> f64 {
    crate::roads::signed_deg(a - b).abs()
}

/// An object, the tile it is on, and whether it hangs on another (`attach_objects`).
#[derive(Clone, Debug)]
struct Obj {
    k: TileKey,
    hung: bool,
    o: MapObject,
}

impl Obj {
    fn at(&self) -> DVec2 {
        tile_origin(self.k) + DVec2::new(self.o.pos[0], self.o.pos[1])
    }

    fn same_place(&self, o: &Obj) -> bool {
        self.hung == o.hung && (if self.hung { self.k == o.k && near(self.o.pos[0], o.o.pos[0]) && near(self.o.pos[1], o.o.pos[1]) } else { self.at().distance(o.at()) <= NEAR * 1.5 }) && near(self.o.pos[2], o.o.pos[2]) && (0..3).all(|i| turned(self.o.rot[i], o.o.rot[i]) <= TURN)
    }

    fn same_file(&self, o: &Obj) -> bool {
        self.o.file.eq_ignore_ascii_case(&o.o.file)
    }

    /// Everything but the place and the file.
    fn same_rest(&self, o: &Obj) -> bool {
        let bare = |o: &MapObject| MapObject { file: String::new(), pos: [0.0; 3], rot: [0.0; 3], ..o.clone() };
        bare(&self.o) == bare(&o.o)
    }

    fn same(&self, o: &Obj) -> bool {
        self.same_place(o) && self.same_file(o) && self.same_rest(o)
    }

    /// The new one with what the user changed of the old one.
    fn joined(was: &Obj, now: &Obj, fresh: &Obj) -> Obj {
        let mut out = if now.same_place(was) { fresh.clone() } else { now.clone() };
        let rest = if now.same_rest(was) { fresh } else { now };
        let file = if now.same_file(was) { fresh } else { now };
        let place = (out.o.pos, out.o.rot);
        out.o = MapObject { file: file.o.file.clone(), pos: place.0, rot: place.1, ..rest.o.clone() };
        out
    }
}

#[derive(Clone, Debug)]
struct Road {
    k: TileKey,
    s: MapSpline,
}

impl Road {
    fn curve(&self) -> omsi_geometry::SplineCurve {
        omsi_geometry::SplineCurve::from_map(&self.s, tile_origin(self.k))
    }

    fn at(&self) -> DVec2 {
        tile_origin(self.k) + DVec2::new(self.s.pos[0], self.s.pos[1])
    }

    fn same_shape(&self, o: &Road) -> bool {
        let of = |s: &MapSpline| [s.pos[2], s.length, s.radius, s.grad_start, s.grad_end, s.cant_start, s.cant_end, s.skew_start, s.skew_end];
        self.at().distance(o.at()) <= NEAR * 1.5
            && turned(self.s.heading, o.s.heading) <= TURN
            && of(&self.s).iter().zip(of(&o.s)).all(|(a, b)| near(*a, b))
            && match (self.s.delta_h, o.s.delta_h) {
                (Some(a), Some(b)) => near(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && self.s.mirror == o.s.mirror
    }

    fn same_file(&self, o: &Road) -> bool {
        self.s.file.eq_ignore_ascii_case(&o.s.file)
    }

    /// Its rules and settings (not its links, nor where its texture starts: those follow the
    /// pieces beside it).
    fn same_rest(&self, o: &Road) -> bool {
        self.s.rules == o.s.rules && self.s.is_h == o.s.is_h && self.s.terrain_align == o.s.terrain_align && self.s.terrain_align_flag == o.s.terrain_align_flag
    }

    fn same(&self, o: &Road) -> bool {
        self.same_shape(o) && self.same_file(o) && self.same_rest(o)
    }

    fn joined(was: &Road, now: &Road, fresh: &Road) -> Road {
        let mut out = if now.same_shape(was) { fresh.clone() } else { now.clone() };
        let chain = (out.s.tex_offset, out.s.map_chain_offset);
        out.s.file = if now.same_file(was) { &fresh.s.file } else { &now.s.file }.clone();
        let rest = if now.same_rest(was) { &fresh.s } else { &now.s };
        (out.s.rules, out.s.is_h, out.s.terrain_align, out.s.terrain_align_flag) = (rest.rules.clone(), rest.is_h, rest.terrain_align, rest.terrain_align_flag);
        out.s.prev_id = if now.s.prev_id == was.s.prev_id { fresh.s.prev_id } else { now.s.prev_id };
        out.s.next_id = if now.s.next_id == was.s.next_id { fresh.s.next_id } else { now.s.next_id };
        (out.s.tex_offset, out.s.map_chain_offset) = chain;
        out
    }
}

/// What sort of thing a file is: the same thing made another time goes by another name (a
/// junction's is that of its shape, a street type's that of its cross-section, a tree's says how
/// large it is).
fn kind(file: &str) -> String {
    let low = file.replace('/', "\\").to_lowercase();
    let stem = low.rsplit('\\').next().unwrap_or("").split('.').next().unwrap_or("").to_string();
    let letters = |s: &str| s.chars().filter(|c| c.is_alphabetic()).collect::<String>();
    match crate::own::made(&low) {
        Some(_) if stem.starts_with("cj_") => "junction".into(),
        Some(_) if stem.starts_with("rn_end_") => "dead end".into(),
        Some(_) if stem.starts_with("rn_") => "street".into(),
        Some(m) => match m.split('\\').collect::<Vec<_>>()[..] {
            ["props", what, ..] => format!("made {}", letters(what)),
            ["buildings", ..] => "building".into(),
            _ => letters(&stem),
        },
        None => letters(&stem),
    }
}

fn objects(t: &Tiles) -> impl Iterator<Item = Obj> + '_ {
    t.iter().flat_map(|(k, t)| t.tile.objects.iter().map(|o| Obj { k: *k, hung: false, o: o.clone() }).chain(t.tile.attach_objects.iter().map(|o| Obj { k: *k, hung: true, o: o.clone() })))
}

fn roads(t: &Tiles) -> impl Iterator<Item = Road> + '_ {
    t.iter().flat_map(|(k, t)| t.tile.splines.iter().filter(|s| !s.deleted).map(|s| Road { k: *k, s: s.clone() }))
}

fn cell(p: DVec2, size: f64) -> (i64, i64) {
    ((p.x / size).floor() as i64, (p.y / size).floor() as i64)
}

/// How far apart two of a sort may be and be the same one (metres).
fn reach(kind: &str) -> f64 {
    match kind {
        // (its middle goes with its arms)
        "junction" => 6.0,
        _ => 1.0,
    }
}

/// Which old thing each new one stands for (new IDCode, old one): the one of its sort at its
/// place, the nearest first, each once. `before`: what was there without the generator.
fn pair(was: &Tiles, fresh: &Tiles, before: &HashSet<i64>) -> BTreeMap<i64, i64> {
    let mut found: Vec<(f64, i64, i64)> = Vec::new();
    // objects
    let old: Vec<(Obj, String)> = objects(was).filter(|o| !o.hung && !before.contains(&o.o.id)).map(|o| { let k = kind(&o.o.file); (o, k) }).collect();
    const C: f64 = 6.0;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, o) in old.iter().enumerate() {
        grid.entry(cell(o.0.at(), C)).or_default().push(i);
    }
    for f in objects(fresh).filter(|o| !o.hung && !before.contains(&o.o.id)) {
        let (fk, c) = (kind(&f.o.file), cell(f.at(), C));
        for i in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y))).filter_map(|c| grid.get(&c)).flatten() {
            let (o, ok) = &old[*i];
            let d = f.at().distance(o.at());
            let sort = fk == *ok;
            // (anything else at one place: another model of the house, a bench for a bin)
            let made = |k: &str| k == "junction" || k == "dead end" || k.starts_with("made ");
            if d > reach(&fk).min(reach(ok)).max(if sort { reach(&fk) } else { 0.0 }) || (!sort && (d > 0.5 || made(&fk) || made(ok))) {
                continue;
            }
            // (several on one post: by their height, their way, and what they say)
            let up = (f.o.pos[2] - o.o.pos[2]).abs();
            let turn = turned(f.o.rot[0], o.o.rot[0]) / 180.0;
            let said = f.o.extra.first() != o.o.extra.first();
            found.push((d + up.min(2.0) * 0.5 + turn + if said { 2.0 } else { 0.0 } + if f.same_file(o) { 0.0 } else { 0.1 } + if sort { 0.0 } else { 10.0 }, f.o.id, o.o.id));
        }
    }
    // splines, by their start, way and length
    let old: Vec<Road> = roads(was).filter(|s| !before.contains(&s.s.id)).collect();
    grid.clear();
    for (i, o) in old.iter().enumerate() {
        grid.entry(cell(o.at(), C)).or_default().push(i);
    }
    for f in roads(fresh).filter(|s| !before.contains(&s.s.id)) {
        let (fk, c) = (kind(&f.s.file), cell(f.at(), C));
        for i in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y))).filter_map(|c| grid.get(&c)).flatten() {
            let o = &old[*i];
            let (d, turn, len) = (f.at().distance(o.at()), turned(f.s.heading, o.s.heading), (f.s.length - o.s.length).abs());
            if d < 0.6 && turn < 3.0 && len < 2.0 && (f.s.pos[2] - o.s.pos[2]).abs() < 3.0 {
                found.push((d + turn * 0.1 + len * 0.1 + if fk == kind(&o.s.file) { 0.0 } else { 10.0 }, f.s.id, o.s.id));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let (mut out, mut taken) = (BTreeMap::new(), HashSet::new());
    for (_, f, o) in found {
        if !out.contains_key(&f) && !taken.contains(&o) {
            out.insert(f, o);
            taken.insert(o);
        }
    }
    // rows of objects, by the road they stand on
    let on = |r: &Row| r.on.ok().map(|on| (*out.get(&on).unwrap_or(&on), r.a.file.to_lowercase()));
    let mut old: Vec<Row> = was.values().flat_map(|t| rows(&t.tile)).filter(|r| !before.contains(&r.a.id)).collect();
    let mut more = BTreeMap::new();
    for f in fresh.values().flat_map(|t| rows(&t.tile)).filter(|r| !before.contains(&r.a.id)) {
        let place = on(&f);
        let at = old.iter().position(|o| o.on.ok().map(|id| (id, o.a.file.to_lowercase())) == place && place.is_some() && (0..3).all(|i| (o.a.offset[i] - f.a.offset[i]).abs() < 1.0));
        if let Some(i) = at {
            more.insert(f.a.id, old.swap_remove(i).a.id);
        }
    }
    out.extend(more);
    out
}

/// What the joining has to know of the rest of the map.
#[derive(Default)]
struct Around {
    /// The record itself brought up to date: everything new is taken, wherever it lies.
    exact: bool,
    /// IDCodes something else names: the timetable's stops, the start points.
    used: HashSet<i64>,
    /// What stood on the map before the generator.
    before: HashSet<i64>,
    /// The spline files traffic or people go on.
    ways: HashSet<String>,
    /// The ground large objects cover, in their own frame (by file).
    large: HashMap<String, (DVec2, DVec2)>,
}

/// From this size on (metres, both ways) an object covers its ground.
const LARGE: f64 = 4.0;

impl Around {
    fn of(doc: &Document, assets: &mut Assets, before: &HashSet<i64>, tiles: [&Tiles; 3]) -> Around {
        let mut used: HashSet<i64> = doc.timetable.trips.iter().flat_map(|t| t.stations.iter().copied()).collect();
        used.extend(doc.global.entry_points.iter().map(|e| e.object_id));
        let [was, mine, fresh] = tiles;
        let old: HashSet<i64> = was.values().flat_map(|t| ids(&t.tile)).collect();
        // (only where the user has something of their own there is something to look out for)
        let own = |id: i64| !old.contains(&id) && !before.contains(&id);
        let files: BTreeSet<String> = roads(was).chain(roads(mine)).chain(roads(fresh)).map(|s| s.s.file.to_lowercase()).collect();
        let ways = files.into_iter().filter(|f| kind(f) == "street" || has_paths(assets, f)).collect();
        let mut models: BTreeSet<String> = objects(mine).filter(|o| !o.hung && own(o.o.id)).map(|o| o.o.file.to_lowercase()).collect();
        let mut large = HashMap::new();
        if !models.is_empty() {
            models.extend(objects(fresh).filter(|o| own(o.o.id)).map(|o| o.o.file.to_lowercase()));
            for f in models {
                let Some(m) = assets.object_wait(&f, 5_000).filter(|m| !m.is_tree) else { continue };
                let (lo, hi) = (DVec2::new(m.lo.x as f64, m.lo.y as f64), DVec2::new(m.hi.x as f64, m.hi.y as f64));
                if (hi - lo).min_element() >= LARGE {
                    large.insert(f, (lo, hi));
                }
            }
        }
        Around { exact: false, used, before: before.clone(), ways, large }
    }

    fn way(&self, file: &str) -> bool {
        self.ways.contains(&file.to_lowercase())
    }

    /// The object's ground: its middle, and whether a point is on it.
    fn ground(&self, o: &Obj) -> Option<(DVec2, impl Fn(DVec2) -> bool + use<>)> {
        let (lo, hi) = *self.large.get(&o.o.file.to_lowercase())?;
        let (at, along) = (o.at(), crate::roads::dir(o.o.rot[0]));
        let right = DVec2::new(along.y, -along.x);
        let c = (lo + hi) * 0.5;
        Some((at + right * c.x + along * c.y, move |p: DVec2| {
            let q = DVec2::new((p - at).dot(right), (p - at).dot(along));
            q.cmpge(lo).all() && q.cmple(hi).all()
        }))
    }
}

/// A spline with lanes or footways on it (its model waited for).
fn has_paths(assets: &mut Assets, rel: &str) -> bool {
    let start = std::time::Instant::now();
    loop {
        if let Some(m) = assets.spline(rel) {
            return !m.def.paths.is_empty();
        }
        if assets.pending == 0 || start.elapsed() > std::time::Duration::from_secs(5) {
            return false;
        }
        assets.poll();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Where roads lie that new ones have to leave alone.
#[derive(Default)]
struct Lying {
    grid: HashMap<(i64, i64), Vec<(DVec2, f64, f64, bool, String)>>,
}

impl Lying {
    const STEP: f64 = 2.0;

    fn points(r: &Road) -> impl Iterator<Item = (DVec2, f64, f64)> + use<> {
        let (c, len) = (r.curve(), r.s.length);
        let n = (len / Self::STEP).ceil().max(1.0) as usize;
        (0..n).map(move |i| {
            let s = len * (i as f64 + 0.5) / n as f64;
            let p = c.point_at(s);
            (p.truncate(), p.z, c.heading_at(s))
        })
    }

    fn add(&mut self, r: &Road, way: bool) {
        let k = kind(&r.s.file);
        for (p, z, h) in Self::points(r) {
            self.grid.entry(cell(p, Self::STEP)).or_default().push((p, z, h, way, k.clone()));
        }
    }

    /// At least half of it lies along one of them.
    fn under(&self, r: &Road, way: bool) -> bool {
        if self.grid.is_empty() {
            return false;
        }
        let k = kind(&r.s.file);
        let (mut on, mut n) = (0, 0);
        for (p, z, h) in Self::points(r) {
            let c = cell(p, Self::STEP);
            n += 1;
            on += (-1..=1)
                .flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y)))
                .filter_map(|c| self.grid.get(&c))
                .flatten()
                .any(|(q, qz, qh, qway, qk)| q.distance(p) < Self::STEP && (qz - z).abs() < 3.0 && { let t = turned(*qh, h); t.min(180.0 - t) < 20.0 } && ((way && *qway) || *qk == k)) as usize;
        }
        on * 2 >= n
    }
}

/// The map as generated, as it is now, and as generated anew, joined: things by their IDCode, the
/// ground and the painting point by point.
fn join(was: &Tiles, now: &Tiles, fresh: &Tiles, around: &Around) -> (Tiles, Counts) {
    let mut n = Counts::default();
    let by = |t: &Tiles| -> (HashMap<i64, Obj>, HashMap<i64, Road>) { (objects(t).map(|o| (o.o.id, o)).collect(), roads(t).map(|s| (s.s.id, s)).collect()) };
    let ((wo, wr), (no, nr), (fo, fr)) = (by(was), by(now), by(fresh));
    // what the user's own things hold on to: they are not to go with the plan
    let own = |id: &i64| !wo.contains_key(id) && !wr.contains_key(id);
    let mut used = around.used.clone();
    for o in no.values() {
        let touched = own(&o.o.id) || wo.get(&o.o.id).is_some_and(|w| !w.same(o));
        if touched {
            used.extend(o.o.parent_id.iter().chain(&o.o.var_parent));
        }
    }
    let was_rows: HashMap<i64, Row> = was.values().flat_map(|t| rows(&t.tile)).map(|r| (r.a.id, r)).collect();
    let now_rows: Vec<(TileKey, Row)> = now.iter().flat_map(|(k, t)| rows(&t.tile).into_iter().map(|r| (*k, r))).collect();
    for (_, r) in now_rows.iter().filter(|(_, r)| !was_rows.get(&r.a.id).is_some_and(|w| w.same(r))) {
        used.extend(r.on.iter().chain(&r.a.var_parent));
    }

    // roads
    let mut lying = Lying::default();
    let mut out_roads: Vec<Road> = Vec::new();
    for s in roads(now) {
        let id = s.s.id;
        match (wr.get(&id), fr.get(&id)) {
            (None, _) => {
                n.yours += 1;
                if around.way(&s.s.file) {
                    lying.add(&s, true);
                }
                out_roads.push(s);
            }
            (Some(w), Some(f)) => {
                let j = Road::joined(w, &s, f);
                if !s.same(w) {
                    n.changed += 1;
                    if !s.same_shape(w) {
                        // (the new plan is not to lay a second one where it was, nor where it is)
                        lying.add(w, around.way(&w.s.file));
                        lying.add(&s, around.way(&s.s.file));
                    }
                } else if !f.same(w) {
                    n.renewed += 1;
                }
                out_roads.push(j);
            }
            (Some(w), None) if !s.same(w) || used.contains(&id) || around.before.contains(&id) => {
                n.kept_over += 1;
                lying.add(w, around.way(&w.s.file));
                lying.add(&s, around.way(&s.s.file));
                out_roads.push(s);
            }
            (Some(_), None) => n.gone += 1,
        }
    }
    for w in roads(was).filter(|w| !nr.contains_key(&w.s.id)) {
        n.taken_away += 1;
        lying.add(&w, around.way(&w.s.file));
    }
    for f in roads(fresh).filter(|f| own(&f.s.id) && !nr.contains_key(&f.s.id)) {
        if !around.exact && lying.under(&f, around.way(&f.s.file)) {
            n.left_out += 1;
        } else {
            n.added += 1;
            out_roads.push(f);
        }
    }

    // objects
    let mut out_objects: Vec<Obj> = Vec::new();
    let mut covered: HashMap<(i64, i64), Vec<(bool, Box<dyn Fn(DVec2) -> bool>)>> = HashMap::new();
    const C: f64 = 100.0;
    for o in objects(now) {
        let id = o.o.id;
        match (wo.get(&id), fo.get(&id)) {
            (None, _) => {
                n.yours += 1;
                if let Some((mid, on)) = around.ground(&o).filter(|_| !o.hung) {
                    covered.entry(cell(mid, C)).or_default().push((kind(&o.o.file) == "junction", Box::new(on)));
                }
                out_objects.push(o);
            }
            (Some(w), Some(f)) => {
                if !o.same(w) {
                    n.changed += 1;
                } else if !f.same(w) {
                    n.renewed += 1;
                }
                out_objects.push(Obj::joined(w, &o, f));
            }
            (Some(w), None) if !o.same(w) || used.contains(&id) || around.before.contains(&id) => {
                n.kept_over += 1;
                out_objects.push(o);
            }
            (Some(_), None) => n.gone += 1,
        }
    }
    n.taken_away += wo.keys().filter(|id| !no.contains_key(id)).count();
    let new: Vec<Obj> = objects(fresh).filter(|f| own(&f.o.id) && !no.contains_key(&f.o.id)).collect();
    let mut there: HashSet<i64> = out_objects.iter().map(|o| o.o.id).chain(out_roads.iter().map(|s| s.s.id)).collect();
    // (those that belong to another after it: a light goes with its junction)
    for with in [false, true] {
        for f in new.iter().filter(|f| (f.o.parent_id.is_some() || f.o.var_parent.is_some()) == with) {
            let lost = [f.o.parent_id, f.o.var_parent].into_iter().flatten().any(|p| !there.contains(&p));
            let taken = !with && around.ground(f).is_some_and(|(mid, _)| {
                let (c, j) = (cell(mid, C), kind(&f.o.file) == "junction");
                (-1..=1).flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y))).filter_map(|c| covered.get(&c)).flatten().any(|(junction, on)| *junction == j && on(mid))
            });
            if !around.exact && (lost || taken) {
                n.left_out += 1;
            } else {
                n.added += 1;
                there.insert(f.o.id);
                out_objects.push(f.clone());
            }
        }
    }

    // the roads' links: one to a piece that is no longer there goes to the one there in its place
    if !around.exact {
        relink(&mut out_roads);
    }

    // the tiles put together
    let mut out = Tiles::new();
    for (k, mine) in now {
        let (Some(w), Some(f)) = (was.get(k), fresh.get(k)) else {
            out.insert(*k, mine.clone());
            continue;
        };
        let mut t = mine.clone();
        t.tile.objects.clear();
        t.tile.attach_objects.clear();
        t.tile.splines.retain(|s| s.deleted);
        ground(&mut t, w, f);
        out.insert(*k, t);
    }
    // (a tile's things in the order they had, the new ones after them)
    for r in out_roads {
        if let Some(t) = out.get_mut(&r.k) {
            t.tile.splines.push(r.s);
        }
    }
    for o in out_objects {
        if let Some(t) = out.get_mut(&o.k) {
            if o.hung { &mut t.tile.attach_objects } else { &mut t.tile.objects }.push(o.o);
        }
    }
    // the rows of objects on roads: the user's as they have them, the plan's as the new one has
    let mut new_rows: BTreeMap<TileKey, Vec<Row>> = BTreeMap::new();
    let fresh_rows: Vec<(TileKey, Row)> = fresh.iter().flat_map(|(k, t)| rows(&t.tile).into_iter().map(|r| (*k, r))).collect();
    let fresh_at: HashMap<i64, &(TileKey, Row)> = fresh_rows.iter().map(|f| (f.1.a.id, f)).collect();
    let mut seen = HashSet::new();
    for (k, r) in now_rows {
        let id = r.a.id;
        seen.insert(id);
        let new = fresh_at.get(&id);
        match (was_rows.get(&id), new) {
            (Some(w), Some((fk, f))) if w.same(&r) => new_rows.entry(*fk).or_default().push(f.clone()),
            (Some(w), None) if w.same(&r) && !around.before.contains(&id) => {}
            _ => new_rows.entry(k).or_default().push(r),
        }
    }
    for (k, r) in &fresh_rows {
        if !seen.contains(&r.a.id) && !was_rows.contains_key(&r.a.id) {
            new_rows.entry(*k).or_default().push(r.clone());
        }
    }
    for (k, t) in out.iter_mut() {
        // (a row stands on a road of its own tile: it goes where its road went)
        let rows = new_rows.remove(k).unwrap_or_default();
        put_rows(&mut t.tile, rows);
        (t.terrain_rev, t.mask_rev, t.content_rev, t.dirty) = (next_rev(), next_rev(), next_rev(), true);
        t.tile.has_water = t.water.is_some();
    }
    (out, n)
}

/// A link to a road that is not there: the free end that lies where this one's does is linked
/// instead, else none.
fn relink(all: &mut [Road]) {
    let there: HashSet<i64> = all.iter().map(|r| r.s.id).collect();
    let end = |r: &Road, last: bool| r.curve().point_at(if last { r.s.length } else { 0.0 });
    let mut free: HashMap<(i64, i64), Vec<(usize, bool)>> = HashMap::new();
    let mut loose: Vec<(usize, bool)> = Vec::new();
    for (i, r) in all.iter_mut().enumerate() {
        for last in [false, true] {
            let link = if last { &mut r.s.next_id } else { &mut r.s.prev_id };
            if *link != 0 && !there.contains(link) {
                *link = 0;
                loose.push((i, last));
            }
        }
    }
    if loose.is_empty() {
        return;
    }
    for (i, r) in all.iter().enumerate() {
        for last in [false, true] {
            if (if last { r.s.next_id } else { r.s.prev_id }) == 0 {
                free.entry(cell(end(r, last).truncate(), 1.0)).or_default().push((i, last));
            }
        }
    }
    for (i, last) in loose {
        if (if last { all[i].s.next_id } else { all[i].s.prev_id }) != 0 {
            continue;
        }
        let p = end(&all[i], last);
        let c = cell(p.truncate(), 1.0);
        // (the end of one is the start of the next)
        let to = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y)))
            .filter_map(|c| free.get(&c))
            .flatten()
            .filter(|(j, l)| *j != i && *l != last && (if *l { all[*j].s.next_id } else { all[*j].s.prev_id }) == 0)
            .map(|(j, l)| (end(&all[*j], *l).distance(p), *j))
            .filter(|d| d.0 < 0.3)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, j)) = to {
            let (a, b) = (all[i].s.id, all[j].s.id);
            if last {
                (all[i].s.next_id, all[j].s.prev_id) = (b, a);
            } else {
                (all[i].s.prev_id, all[j].s.next_id) = (b, a);
            }
        }
    }
}

/// The ground, water and painting of `t` (the user's), whose generated state was `was`, on the
/// new one: the new ground raised and lowered as the user did it, and painted where they painted.
fn ground(t: &mut TileDoc, was: &TileDoc, fresh: &TileDoc) {
    let (w, f) = (&was.terrain.heights, &fresh.terrain.heights);
    if w.len() == t.terrain.heights.len() && f.len() == w.len() {
        for (i, h) in t.terrain.heights.iter_mut().enumerate() {
            let by = *h - w[i];
            // (a point left alone is the new one's to the last digit)
            *h = if by.abs() > 0.001 { f[i] + by } else { f[i] };
        }
    }
    if t.water == was.water {
        t.water = fresh.water;
    }
    for (i, m) in t.masks.iter_mut().enumerate() {
        let (w, f) = (was.masks.get(i).and_then(|m| m.as_ref()), fresh.masks.get(i).and_then(|m| m.as_ref()));
        if m.as_ref() == w || (m.is_none() && w.is_none()) {
            *m = f.cloned();
            continue;
        }
        let Some(size) = m.as_ref().or(w).map(|m| m.len()) else { continue };
        let none = vec![0u8; size];
        let of = |m: Option<&Vec<u8>>| m.filter(|m| m.len() == size).cloned().unwrap_or_else(|| none.clone());
        let (mut a, w, f) = (of(m.as_ref()), of(w), of(f));
        for ((a, w), f) in a.iter_mut().zip(&w).zip(&f) {
            if a == w {
                *a = *f;
            }
        }
        *m = Some(a);
    }
}

#[cfg(test)]
#[path = "again_tests.rs"]
mod tests;
