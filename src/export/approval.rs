//! May a map be passed on, with everything in its package? The same answer the game's multiplayer
//! gives (openOMSI's `omsi-lan`, `mods/guard.rs`): a folder may go when its author says so in its
//! `openomsi-share.txt`, and never when it holds a protected model, a file of a paid add-on from
//! Steam or of OMSI 2 itself, a mark not to share it, or a file of a pack its publisher keeps.
//!
//! The rules look at a list of files, so the map before it is packed and a finished package from
//! somebody else are judged alike. What a package says of itself counts for nothing here but its
//! authors' files, which are statements and no proofs: whoever approves a map still has to know
//! who sent it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use omsi_cfg::share_permission::{self, Statement};
use omsi_cfg::steam_dlc::Paid;
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use crate::i18n::tr;

/// The list in the package: what is in it, from whom, and what it needs.
pub const LIST: &str = "tramo-package.json";
const NOSHARE: [&str; 3] = ["openomsi-noshare.txt", "noshare", "noshare.txt"];
const TOPS: [&str; 14] = ["maps", "sceneryobjects", "splines", "vehicles", "trains", "humans", "fonts", "texture", "money", "ticketpacks", "scripts", "sounds", "plugins", "weather"];
const PROGRAMS: [&str; 12] = ["exe", "dll", "bat", "cmd", "com", "msi", "ps1", "scr", "vbs", "jar", "lnk", "reg"];
const CODE: [&str; 2] = ["lua", "oop"];

/// The folder a file belongs to as a whole, as the game takes it (lower case, `/`).
pub fn group_of(rel: &str) -> String {
    let parts: Vec<String> = rel.split(['/', '\\']).filter(|p| !p.is_empty()).map(str::to_lowercase).collect();
    let top = parts.first().map(String::as_str).unwrap_or("");
    let n = if of_its_own(top) && parts.len() > 2 { 2 } else { parts.len().saturating_sub(1).max(1) };
    parts[..n.min(parts.len())].join("/")
}

/// Folders whose subfolders each need their own author's word.
fn of_its_own(top: &str) -> bool {
    matches!(top, "maps" | "vehicles" | "trains" | "sceneryobjects" | "splines")
}

/// `rel` cut down to its group, as it is spelled there.
fn spelled(rel: &str) -> String {
    let n = group_of(rel).split('/').count();
    rel.split(['/', '\\']).filter(|p| !p.is_empty()).take(n).collect::<Vec<_>>().join("\\")
}

/// Why a folder may not be passed on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    Protected(String),
    Paid(String),
    Omsi,
    NoShare,
    Publisher(String),
    /// Its author's file is there and does not say yes.
    SaidNo,
    /// Nobody said anything.
    NoWord,
}

impl Why {
    pub fn text(&self) -> String {
        match self {
            Why::Protected(f) => format!("{}: {f}", tr("a protected model (paid mod)", "защищённая модель (платный мод)")),
            Why::Paid(f) => format!("{}: {f}", tr("part of a paid add-on from Steam", "часть платного дополнения из Steam")),
            Why::Omsi => tr("part of OMSI 2 itself", "часть самой OMSI 2").into(),
            Why::NoShare => tr("its author marked it as not to be shared", "автор запретил им делиться").into(),
            Why::Publisher(f) => format!("{}: {f}", tr("its publisher keeps it", "издатель не разрешает передавать")),
            Why::SaidNo => tr("its author has not allowed it", "автор не дал разрешения").into(),
            Why::NoWord => tr("no word from its author", "автор ничего не сказал").into(),
        }
    }

    fn code(&self) -> &'static str {
        match self {
            Why::Protected(_) => "protected",
            Why::Paid(_) => "paid_addon",
            Why::Omsi => "omsi2",
            Why::NoShare => "noshare",
            Why::Publisher(_) => "publisher",
            Why::SaidNo => "not_allowed",
            Why::NoWord => "no_word",
        }
    }
}

/// One folder of the package, judged.
#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    pub name: String,
    pub files: usize,
    pub bytes: u64,
    pub kept: Option<Why>,
    pub author: String,
    pub link: String,
}

