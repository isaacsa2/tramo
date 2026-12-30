//! Editing one map together (File > Multiplayer): this editor hosts the map open now, or
//! joins one somebody else hosts, on the LAN or through a Cloudflare quick tunnel (openOMSI's
//! own, `omsi_net::tunnel`). The connection is `openmapper-collab`'s; this puts the map's
//! parts in and out of it (`sync`, `codec`) and keeps the session going each frame.
//!
//! The tiles, the global settings and the groups are shared. The timetable, the traffic and
//! the descriptions stay the host's in this version (a guest's change of them is put back),
//! and the host is the one who saves the map.

pub mod codec;
pub(crate) mod made;
pub(crate) mod merge;
pub mod presence;
pub(crate) mod recovery;
pub mod sync;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use openmapper_collab::gateway::{self, Gateway};
use openmapper_collab::{Again, Client, Event, Host, HostConfig, JoinError, MapInfo, Msg, Part, Peer, Presence, Refusal, Role, Welcome, Why, DEFAULT_PORT};

use crate::doc::{next_rev, Document};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::install::Roots;
use sync::{Note, Sync};

/// The shortest password a host on the internet takes.
pub const MIN_PASSWORD: usize = 8;
/// People in one session, the host's own editor counted.
const MAX_PEERS: usize = 16;
/// Chat lines kept.
const CHAT: usize = 200;
/// The most of the others' work held while an edit of this editor's is open: messages, and
/// the bytes of their parts.
const MAX_HELD: usize = 4096;
/// How long a guest whose connection broke tries to get back in, and how often.
const TRY_FOR: Duration = Duration::from_secs(600);
const TRY_EVERY: Duration = Duration::from_secs(4);
const MAX_HELD_BYTES: u64 = 512 << 20;
/// After joining, before what is not installed here is looked for (the files the others made
/// come right after the map).
const LOOK_AFTER: Duration = Duration::from_secs(3);

pub struct Collab {
    pub open: bool,
    pub name: String,
    pub address: String,
    pub password: String,
    pub port: u16,
    /// Others on this network may join (the host listens on every address, not the loopback).
    pub lan: bool,
    /// Others anywhere may join through a Cloudflare quick tunnel.
    pub internet: bool,
    /// Hosting without a password was chosen and confirmed (never with `internet`; typing a
    /// password undoes it).
    pub no_password: bool,
    /// The window asks whether to host without a password.
    pub asking_no_password: bool,
    pub error: Option<String>,
    /// Those who join only look on until the host lets them edit.
    pub look_first: bool,
    /// Somebody the host is asked about before they are taken out, and the password typed
    /// for those who join after it.
    pub removing: Option<u32>,
    pub new_password: String,
    /// Where to look at (somebody's cursor), for the app's camera.
    pub go_to: Option<glam::DVec3>,
    pub say: String,
    phase: Phase,
    /// A map joined, for the app to open (`take_joined`).
    joined: Option<Document>,
    /// Its groups, put in once it is open (opening reads them from its folder): the session
    /// waits until then.
    joined_groups: Option<Vec<crate::mapgroups::MapGroup>>,
}

impl Default for Collab {
    fn default() -> Collab {
        let name = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
        Collab { open: false, name: name.chars().take(32).collect(), address: String::new(), password: String::new(), port: DEFAULT_PORT, lan: true, internet: false, no_password: false, asking_no_password: false, error: None, look_first: false, removing: None, new_password: String::new(), go_to: None, say: String::new(), phase: Phase::Off, joined: None, joined_groups: None }
    }
}

enum Phase {
    Off,
    Joining(Receiver<Result<(Client, Welcome), String>>),
    Live(Box<Live>),
}

