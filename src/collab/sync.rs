//! Keeping one editor's map and the host's the same: what this editor changed goes to the
//! host one edit at a time; what the others changed comes in and is put in.
//!
//! Edits are made at once on this editor's map and sent after; one is on its way at a time,
//! and what is changed meanwhile goes with the next (with the versions the host gave the one
//! before). An edit the host turns down because somebody changed one of its parts first is
//! joined with theirs (`merge`) and sent again: two people work on one tile without noticing.
//! Only where both changed the very same thing is it put back to the host's state, whole, and
//! a copy of it kept (`recovery`). Undo steps take the others' changes too, so undoing puts
//! back one's own work and never theirs.

use std::collections::{BTreeSet, HashMap};

use tramo_collab::{Msg, Part, State, Why};

use super::codec;
use super::merge::{self, Sides};
use crate::doc::{Document, TileDoc, TileKey};
use crate::history::{Changed, History};

/// What the editor tells the person after a message.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// An edit of theirs was turned down, and why (`tiles` tiles put back as the host has
    /// them).
    TurnedDown { tiles: usize, why: Why },
    /// An edit was joined with somebody else's; `points` of the ground or the paint both had
    /// changed, and stayed as the other left them.
    Joined { points: usize },
    /// A guest changed the timetable, the traffic or the descriptions: put back.
    HostOnly,
    /// A part could not be read (an editor of another version?): left as it was.
    Unreadable(Part),
    Recovered(std::path::PathBuf),
    RecoveryFailed(String),
}

/// A part as two edits of it joined leave it.
enum Joined {
    /// As it is here (nobody else changed it).
    Mine,
    /// As the host has it.
    Theirs,
    Tile(Box<TileDoc>),
    Global(Box<omsi_map::GlobalCfg>),
    Groups(Vec<crate::mapgroups::MapGroup>),
}

pub struct Sync {
    /// The version of each part as the host last said.
    known: HashMap<Part, u64>,
    /// Changed here, not sent yet.
    dirty: BTreeSet<Part>,
    /// The edit on its way: its number and parts.
    flight: Option<(u64, Vec<Part>)>,
    seq: u64,
    /// This editor hosts (the timetable, the traffic and the descriptions are its own).
    host: bool,
    /// The IDCodes this editor hands out now, and the next block once it came.
    ids: (i64, i64),
    spare: Option<(i64, i64)>,
    asked: bool,
}

impl Sync {
    pub fn new(states: &[State], ids: (i64, i64), host: bool, doc: &mut Document) -> Sync {
        doc.global.next_id_code = ids.0;
        Sync { known: states.iter().map(|s| (s.part, s.version)).collect(), dirty: BTreeSet::new(), flight: None, seq: 0, host, ids, spare: None, asked: false }
    }

    /// Whether everything of this editor's has reached the host.
    pub fn settled(&self) -> bool {
        self.dirty.is_empty() && self.flight.is_none()
    }

    /// What the history says was changed here (`History::take_changed`).
    pub fn edited(&mut self, ch: Changed, doc: &mut Document, history: &mut History) -> Option<Note> {
        self.mark(&ch);
        if !self.host && (ch.timetable || ch.traffic || ch.descriptions) {
            // (those are kept by the host alone: a guest's change would never reach it)
            history.undo(doc);
            let back = history.take_changed(doc);
            self.mark(&back);
            return Some(Note::HostOnly);
        }
        None
    }

    /// The tiles of the edit that goes next.
    pub fn going(&self) -> Vec<TileKey> {
        let tile = |p: &Part| match *p {
            Part::Tile(x, y) => Some((x, y)),
            _ => None,
        };
        if self.flight.is_some() { Vec::new() } else { self.dirty.iter().filter_map(tile).collect() }
    }

    fn mark(&mut self, ch: &Changed) {
        self.dirty.extend(ch.tiles.iter().map(|k| Part::Tile(k.0, k.1)));
        if ch.global {
            self.dirty.insert(Part::Global);
        }
        if ch.groups {
            self.dirty.insert(Part::Groups);
        }
    }