/// What the rules need to know of a file.
pub struct Item {
    pub rel: String,
    pub bytes: u64,
    /// Its first bytes.
    pub head: Vec<u8>,
    pub sha256: String,
    pub paid: bool,
}

/// What this computer knows: the paid add-ons, and the packs whose publisher keeps them.
pub struct Known {
    paid: std::sync::Arc<Paid>,
    publisher: HashMap<String, bool>,
}

impl Known {
    pub fn here() -> Known {
        let mut publisher: HashMap<String, bool> = HashMap::new();
        for root in omsi_cfg::content_roots().into_iter().filter(|r| r.join("Publishers.json").is_file()) {
            match omsi_cfg::publisher::Catalog::load(&root) {
                Ok(c) => {
                    for e in c.entries {
                        for sha in [e.source_sha256, e.output_sha256] {
                            *publisher.entry(sha.to_ascii_lowercase()).or_default() |= e.protected || !e.redistribution;
                        }
                    }
                }
                Err(e) => log::warn!("publisher packs of {}: {e}", root.display()),
            }
        }
        Known { paid: Paid::installed(), publisher }
    }

    #[cfg(test)]
    pub fn with(paid: Paid) -> Known {
        Known { paid: std::sync::Arc::new(paid), publisher: HashMap::new() }
    }

    /// Is this file of the installation one of a paid add-on?
    pub fn is_paid(&self, rel: &str) -> bool {
        self.paid.names(rel)
    }
}

/// The folders of `items`, each with whether it may be passed on. `words`: the authors' files by
/// folder (`group_of`); `mine`: the folders the person at the screen says are theirs.
pub fn judge(items: &[Item], words: &HashMap<String, Statement>, mine: &BTreeSet<String>, known: &Known) -> BTreeMap<String, Folder> {
    let mut out: BTreeMap<String, Folder> = BTreeMap::new();
    let mut unsaid: BTreeSet<String> = BTreeSet::new();
    for i in items {
        let g = group_of(&i.rel);
        let f = out.entry(g.clone()).or_insert_with(|| Folder { name: spelled(&i.rel), files: 0, bytes: 0, kept: None, author: String::new(), link: String::new() });
        f.files += 1;
        f.bytes += i.bytes;
        let name = i.rel.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
        let why = if known.publisher.get(&i.sha256) == Some(&true) {
            Some(Why::Publisher(i.rel.clone()))
        } else if i.paid || known.paid.names(&i.rel) {
            Some(Why::Paid(i.rel.clone()))
        } else if name.ends_with(".o3d") && omsi_o3d::is_protected(&i.head) {
            Some(Why::Protected(i.rel.clone()))
        } else if NOSHARE.contains(&name.as_str()) {
            Some(Why::NoShare)
        } else if known.paid.is_base(&i.rel) {
            Some(Why::Omsi)
        } else {
            None
        };
        if f.kept.is_none() {
            f.kept = why;
        }
        if known.publisher.get(&i.sha256) != Some(&false) {
            unsaid.insert(g);
        }
    }
    // (a folder that is kept back speaks for nothing else either)
    let speaks: Vec<&Statement> = words.iter().filter(|(g, w)| w.share && out.get(*g).is_none_or(|f| f.kept.is_none())).map(|(_, w)| w).collect();
    for (g, f) in out.iter_mut() {
        if let Some(w) = words.get(g) {
            f.author = w.author.clone();
            f.link = w.link.clone();
        }
        if f.kept.is_some() || !unsaid.contains(g) {
            continue;
        }
        let said = words.get(g);
        let covered = || items.iter().filter(|i| group_of(&i.rel) == *g).all(|i| known.publisher.get(&i.sha256) == Some(&false) || speaks.iter().any(|w| w.also_covers(&i.rel)));
        if said.is_some_and(|w| w.share) || (said.is_none() && mine.contains(g)) || covered() {
            continue;
        }
        f.kept = Some(if said.is_some() { Why::SaidNo } else { Why::NoWord });
    }
    out
}