pub struct Live {
    client: Client,
    sync: Sync,
    pub you: Peer,
    pub peers: Vec<Peer>,
    pub map: MapInfo,
    /// Where each of the others works, and when it was heard.
    pub seen: HashMap<u32, (Presence, Instant)>,
    pub chat: Vec<(u32, String)>,
    /// What of this editor's presence was sent last.
    presence: presence::Sender,
    /// What came from the host while an edit was held open, to put in once it is closed,
    /// and the bytes of the parts it carries.
    held: std::collections::VecDeque<Held>,
    held_bytes: u64,
    pub hosting: Option<Hosting>,
    way: Option<Way>,
    lost: Option<Lost>,
    /// The files the editor makes, shared with the map.
    made: made::Made,
    /// Every tile's files were gone through (the host's, once hosting).
    made_all: bool,
    /// Files of the others, for the app to read (`Collab::take_written`).
    written: Vec<PathBuf>,
    /// Objects and roads the map uses that this computer does not have: looked for a moment
    /// after joining, off the window's thread.
    look_at: Option<Instant>,
    looking: Option<Receiver<Vec<String>>>,
    pub missing: Vec<String>,
    /// The thing last said to be in somebody else's hands too.
    warned: Option<(i32, i32, i64)>,
    /// The folder of the map the session is about (another map opened ends it).
    dir: PathBuf,
}

/// What waits for this editor's own edit to be closed, in the order it came.
enum Held {
    Msg(Msg),
    /// The connection broke and this editor is in again: the map's parts as they are now,
    /// and a new block of IDCodes.
    Back(Vec<openmapper_collab::State>, (i64, i64)),
}

/// A guest's way in, to go back the same way.
#[derive(Clone)]
struct Way {
    address: String,
    name: String,
    password: String,
    pass: String,
}

/// The connection is broken: since when, and the try to get back that is running or is next.
struct Lost {
    since: Instant,
    next: Instant,
    trying: Option<Receiver<Result<(Client, Welcome), JoinError>>>,
}

pub struct Hosting {
    host: Host,
    _gateway: Option<Gateway>,
    /// The addresses on this network to give out, and what each is (read once).
    pub addrs: Vec<(String, &'static str)>,
    pub tunnel: Arc<Mutex<TunnelState>>,
}

pub enum TunnelState {
    Off,
    /// cloudflared starting (fetched first when it is not there).
    Starting,
    Up(omsi_net::tunnel::Tunnel),
    Failed,
}

impl TunnelState {
    pub fn url(&self) -> Option<String> {
        match self {
            TunnelState::Up(t) => t.url.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            _ => None,
        }
    }
}

impl Collab {
    pub fn live(&self) -> Option<&Live> {
        match &self.phase {
            Phase::Live(l) => Some(l),
            _ => None,
        }
    }

    /// A guest whose connection broke, on the way back in.
    pub fn getting_back(&self) -> bool {
        self.live().is_some_and(Live::getting_back)
    }

    pub fn joining(&self) -> bool {
        matches!(self.phase, Phase::Joining(_))
    }

    /// In a session somebody else hosts (the host saves the map, not this editor).
    pub fn is_guest(&self) -> bool {
        self.live().map(|l| l.hosting.is_none()).unwrap_or(false)
    }

    pub fn settled(&self) -> bool {
        self.live().map(|l| l.sync.settled()).unwrap_or(true)
    }