    /// The next edit to send, when none is on its way.
    pub fn next_edit(&mut self, doc: &Document) -> Option<Msg> {
        if self.flight.is_some() || self.dirty.is_empty() {
            return None;
        }
        let parts: Vec<Part> = std::mem::take(&mut self.dirty).into_iter().collect();
        let states = parts.iter().map(|&part| State { part, version: 0, data: bytes_of(doc, part) }).collect();
        let base = parts.iter().map(|p| (*p, self.known.get(p).copied().unwrap_or(0))).collect();
        self.seq += 1;
        self.flight = Some((self.seq, parts));
        Some(Msg::Edit { seq: self.seq, base, states })
    }

    /// A message from the host (the ones about the map; the rest are the window's).
    pub fn received(&mut self, m: Msg, doc: &mut Document, history: &mut History) -> Vec<Note> {
        let mut notes = Vec::new();
        match m {
            Msg::Applied { seq: Some(seq), states, .. } => {
                if self.flight.as_ref().map(|f| f.0) == Some(seq) {
                    self.flight = None;
                }
                for s in states {
                    self.known.insert(s.part, s.version);
                }
            }
            Msg::Applied { seq: None, states, .. } => {
                // (a part changed here too waits: this editor's own edit of it, made from the
                // version before, comes back from the host with what it takes to join the two)
                let states = states.into_iter().filter(|s| !self.pending(s.part)).collect();
                self.put(states, doc, history, &mut notes, true);
            }
            Msg::Rejected { seq, why, states, bases } => {
                let joined = why == Why::Stale && self.join(&states, &bases, doc, history, &mut notes);
                if !joined {
                    // (put back while the edit is still the one on its way: what it held is
                    // kept for recovery first, unless this editor may not edit at all)
                    notes.push(Note::TurnedDown { tiles: states.iter().filter(|s| matches!(s.part, Part::Tile(..))).count(), why });
                    self.put(states, doc, history, &mut notes, why != Why::ViewOnly);
                }
                if self.flight.as_ref().map(|f| f.0) == Some(seq) {
                    self.flight = None;
                }
            }
            Msg::Ids(a, b) => {
                self.spare = Some((a, b));
                self.asked = false;
            }
            _ => {}
        }
        notes
    }

    /// The version of each part this editor has, for going back into the session.
    pub fn have(&self) -> Vec<(Part, u64)> {
        self.known.iter().map(|(p, v)| (*p, *v)).collect()
    }

    /// Back in after the connection broke: what the others did meanwhile comes in, and what
    /// was done here is sent (an edit that was on its way may have arrived or not: sent
    /// again, the host finds nothing to change in it, or it is joined like any other).
    pub fn back(&mut self, states: Vec<State>, ids: (i64, i64), doc: &mut Document, history: &mut History) -> Vec<Note> {
        let mut notes = Vec::new();
        if let Some((_, parts)) = self.flight.take() {
            self.dirty.extend(parts);
        }
        let news = states.into_iter().filter(|s| self.known.get(&s.part) != Some(&s.version) && !self.pending(s.part)).collect();
        self.put(news, doc, history, &mut notes, true);
        // (the block it had is still its own, and nobody else's)
        self.spare = Some(ids);
        self.asked = false;
        notes
    }

    /// Changed here, and not taken by the host yet.
    fn pending(&self, p: Part) -> bool {
        self.dirty.contains(&p) || self.flight.as_ref().is_some_and(|(_, parts)| parts.contains(&p))
    }