fn head(p: &Path) -> Vec<u8> {
    let mut b = Vec::new();
    let _ = std::fs::File::open(p).and_then(|f| f.take(8).read_to_end(&mut b));
    b
}

fn sha_of(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        match f.read(&mut buf)? {
            0 => break,
            n => h.update(&buf[..n]),
        }
    }
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// The disk's folder of a file's group.
pub fn folder_on_disk(rel: &str, file: &Path) -> Option<PathBuf> {
    let depth = rel.split(['/', '\\']).filter(|p| !p.is_empty()).count();
    let mut d = file.to_path_buf();
    for _ in 0..depth.saturating_sub(group_of(rel).split('/').count()) {
        d = d.parent()?.to_path_buf();
    }
    Some(d)
}

/// The authors' files of the folders these files are in, and the marks not to share them: both
/// where they lie on the disk.
pub fn papers(files: &BTreeMap<String, PathBuf>) -> Vec<(String, PathBuf)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (rel, p) in files {
        if !seen.insert(group_of(rel)) {
            continue;
        }
        let Some(dir) = folder_on_disk(rel, p) else { continue };
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.eq_ignore_ascii_case(share_permission::FILE) || NOSHARE.contains(&n.to_lowercase().as_str()) {
                out.push((format!("{}/{n}", spelled(rel).replace('\\', "/")), e.path()));
            }
        }
    }
    out
}

/// The files of a map before it is packed, judged.
pub fn judge_files(files: &BTreeMap<String, PathBuf>, mine: &BTreeSet<String>, known: &Known) -> BTreeMap<String, Folder> {
    let mut words = HashMap::new();
    let items: Vec<Item> = files
        .iter()
        .map(|(rel, p)| {
            if let Some(w) = word_in(rel, p) {
                words.insert(group_of(rel), w);
            }
            Item {
                rel: rel.clone(),
                bytes: std::fs::metadata(p).map(|m| m.len()).unwrap_or(0),
                head: if rel.to_lowercase().ends_with(".o3d") { head(p) } else { Vec::new() },
                sha256: if known.publisher.is_empty() { String::new() } else { sha_of(p).unwrap_or_default() },
                paid: known.paid.has(rel, p),
            }
        })
        .collect();
    judge(&items, &words, mine, known)
}

/// The author's statement if `rel` is that file, in the folder it speaks for.
fn word_in(rel: &str, p: &Path) -> Option<Statement> {
    is_word(rel).then(|| std::fs::read(p).ok().map(|b| Statement::parse(&b)))?
}

fn is_word(rel: &str) -> bool {
    rel.rsplit_once(['/', '\\']).is_some_and(|(d, n)| n.eq_ignore_ascii_case(share_permission::FILE) && d.replace('\\', "/").to_lowercase() == group_of(rel))
}

/// Write the author's word into the map's folder and the ones that are theirs. A folder's own
/// `openomsi-share.txt` is never changed, but the map's gets a line for each loose file (a font, a
/// ground picture) the author says is theirs too.
pub fn write_words(files: &BTreeMap<String, PathBuf>, map: &str, mine: &BTreeSet<String>, author: &str, link: &str) -> std::io::Result<()> {
    let map = group_of(map);
    let mut also: Vec<String> = Vec::new();
    let mut own: BTreeMap<String, PathBuf> = BTreeMap::new();
    for (rel, p) in files {
        let g = group_of(rel);
        if !mine.contains(&g) {
            continue;
        }
        if of_its_own(g.split('/').next().unwrap_or("")) {
            if let (false, Some(d)) = (own.contains_key(&g), folder_on_disk(rel, p)) {
                own.insert(g, d);
            }
        } else if rel.contains('/') {
            also.push(rel.clone());
        }
    }
    let text = |also: &[String]| {
        let mut s = String::from("# May this be passed on to other players? Read by openOMSI and Tramo.\r\nshare  = yes\r\n");
        for (k, v) in [("author", share_permission::clean_name(author)), ("link  ", share_permission::clean_link(link))] {
            if !v.is_empty() {
                s.push_str(&format!("{k} = {v}\r\n"));
            }
        }
        for a in also {
            s.push_str(&format!("also   = {a}\r\n"));
        }
        s
    };
    for (g, dir) in &own {
        if share_permission::file_in(dir).is_none() {
            std::fs::write(dir.join(share_permission::FILE), text(if *g == map { &also } else { &[] }))?;
        }
    }
    // (a map that has its word already: only what it does not name yet)
    if let Some((_, p)) = files.iter().find(|(r, _)| is_word(r) && group_of(r) == map) {
        let had = std::fs::read(p)?;
        let w = Statement::parse(&had);
        let more: String = also.iter().filter(|a| !w.also_covers(a)).map(|a| format!("also   = {a}\r\n")).collect();
        if w.share && !more.is_empty() {
            let mut t = String::from_utf8_lossy(&had).trim_end().to_string();
            t.push_str("\r\n");
            t.push_str(&more);
            std::fs::write(p, t)?;
        }
    }
    Ok(())
}