    /// Host the map open in the editor.
    pub fn host(&mut self, ed: &mut Editor) {
        self.error = None;
        let Some(doc) = ed.doc.as_mut() else { return };
        if self.internet && self.password.chars().count() < MIN_PASSWORD {
            self.error = Some(format!("{} {MIN_PASSWORD}", tr("A host on the internet needs a password of at least", "Хосту в интернете нужен пароль не короче")));
            return;
        }
        // (no password only when chosen and confirmed, and never on the internet)
        let open = self.password.is_empty() && self.no_password && !self.internet;
        if self.password.is_empty() && !open {
            self.error = Some(tr("Type a password, or choose explicitly to host without one", "Введите пароль или явно выберите открыть без пароля").into());
            return;
        }
        ed.history.commit();
        let _ = ed.history.take_changed(doc);
        let ip: std::net::IpAddr = if self.lan { std::net::Ipv4Addr::UNSPECIFIED.into() } else { std::net::Ipv4Addr::LOCALHOST.into() };
        let folder = doc.dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let map = MapInfo { folder, name: doc.global.friendly_name.clone() };
        let cfg = HostConfig { bind: (ip, self.port).into(), password: self.password.clone(), open, map, next_id: doc.global.next_id_code.max(doc.highest_id() + 1), max_peers: MAX_PEERS, newcomers: if self.look_first { Role::Viewer } else { Role::Editor }, ..Default::default() };
        let host = match Host::start(cfg, sync::all_states(doc)) {
            Ok(h) => h,
            Err(e) => {
                self.error = Some(format!("{} {}: {e}", tr("Could not listen on port", "Не удалось открыть порт"), self.port));
                return;
            }
        };
        let port = host.addr().port();
        let (client, w) = match Client::connect(&format!("127.0.0.1:{port}"), &self.name, &self.password, false) {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(join_error(&e));
                return;
            }
        };
        host.set_role(w.you.id, Role::Host);
        let tunnel = Arc::new(Mutex::new(TunnelState::Off));
        let mut gw = None;
        if self.internet {
            match Gateway::start(host.addr()) {
                Ok(g) => {
                    *tunnel.lock().unwrap_or_else(|e| e.into_inner()) = TunnelState::Starting;
                    let (t, gw_port) = (tunnel.clone(), g.addr().port());
                    // (cloudflared may have to be fetched first: off the window's thread)
                    std::thread::spawn(move || {
                        let state = match omsi_net::tunnel::Tunnel::start(gw_port) {
                            Some(tun) => TunnelState::Up(tun),
                            None => TunnelState::Failed,
                        };
                        *t.lock().unwrap_or_else(|e| e.into_inner()) = state;
                    });
                    gw = Some(g);
                }
                Err(e) => self.error = Some(format!("{}: {e}", tr("The way in for the tunnel could not be opened", "Не удалось открыть вход для туннеля"))),
            }
        }
        let sync = Sync::new(&w.states, w.ids, true, doc);
        let addrs = if self.lan { omsi_net::addrs::joinable_addresses().iter().map(|a| (format!("{}:{port}", a.ip), a.label())).collect() } else { Vec::new() };
        let hosting = Hosting { host, _gateway: gw, addrs, tunnel };
        self.phase = Phase::Live(Box::new(Live { client, sync, you: w.you, peers: w.peers, map: w.map, seen: HashMap::new(), chat: Vec::new(), presence: Default::default(), held: Default::default(), held_bytes: 0, hosting: Some(hosting), way: None, lost: None, made: Default::default(), made_all: false, written: Vec::new(), look_at: None, looking: None, missing: Vec::new(), warned: None, dir: doc.dir.clone() }));
        ed.toast(tr("Hosting this map: others can join it now", "Карта открыта для совместной правки"));
    }