    /// Join a stale edit with what the others did meanwhile, all of it or nothing: whether it
    /// could be (then it is in the map, and what is left of it to send is marked so).
    fn join(&mut self, states: &[State], bases: &[State], doc: &mut Document, history: &mut History, notes: &mut Vec<Note>) -> bool {
        let mut overlap = 0;
        let mut out = Vec::with_capacity(states.len());
        for s in states {
            let known = self.known.get(&s.part).copied().unwrap_or(0);
            let j = if s.version == known {
                Some(Joined::Mine)
            } else {
                let base = match known {
                    // (it was not there)
                    0 => Some(None),
                    _ => bases.iter().find(|b| b.part == s.part && b.version == known).map(|b| b.data.as_deref()),
                };
                base.and_then(|base| join_part(doc, s, base, &mut overlap))
            };
            let Some(j) = j else { return false };
            out.push(j);
        }
        // whether anything of this editor's is left to send
        let left: Vec<bool> = states
            .iter()
            .zip(&out)
            .map(|(s, j)| match j {
                Joined::Mine => bytes_of(doc, s.part) != s.data,
                Joined::Theirs => false,
                Joined::Tile(t) => Some(codec::tile_bytes(t)) != s.data,
                Joined::Global(_) | Joined::Groups(_) => true,
            })
            .collect();
        if overlap > 0 {
            if !left.contains(&true) {
                return false;
            }
            let parts: Vec<Part> = states.iter().map(|s| s.part).collect();
            match super::recovery::keep(doc, &parts) {
                Ok(path) => notes.push(Note::Recovered(path)),
                Err(error) => {
                    notes.push(Note::RecoveryFailed(error.to_string()));
                    return true;
                }
            }
        }
        for ((s, j), left) in states.iter().zip(out).zip(left) {
            match (j, s.part) {
                (Joined::Mine, _) => {}
                (Joined::Tile(t), Part::Tile(x, y)) => {
                    let sent = sent_tile(doc, (x, y));
                    history.rebase_tile((x, y), doc.tiles.get(&(x, y)), sent.as_ref(), Some(&t));
                    doc.tiles.insert((x, y), *t);
                    codec::fit_masks(doc, (x, y));
                    doc.global_dirty = true;
                }
                (Joined::Global(g), _) => put_global(doc, history, *g),
                (Joined::Groups(g), _) => {
                    history.forget(&Changed { groups: true, ..Default::default() });
                    doc.groups = g;
                }
                (_, _) => {
                    put_part(s, doc, history);
                }
            }
            self.known.insert(s.part, s.version);
            if left {
                self.dirty.insert(s.part);
            } else {
                self.dirty.remove(&s.part);
            }
        }
        notes.push(Note::Joined { points: overlap });
        true
    }

    /// The host's state of these parts into the map (`keep`: what of this editor's they
    /// replace is kept for recovery first).
    fn put(&mut self, mut states: Vec<State>, doc: &mut Document, history: &mut History, notes: &mut Vec<Note>, keep: bool) {
        let conflicts: Vec<Part> = states.iter().map(|s| s.part).filter(|p| keep && self.pending(*p)).collect();
        if !conflicts.is_empty() {
            match super::recovery::keep(doc, &conflicts) {
                Ok(path) => notes.push(Note::Recovered(path)),
                Err(error) => {
                    notes.push(Note::RecoveryFailed(error.to_string()));
                    return;
                }
            }
        }
        // (the global settings first: the tiles' masks are made to fit its ground layers)
        states.sort_by_key(|s| s.part != Part::Global);
        for s in states {
            if !put_part(&s, doc, history) {
                notes.push(Note::Unreadable(s.part));
            }
            self.known.insert(s.part, s.version);
            self.dirty.remove(&s.part);
        }
    }

    /// The block of IDCodes kept going: the next one taken when this one is used up, a new
    /// one asked for when half of it is (the message to send).
    pub fn keep_ids(&mut self, doc: &mut Document) -> Option<Msg> {
        let next = &mut doc.global.next_id_code;
        if *next < self.ids.0 {
            *next = self.ids.0;
        }
        if *next >= self.ids.1 {
            match self.spare.take() {
                Some(b) => {
                    self.ids = b;
                    *next = b.0;
                }
                // (cannot be: a block lasts long after the next is asked for)
                None => log::error!("multiplayer: the IDCodes of this editor ran out before the next block came"),
            }
        }
        doc.own_next_id();
        let next = doc.global.next_id_code;
        if self.spare.is_none() && !self.asked && next >= self.ids.0 + (self.ids.1 - self.ids.0) / 2 {
            self.asked = true;
            return Some(Msg::NeedIds);
        }
        None
    }
}

/// A tile of the map as the others read it.
fn sent_tile(doc: &Document, k: TileKey) -> Option<TileDoc> {
    let t = doc.tiles.get(&k)?;
    Some(TileDoc { unread: t.unread.clone(), ..codec::tile_from(&codec::tile_bytes(t), t.chrono.clone())? })
}