/// The list in a package.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct List {
    pub format: u32,
    pub made_with: String,
    /// `maps/<folder>`.
    pub map: String,
    pub name: String,
    pub author: String,
    pub link: String,
    /// The folders in the package.
    pub folders: Vec<ListFolder>,
    /// What the map uses and the package leaves out: it has to be installed by hand.
    pub left_out: Vec<ListFolder>,
    /// The installation's folders the map uses, and how many of their files.
    pub needs: BTreeMap<String, usize>,
    /// Those of them with files of paid add-ons from Steam.
    pub paid_addons: Vec<String>,
    pub missing: Vec<String>,
    /// Every file: its size and SHA-256.
    pub files: BTreeMap<String, ListFile>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ListFolder {
    pub folder: String,
    pub files: usize,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
}

impl From<&Folder> for ListFolder {
    fn from(f: &Folder) -> ListFolder {
        ListFolder { folder: f.name.clone(), files: f.files, bytes: f.bytes, author: f.author.clone(), link: f.link.clone(), why: f.kept.as_ref().map(|w| w.code().to_string()).unwrap_or_default() }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListFile {
    pub bytes: u64,
    pub sha256: String,
}

/// What speaks against a package besides its folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// No map in it, or more than one.
    NoMap,
    /// A path that leads out of the content folder, or into none of its folders.
    Place(String),
    /// A program.
    Program(String),
    /// Two files of one name.
    Twice(String),
    /// Not as the package's list has it.
    Changed(String),
    NotListed(String),
    Gone(String),
}

impl Problem {
    pub fn text(&self) -> String {
        match self {
            Problem::NoMap => tr("There must be exactly one map in the package", "В пакете должна быть ровно одна карта").into(),
            Problem::Place(f) => format!("{}: {f}", tr("A file in a place where none belongs", "Файл не на своём месте")),
            Problem::Program(f) => format!("{}: {f}", tr("A program in the package", "Программа в пакете")),
            Problem::Twice(f) => format!("{}: {f}", tr("The same file twice", "Файл записан дважды")),
            Problem::Changed(f) => format!("{}: {f}", tr("Changed after the export", "Изменено после экспорта")),
            Problem::NotListed(f) => format!("{}: {f}", tr("Added after the export", "Добавлено после экспорта")),
            Problem::Gone(f) => format!("{}: {f}", tr("Taken out after the export", "Убрано после экспорта")),
        }
    }
}

/// A finished package, looked through.
#[derive(Debug, Default)]
pub struct Checked {
    pub name: String,
    pub map: String,
    pub folders: Vec<Folder>,
    pub problems: Vec<Problem>,
    /// Scripts in it: allowed, and worth reading before the map is approved.
    pub code: Vec<String>,
    pub files: usize,
    pub bytes: u64,
    /// It has Tramo's list, so what was changed since is known.
    pub listed: bool,
    pub left_out: Vec<String>,
    pub sha256: String,
}

impl Checked {
    /// May it be passed on as it is?
    pub fn approved(&self) -> bool {
        self.problems.is_empty() && self.folders.iter().all(|f| f.kept.is_none())
    }
}

/// No map is this large; a package that unpacks to more was made to fill a disk.
const UNPACKED_MAX: u64 = 40 << 30;
/// A list or an author's file is not longer than this, nor a model.
const READ_MAX: u64 = 256 << 20;

/// Look through a package: every file is read, nothing is unpacked.
pub fn check_package(path: &Path, known: &Known) -> anyhow::Result<Checked> {
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(path)?))?;
    let mut c = Checked { sha256: sha_of(path)?, ..Default::default() };
    let mut items = Vec::new();
    let mut words = HashMap::new();
    let mut maps = BTreeSet::new();
    let mut found: BTreeMap<String, ListFile> = BTreeMap::new();
    let mut list: Option<List> = None;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let rel = f.name()?.replace('\\', "/");
        let low = rel.to_lowercase();
        let parts: Vec<&str> = low.split('/').collect();
        let safe = !parts.iter().any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains(':') || p.ends_with([' ', '.']));
        let (paper, e) = (low == LIST || low == "readme.txt", low.rsplit('.').next().unwrap_or("").to_string());
        if !paper && (!safe || parts.len() < 2 || !TOPS.contains(&parts[0])) {
            c.problems.push(Problem::Place(rel.clone()));
        }
        // (read once, and only as much kept as the rules look at)
        let keep = paper || low.ends_with(".o3d") || is_word(&rel);
        let mut hash = sha2::Sha256::new();
        let (mut data, mut n, mut buf) = (Vec::new(), 0u64, vec![0u8; 1 << 16]);
        loop {
            let k = f.read(&mut buf)?;
            if k == 0 {
                break;
            }
            n += k as u64;
            c.bytes += k as u64;
            anyhow::ensure!(c.bytes <= UNPACKED_MAX, "{}", tr("The package is too large", "Пакет слишком большой"));
            hash.update(&buf[..k]);
            if keep && n <= READ_MAX {
                data.extend_from_slice(&buf[..k]);
            }
        }
        if low == LIST {
            list = serde_json::from_slice(&data).ok();
            continue;
        }
        if paper {
            continue;
        }
        let sha256 = hex(&hash.finalize());
        if found.insert(low.clone(), ListFile { bytes: n, sha256: sha256.clone() }).is_some() {
            c.problems.push(Problem::Twice(rel.clone()));
        }
        if PROGRAMS.contains(&e.as_str()) {
            c.problems.push(Problem::Program(rel.clone()));
        }
        if CODE.contains(&e.as_str()) {
            c.code.push(rel.clone());
        }
        if parts[0] == "maps" && parts.len() == 3 && parts[2] == "global.cfg" {
            maps.insert(rel.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default());
        }
        if is_word(&rel) {
            words.insert(group_of(&rel), Statement::parse(&data));
        }
        c.files += 1;
        items.push(Item { paid: low.ends_with(".o3d") && known.paid.is(&data), head: data.into_iter().take(8).collect(), rel, bytes: n, sha256 });
    }
    if maps.len() == 1 {
        c.map = maps.pop_first().unwrap_or_default();
    } else {
        c.problems.push(Problem::NoMap);
    }
    if let Some(l) = list {
        c.listed = true;
        c.name = l.name;
        c.left_out = l.left_out.into_iter().map(|f| f.folder).collect();
        let told: BTreeMap<String, ListFile> = l.files.into_iter().map(|(k, v)| (k.to_lowercase(), v)).collect();
        for (rel, is) in &found {
            match told.get(rel) {
                None => c.problems.push(Problem::NotListed(rel.clone())),
                Some(was) if was != is => c.problems.push(Problem::Changed(rel.clone())),
                _ => {}
            }
        }
        c.problems.extend(told.keys().filter(|k| !found.contains_key(*k)).map(|k| Problem::Gone(k.clone())));
    }
    if c.name.is_empty() {
        c.name = c.map.rsplit('/').next().unwrap_or("").to_string();
    }
    c.folders = judge(&items, &words, &BTreeSet::new(), known).into_values().collect();
    Ok(c)
}