    /// Join the host at the address typed (a LAN `host:port` or a tunnel's `https://…`).
    pub fn join(&mut self) {
        self.error = None;
        let (address, name, password) = (self.address.trim().to_string(), self.name.clone(), self.password.clone());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let r = reach(&address).and_then(|to| Client::connect(&to, &name, &password, true)).map_err(|e| join_error(&e));
            let _ = tx.send(r);
        });
        self.phase = Phase::Joining(rx);
    }

    pub fn cancel_join(&mut self) {
        if self.joining() {
            self.phase = Phase::Off;
        }
    }

    /// End the session (hosting stops with it). The next IDCode handed out is past every one
    /// the map has: the others' blocks may lie above this editor's.
    pub fn leave(&mut self, ed: &mut Editor) {
        if let (Phase::Live(_), Some(doc)) = (&self.phase, ed.doc.as_mut()) {
            let top = doc.tiles.values().flat_map(|t| t.tile.objects.iter().map(|o| o.id).chain(t.tile.splines.iter().map(|s| s.id))).max().unwrap_or(0);
            doc.global.next_id_code = doc.global.next_id_code.max(top + 1);
            doc.global_dirty = true;
        }
        self.phase = Phase::Off;
        self.removing = None;
        self.new_password.clear();
        self.joined = None;
        self.joined_groups = None;
    }

    /// A map joined, for the app to open (then `joined_open`).
    pub fn take_joined(&mut self) -> Option<Document> {
        self.joined.take()
    }

    /// After the app opened the joined map (opening reads the groups from its folder).
    pub fn joined_open(&mut self, ed: &mut Editor) {
        if let (Some(groups), Some(doc)) = (self.joined_groups.take(), ed.doc.as_mut()) {
            doc.groups = groups;
            if let Phase::Live(l) = &mut self.phase {
                l.dir = doc.dir.clone();
            }
        }
    }

    /// Files of the others written into the content folder since it was last asked.
    pub fn take_written(&mut self) -> Vec<PathBuf> {
        match &mut self.phase {
            Phase::Live(l) => std::mem::take(&mut l.written),
            _ => Vec::new(),
        }
    }

    /// The host lets somebody edit, or only look on.
    pub fn set_role(&self, peer: u32, role: Role) {
        if let Some(h) = self.live().and_then(|l| l.hosting.as_ref()) {
            h.host.set_role(peer, role);
        }
    }

    /// The host takes somebody out; `new_password`, when one was typed, is what the others
    /// need from then on (their name is turned away anyway, another one would not be).
    pub fn remove(&mut self, peer: u32) {
        if let Some(h) = self.live().and_then(|l| l.hosting.as_ref()) {
            h.host.remove(peer);
            if h.host.set_password(&self.new_password) {
                self.password = std::mem::take(&mut self.new_password);
            }
        }
        self.removing = None;
        self.new_password.clear();
    }

    pub fn say(&mut self) {
        let text = std::mem::take(&mut self.say);
        if let (Phase::Live(l), false) = (&self.phase, text.trim().is_empty()) {
            l.client.send(Msg::Say(text));
        }
    }

    /// Each frame: what came in, what was changed here, what goes out.
    pub fn tick(&mut self, ed: &mut Editor, roots: Option<&Roots>) {
        if let Phase::Joining(rx) = &self.phase {
            match rx.try_recv() {
                Ok(Ok((client, w))) => self.joined_now(client, w, roots),
                Ok(Err(e)) => {
                    self.error = Some(e);
                    self.phase = Phase::Off;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.phase = Phase::Off,
            }
            return;
        }
        let Phase::Live(l) = &mut self.phase else { return };
        // (the map is opened by the app after joining: until then there is nothing to keep)
        if self.joined_groups.is_some() {
            return;
        }
        let Some(doc) = ed.doc.as_mut() else {
            self.phase = Phase::Off;
            return;
        };
        if doc.dir != l.dir {
            // another map was opened
            self.phase = Phase::Off;
            ed.toast(tr("Multiplayer ended: another map was opened", "Совместная правка завершена: открыта другая карта"));
            return;
        }
        // (everything that came is read now, whatever the editor is doing: a reader left
        // waiting would fill the host's queue for this editor, and the host would let it go)
        let (mut gone, mut over) = (None, None);
        match l.get_back() {
            Ok(true) => ed.toast(tr("Back in the session", "Снова в сессии")),
            Ok(false) => {}
            Err(why) => {
                gone = Some(why.clone());
                over = Some(why);
            }
        }
        for e in l.client.poll() {
            match e {
                // (a guest goes on working, and what they do is sent once they are back)
                Event::Closed(why) if l.way.is_some() && over.is_none() => {
                    log::info!("multiplayer: connection closed: {why}; trying to get back");
                    l.seen.clear();
                    l.lost = Some(Lost { since: Instant::now(), next: Instant::now(), trying: None });
                    ed.toast(tr("The connection broke: joining again. You can go on; it is sent then.", "Связь прервалась: подключаемся снова. Можно продолжать, всё отправится потом."));
                }
                Event::Closed(why) => gone = Some(why),
                Event::Msg(Msg::Peers(p)) => {
                    l.seen.retain(|id, _| p.iter().any(|q| q.id == *id));
                    if let Some(me) = p.iter().find(|q| q.id == l.you.id) {
                        if me.role != l.you.role && l.hosting.is_none() {
                            ed.toast(match me.role {
                                Role::Viewer => tr("The host lets you look on, not edit", "Хост разрешает вам смотреть, но не править"),
                                _ => tr("The host lets you edit now", "Хост разрешил вам править"),
                            });
                        }
                        l.you = me.clone();
                    }
                    l.peers = p;
                }
                Event::Msg(Msg::Refused(Refusal::Removed)) => over = Some(tr("The host took you out of the session. The map stays open; it can be saved as a copy.", "Хост исключил вас из сессии. Карта остаётся открытой, её можно сохранить как копию.").into()),
                Event::Msg(Msg::Refused(_)) => over = Some(tr("The host ended the session. The map stays open; it can be saved as a copy.", "Хост завершил сессию. Карта остаётся открытой, её можно сохранить как копию.").into()),
                Event::Msg(Msg::Seen { peer, presence }) => {
                    l.seen.insert(peer, (presence, Instant::now()));
                }
                Event::Msg(Msg::Said { peer, text }) => {
                    l.chat.push((peer, text));
                    if l.chat.len() > CHAT {
                        l.chat.remove(0);
                    }
                }
                Event::Msg(Msg::Made(files)) => {
                    if let Some(roots) = roots {
                        l.written.extend(l.made.take(files, &roots.content));
                    }
                    for name in l.made.kept.drain(..) {
                        log::warn!("multiplayer: {name} here is another one than in the session: left as it is");
                        ed.toast(format!("{}: {name}", tr("You have another file of this name; yours stays", "У вас другой файл с этим именем; ваш остаётся")));
                    }
                }
                Event::Msg(m) => {
                    l.held_bytes += msg_bytes(&m);
                    l.held.push_back(Held::Msg(m));
                }
            }
        }
        let overflow = gone.is_none() && (l.held.len() > MAX_HELD || l.held_bytes > MAX_HELD_BYTES);
        if overflow {
            gone = Some("too much came in while an edit was held open".into());
        }
        let mine = presence::mine(ed);
        // (said once for each thing taken in hand: two people pulling at one house end with
        // one of them losing the move)
        let first = mine.selected.first().copied();
        if first != l.warned {
            l.warned = first;
            let other = first.and_then(|f| l.seen.iter().find(|(id, (p, _))| **id != l.you.id && p.selected.contains(&f))).and_then(|(id, _)| l.peers.iter().find(|p| p.id == *id));
            if let Some(p) = other {
                ed.toast(format!("{} {}", p.name, tr("has this selected too", "тоже выбрал(а) это")));
            }
        }
        let Some(doc) = ed.doc.as_mut() else { return };
        let mut notes = Vec::new();
        let mut put = false;
        // A drag, a brush stroke or a road being drawn is one history step, open until it
        // ends: the others' edits wait for it (put in its middle they would end the step while
        // the tool still holds its starting state), and so does sending this editor's.
        let open = ed.history.is_open();
        if !open && gone.is_none() {
            let changed = ed.history.take_changed(doc);
            if !changed.is_empty() {
                notes.extend(l.sync.edited(changed, doc, &mut ed.history));
            }
            while let Some(m) = l.held.pop_front() {
                let m = match m {
                    Held::Msg(m) => m,
                    Held::Back(states, ids) => {
                        l.held_bytes = 0;
                        put = true;
                        notes.extend(l.sync.back(states, ids, doc, &mut ed.history));
                        continue;
                    }
                };
                l.held_bytes = l.held_bytes.saturating_sub(msg_bytes(&m));
                put |= matches!(m, Msg::Applied { seq: None, .. } | Msg::Rejected { .. });
                notes.extend(l.sync.received(m, doc, &mut ed.history));
                if notes.iter().any(|n| matches!(n, Note::RecoveryFailed(_))) {
                    break;
                }
            }
        }
        if put {
            doc.global_rev = next_rev();
            keep_selection(ed);
        }
        let Some(doc) = ed.doc.as_mut() else { return };
        let online = l.lost.is_none();
        if online && !open && gone.is_none() && !notes.iter().any(|n| matches!(n, Note::RecoveryFailed(_))) {
            // (what the edit's junctions and roads are made of goes ahead of it)
            if let (Some(roots), true) = (roots, l.you.role != Role::Viewer) {
                let going = l.sync.going();
                for files in l.made.news(doc, roots, l.made_all.then_some(going.as_slice())) {
                    l.client.send(Msg::Made(files));
                }
                l.made_all = true;
            }
            if let Some(m) = l.sync.next_edit(doc) {
                l.client.send(m);
            }
        }
        if let Some(m) = l.sync.keep_ids(doc).filter(|_| online) {
            l.client.send(m);
        }
        if online {
            if let Some(p) = l.presence.next(Instant::now(), mine) {
                l.client.send_presence(p);
            }
        }
        if let (Some(roots), true) = (roots, l.look_at.is_some_and(|t| Instant::now() >= t)) {
            l.look_at = None;
            let mut files: Vec<String> = doc.tiles.values().flat_map(|t| crate::presets::files_of(&t.tile)).collect();
            let (tx, rx) = mpsc::channel();
            let roots = roots.clone();
            std::thread::spawn(move || {
                files.sort_by_key(|f| f.to_lowercase());
                files.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
                let _ = tx.send(crate::presets::missing(&files, |f| omsi_cfg::vfs::exists(&roots.resolve(f))));
            });
            l.looking = Some(rx);
        }
        if let Some(missing) = l.looking.as_ref().and_then(|r| r.try_recv().ok()) {
            l.looking = None;
            if !missing.is_empty() {
                ed.error(format!("{} ({})", tr("Objects and roads of this map are not installed here: you do not see them. File > Multiplayer lists them", "Объектов и дорог этой карты здесь нет: вы их не видите. Список в Файл > Совместная правка"), missing.len()));
            }
            l.missing = missing;
        }
        // (somebody silent this long has stopped sending: not drawn)
        l.seen.retain(|_, (_, heard)| heard.elapsed() < presence::SEEN_FOR);
        for n in notes {
            match n {
                Note::TurnedDown { tiles, why } => {
                    let what = match why {
                        Why::Stale => tr("Somebody changed the same thing first: your edit was put back", "Кто-то раньше изменил то же самое: ваша правка отменена"),
                        Why::TooMuch => tr("The host takes no more: the edit is too big, or the session holds as much as it may. Your edit was put back", "Хост больше не принимает: правка слишком большая или сессия заполнена. Ваша правка отменена"),
                        Why::NotThere => tr("That lies too far from the map for this session: your edit was put back", "Это слишком далеко от карты для этой сессии: ваша правка отменена"),
                        Why::ViewOnly => tr("The host lets you look on, not edit: your edit was put back", "Хост разрешает вам только смотреть: ваша правка отменена"),
                    };
                    ed.error(format!("{what} ({tiles} {})", tr("tiles", "тайлов")));
                }
                Note::Joined { points: 0 } => {}
                Note::Joined { points } => ed.toast(format!("{} ({points})", tr("Where somebody shaped or painted the same ground, theirs stayed; the rest of your edit is in", "Где кто-то менял ту же землю, осталось его; остальная ваша правка принята"))),
                Note::HostOnly => ed.error(tr("The timetable, the traffic and the descriptions are the host's in multiplayer: your change was put back", "Расписание, трафик и описания в совместной правке: у хоста: ваша правка отменена")),
                Note::Unreadable(p) => log::warn!("multiplayer: {p:?} could not be read, left as it was"),
                Note::Recovered(path) => ed.toast(format!("{}: {}", tr("Your conflicting edit was kept", "Ваша конфликтующая правка сохранена"), path.display())),
                Note::RecoveryFailed(error) => {
                    ed.error(format!("{}: {error}", tr("Could not keep your conflicting edit; multiplayer stopped", "Не удалось сохранить конфликтующую правку; совместная правка остановлена")));
                    gone = Some(error);
                }
            }
        }
        if overflow {
            ed.error(tr("Too much of the others' work came in while your edit was held open: multiplayer stopped. The map stays open; it can be saved as a copy.", "Пока ваша правка была открыта, пришло слишком много чужих правок: совместная правка остановлена. Карта остаётся открытой, её можно сохранить как копию."));
        }
        if let Some(why) = gone {
            log::info!("multiplayer: connection closed: {why}");
            let host = l.hosting.is_some();
            self.leave(ed);
            if let (Some(why), false) = (over, host) {
                ed.error(why);
            } else if !host && !overflow {
                ed.error(tr("The connection to the host was lost. The map stays open; it can be saved as a copy.", "Связь с хостом потеряна. Карта остаётся открытой, её можно сохранить как копию."));
            }
        }
    }

    fn joined_now(&mut self, client: Client, w: Welcome, roots: Option<&Roots>) {
        let Some(roots) = roots else {
            self.error = Some(tr("No OMSI 2 installation: the map has nowhere to go", "Нет установки OMSI 2: карте некуда сохраниться").into());
            self.phase = Phase::Off;
            return;
        };
        let mut doc = match guest_doc(roots, &w) {
            Ok(d) => d,
            Err(e) => {
                self.error = Some(e);
                self.phase = Phase::Off;
                return;
            }
        };
        let groups = w.states.iter().find(|s| s.part == Part::Groups).and_then(|s| s.data.as_deref()).and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
        let sync = Sync::new(&w.states, w.ids, false, &mut doc);
        let way = Way { address: self.address.trim().to_string(), name: self.name.clone(), password: self.password.clone(), pass: w.pass };
        let dir = doc.dir.clone();
        self.joined = Some(doc);
        self.joined_groups = Some(groups);
        self.phase = Phase::Live(Box::new(Live { client, sync, you: w.you, peers: w.peers, map: w.map, seen: HashMap::new(), chat: Vec::new(), presence: Default::default(), held: Default::default(), held_bytes: 0, hosting: None, way: Some(way), lost: None, made: Default::default(), made_all: true, written: Vec::new(), look_at: Some(Instant::now() + LOOK_AFTER), looking: None, missing: Vec::new(), warned: None, dir }));
    }
}