/// The host's state of one part into the map, the undo steps with it: whether it was read.
fn put_part(s: &State, doc: &mut Document, history: &mut History) -> bool {
    match s.part {
        Part::Tile(x, y) => {
            let k = (x, y);
            let sent = sent_tile(doc, k);
            let old = doc.tiles.get(&k).cloned();
            let ok = codec::apply_tile(doc, k, s.data.as_deref());
            history.rebase_tile(k, old.as_ref(), sent.as_ref(), doc.tiles.get(&k));
            ok
        }
        Part::Global => match s.data.as_deref().and_then(codec::global_from) {
            Some(g) => {
                put_global(doc, history, g);
                true
            }
            None => false,
        },
        Part::Groups => {
            history.forget(&Changed { groups: true, ..Default::default() });
            s.data.as_deref().map(|b| codec::apply_groups(doc, b)).unwrap_or(false)
        }
        // (not passed on in this version)
        Part::Timetable | Part::Traffic | Part::Descriptions => true,
    }
}

fn put_global(doc: &mut Document, history: &mut History, g: omsi_map::GlobalCfg) {
    if let Some(sent) = codec::global_from(&codec::global_bytes(doc)) {
        history.rebase_global((&doc.global, &doc.order), &sent, &g);
    }
    if g.ground_textures != doc.global.ground_textures {
        // (every tile's painting is laid out by the ground layers: what the steps keep is not)
        history.forget(&Changed { tiles: doc.tiles.keys().copied().collect(), ..Default::default() });
    }
    codec::set_global(doc, g);
}

/// One part of a stale edit joined with the host's state of it (`base`: as both began).
fn join_part(doc: &Document, s: &State, base: Option<&[u8]>, overlap: &mut usize) -> Option<Joined> {
    let mine = bytes_of(doc, s.part);
    if mine == s.data {
        return Some(Joined::Theirs);
    }
    if mine.as_deref() == base {
        return Some(Joined::Theirs);
    }
    // (taken away by one and changed by the other, or two of them new in one place)
    let (base, mine, theirs) = (base?, mine?, s.data.as_deref()?);
    match s.part {
        Part::Tile(x, y) => {
            let here = doc.tiles.get(&(x, y))?;
            let (b, mut m, t) = (codec::tile_from(base, Vec::new())?, codec::tile_from(&mine, here.chrono.clone())?, codec::tile_from(theirs, Vec::new())?);
            m.unread = here.unread.clone();
            let (t, n) = merge::tile(Sides::new(&b, &m, &t))?;
            *overlap += n;
            Some(Joined::Tile(Box::new(t)))
        }
        Part::Global => {
            let (b, m, t) = (codec::global_from(base)?, codec::global_from(&mine)?, codec::global_from(theirs)?);
            Some(Joined::Global(Box::new(merge::global(Sides::new(&b, &m, &t))?)))
        }
        Part::Groups => {
            let read = |b: &[u8]| serde_json::from_slice::<Vec<crate::mapgroups::MapGroup>>(b).ok();
            let (b, m, t) = (read(base)?, read(&mine)?, read(theirs)?);
            Some(Joined::Groups(merge::groups(Sides::new(&b, &m, &t))?))
        }
        Part::Timetable | Part::Traffic | Part::Descriptions => None,
    }
}

/// A part's bytes as the map has it now (None: a tile not there).
pub fn bytes_of(doc: &Document, part: Part) -> Option<Vec<u8>> {
    match part {
        Part::Tile(x, y) => doc.tiles.get(&(x, y)).map(codec::tile_bytes),
        Part::Global => Some(codec::global_bytes(doc)),
        Part::Groups => Some(codec::groups_bytes(doc)),
        Part::Timetable | Part::Traffic | Part::Descriptions => None,
    }
}

/// Every part of the map, for a host to start with.
pub fn all_states(doc: &Document) -> Vec<State> {
    let mut parts: Vec<Part> = doc.tiles.keys().map(|k| Part::Tile(k.0, k.1)).collect();
    parts.push(Part::Global);
    parts.push(Part::Groups);
    parts.into_iter().map(|part| State { part, version: 1, data: bytes_of(doc, part) }).collect()
}