/// Where to connect for an address typed (a tunnel's goes through a local port).
fn reach(address: &str) -> Result<String, JoinError> {
    match gateway::tunnel_url(address) {
        // (openOMSI's forwarding: a local port whose connections go through the tunnel)
        Some(url) => omsi_net::ws::tcp_forward(&url).map(|a| a.to_string()).map_err(|e| JoinError::Io(std::io::Error::other(e.to_string()))),
        None if address.contains(':') => Ok(address.to_string()),
        None => Ok(format!("{address}:{DEFAULT_PORT}")),
    }
}

impl Live {
    pub fn getting_back(&self) -> bool {
        self.lost.is_some()
    }

    #[cfg(test)]
    pub(crate) fn cut(&self) {
        self.client.cut();
    }

    /// Try to get back in, once in a while: true once this editor is in again, an error when
    /// there is no use trying on.
    fn get_back(&mut self) -> Result<bool, String> {
        let (Some(lost), Some(way)) = (&mut self.lost, &self.way) else { return Ok(false) };
        let Some(rx) = &lost.trying else {
            if lost.since.elapsed() > TRY_FOR {
                return Err(tr("The connection to the host was lost. The map stays open; it can be saved as a copy.", "Связь с хостом потеряна. Карта остаётся открытой, её можно сохранить как копию.").into());
            }
            if Instant::now() >= lost.next {
                let (tx, rx) = mpsc::channel();
                let (way, again) = (way.clone(), Again { pass: way.pass.clone(), have: self.sync.have() });
                std::thread::spawn(move || {
                    let _ = tx.send(reach(&way.address).and_then(|to| Client::back(&to, &way.name, &way.password, again)));
                });
                lost.trying = Some(rx);
            }
            return Ok(false);
        };
        match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => Ok(false),
            Ok(Ok((client, w))) => {
                self.client = client;
                (self.you, self.peers) = (w.you, w.peers);
                self.held_bytes += w.states.iter().filter_map(|s| s.data.as_ref()).map(|d| d.len() as u64).sum::<u64>();
                self.held.push_back(Held::Back(w.states, w.ids));
                self.lost = None;
                Ok(true)
            }
            Ok(Err(e @ JoinError::Refused(_))) if !matches!(e, JoinError::Refused(Refusal::Full)) => Err(format!("{}: {}", tr("The connection to the host was lost", "Связь с хостом потеряна"), join_error(&e))),
            Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                lost.trying = None;
                lost.next = Instant::now() + TRY_EVERY;
                Ok(false)
            }
        }
    }
}

/// The map a host sent, as a document: in its own folder beside the guest's maps
/// (`<folder>_multiplayer`), never over a map of the same name the guest has.
fn guest_doc(roots: &Roots, w: &Welcome) -> Result<Document, String> {
    let global = w.states.iter().find(|s| s.part == Part::Global).and_then(|s| s.data.as_deref()).ok_or_else(|| tr("The host sent no map", "Хост не прислал карту").to_string())?;
    let base: String = w.map.folder.chars().filter(|c| c.is_alphanumeric() || " _-".contains(*c)).take(60).collect::<String>().trim().to_string();
    let base = if base.is_empty() { "Map".to_string() } else { base };
    let maps = roots.content.join("maps");
    let dir = (1..).map(|n| maps.join(if n == 1 { format!("{base}_multiplayer") } else { format!("{base}_multiplayer{n}") })).find(|d| !d.exists()).expect("a free folder");
    let mut doc = placeholder();
    doc.dir = dir.clone();
    doc.global.path = dir.join("global.cfg");
    if !codec::apply_global(&mut doc, global) {
        return Err(tr("The host's map could not be read", "Не удалось прочитать карту хоста").into());
    }
    omsi_map::configure_grid(&doc.global);
    for s in &w.states {
        if let (Part::Tile(x, y), Some(b)) = (s.part, s.data.as_deref()) {
            if !codec::apply_tile(&mut doc, (x, y), Some(b)) {
                log::warn!("multiplayer: tile {x}, {y} could not be read");
            }
        }
    }
    doc.global_dirty = true;
    Ok(doc)
}

/// An empty document to fill.
fn placeholder() -> Document {
    Document {
        global: Default::default(),
        tiles: Default::default(),
        order: Vec::new(),
        dir: PathBuf::new(),
        source: None,
        global_dirty: false,
        fresh: true,
        global_rev: next_rev(),
        timetable: Default::default(),
        traffic: Default::default(),
        descriptions: Default::default(),
        groups: Vec::new(),
        global_extra: Vec::new(),
    }
}

/// What is selected and no longer there (somebody else's edit took it) is let go.
fn keep_selection(ed: &mut Editor) {
    let Some(doc) = ed.doc.as_ref() else { return };
    let there = |s: &crate::doc::Sel| match *s {
        crate::doc::Sel::Object(k, id) => doc.object(k, id).is_some(),
        crate::doc::Sel::Spline(k, id) => doc.spline(k, id).is_some(),
        crate::doc::Sel::Attached(k, id) => doc.attachment(k, id).is_some(),
    };
    ed.also.retain(|s| there(s));
    if ed.selected.as_ref().map(|s| !there(s)).unwrap_or(false) {
        ed.selected = None;
    }
    if ed.hover.as_ref().map(|s| !there(s)).unwrap_or(false) {
        ed.hover = None;
    }
}

pub fn join_error(e: &JoinError) -> String {
    match e {
        JoinError::Io(e) => format!("{}: {e}", tr("No connection", "Нет связи")),
        JoinError::NotAHost => tr("That address is not an Tramo host", "По этому адресу нет хоста Tramo").into(),
        JoinError::Refused(Refusal::Password) => tr("Wrong password", "Неверный пароль").into(),
        JoinError::Refused(Refusal::Full) => tr("The session is full", "Сессия заполнена").into(),
        JoinError::Refused(Refusal::Removed) => tr("The host took you out of this session", "Хост исключил вас из этой сессии").into(),
        JoinError::Refused(Refusal::Ended) => tr("That session is over", "Эта сессия завершена").into(),
        JoinError::Refused(Refusal::Name) => tr("Type a name (up to 32 letters)", "Введите имя (до 32 букв)").into(),
        JoinError::Refused(Refusal::Protocol(v)) => format!("{} ({v})", tr("The host has another version of Tramo", "У хоста другая версия Tramo")),
    }
}

/// The bytes of the parts a message carries.
fn msg_bytes(m: &Msg) -> u64 {
    match m {
        Msg::Applied { .. } | Msg::Rejected { .. } => m.part_bytes(),
        _ => 0,
    }
}
