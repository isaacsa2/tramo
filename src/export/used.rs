//! Which files of a pack an object or a road really uses. A pack of three hundred houses is not
//! handed on for the one house that stands on the map.
//!
//! Found the careful way round: every text file the object leads to is read for names, and a file
//! of the pack that is named there comes along, with what belongs beside it (a texture's PBR maps
//! and its season's and night pictures). A script can put a picture's name together itself, so
//! where one is at work, or the map's labels choose the picture, all the pictures come. A file too
//! many does no harm; one too few is a white house.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

const PICTURES: [&str; 8] = ["bmp", "jpg", "jpeg", "png", "dds", "tga", "tif", "webp"];
const MESHES: [&str; 6] = ["o3d", "x", "obj", "gltf", "glb", "stl"];
/// Files with no names of others in them.
const PLAIN: [&str; 9] = ["wav", "ogg", "mp3", "flac", "oop", "dll", "exe", "ttf", "surface"];
/// Larger than any configuration or script.
const TEXT_MAX: u64 = 8 << 20;

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// What a file is found by: a picture and a mesh without their ending (the game takes `x.dds`
/// where `x.bmp` is named), any other by its whole name.
fn key(name: &str) -> String {
    let name = name.rsplit(['\\', '/']).next().unwrap_or(name).trim().to_lowercase();
    let (stem, e) = name.rsplit_once('.').unwrap_or((&name, ""));
    match e {
        e if PICTURES.contains(&e) => format!("picture:{stem}"),
        e if MESHES.contains(&e) => format!("mesh:{stem}"),
        _ => name,
    }
}

/// The files of one pack (`Sceneryobjects\<pack>`).
#[derive(Default)]
struct Pack {
    all: Vec<PathBuf>,
    by_key: HashMap<String, Vec<usize>>,
    /// (name in lower case, its place in `all`), sorted.
    by_name: Vec<(String, usize)>,
}

impl Pack {
    fn read(dir: &Path) -> Pack {
        let mut p = Pack::default();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let f = e.path();
                if f.is_dir() {
                    stack.push(f);
                } else {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    p.by_key.entry(key(&name)).or_default().push(p.all.len());
                    p.by_name.push((name, p.all.len()));
                    p.all.push(f);
                }
            }
        }
        p.by_name.sort();
        p
    }

    /// The files whose name begins so.
    fn starting(&self, with: &str) -> impl Iterator<Item = (&str, &PathBuf)> {
        let from = self.by_name.partition_point(|(n, _)| n.as_str() < with);
        let with = with.to_string();
        self.by_name[from..].iter().take_while(move |(n, _)| n.starts_with(&with)).map(|(n, i)| (n.as_str(), &self.all[*i]))
    }

    /// The files of this key: those below `near` where there are any, else the whole pack's.
    fn find(&self, k: &str, near: &Path) -> Vec<&PathBuf> {
        let all: Vec<&PathBuf> = self.by_key.get(k).into_iter().flatten().map(|i| &self.all[*i]).collect();
        let own: Vec<&PathBuf> = all.iter().copied().filter(|p| p.starts_with(near)).collect();
        if own.is_empty() { all } else { own }
    }
}

/// Every name a line of a configuration or a script may hold: the line, what stands in quotes,
/// and its words.
fn names(line: &str) -> Vec<&str> {
    let line = line.trim();
    let mut v = vec![line, line.split('\t').next().unwrap_or("").trim()];
    v.extend(line.split(['"', '\'']).map(str::trim));
    v.extend(line.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '=' | '(' | ')' | ',' | ';' | '<' | '>')));
    v.retain(|n| (3..=260).contains(&n.len()) && n.contains('.'));
    v.sort_unstable();
    v.dedup();
    v
}

/// The terms and the credits of a pack: they go wherever its files go.
fn about(name: &str) -> bool {
    let n = name.to_lowercase();
    let text = [".txt", ".pdf", ".rtf", ".md", ".doc", ".docx", ".odt", ".html"].iter().any(|e| n.ends_with(e)) || !n.contains('.');
    n == omsi_cfg::share_permission::FILE || (text && ["readme", "read me", "licen", "copying", "copyright", "credit", "about", "terms", "leia", "lies", "lisez", "leggi", "czytaj", "прочти", "authors"].iter().any(|w| n.contains(w)))
}

#[derive(Default)]
pub struct Used {
    packs: HashMap<PathBuf, Pack>,
    /// (a file, the folder of the object that led to it: names mean the files nearest to it)
    seen: HashSet<(PathBuf, PathBuf)>,
}

impl Used {
    /// The files `start` (an object or a road of the pack in `pack_dir`) leads to, itself among
    /// them, and the files outside the pack it names by a path. What was found for another object
    /// already is not told again.
    pub fn of(&mut self, start: &Path, pack_dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let near = start.parent().unwrap_or(pack_dir).to_path_buf();
        let first = !self.packs.contains_key(pack_dir);
        let pack = self.packs.entry(pack_dir.to_path_buf()).or_insert_with(|| Pack::read(pack_dir));
        let (mut out, mut outside) = (Vec::new(), BTreeSet::new());
        let mut todo = vec![start.to_path_buf()];
        if first {
            // (its papers)
            todo.extend(pack.all.iter().filter(|p| p.file_name().is_some_and(|n| about(&n.to_string_lossy()))).cloned());
        }
        let (mut pictures, mut all_pictures) = (false, false);
        loop {
            let Some(p) = todo.pop() else {
                if !std::mem::take(&mut pictures) || all_pictures {
                    break;
                }
                all_pictures = true;
                todo.extend(pack.all.iter().filter(|q| q.starts_with(&near) && PICTURES.contains(&ext(q).as_str())).cloned());
                continue;
            };
            if !self.seen.insert((p.clone(), near.clone())) {
                continue;
            }
            out.push(p.clone());
            let e = ext(&p);
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let name = p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let picture = PICTURES.contains(&e.as_str());
            // what lies beside it under its name: `house.lua`, `wall_nn.dds`, `wall.bmp.cfg`
            todo.extend(pack.starting(&format!("{stem}.")).filter(|(_, q)| q.parent() == p.parent()).map(|(_, q)| q.clone()));
            todo.extend(pack.starting(&format!("{name}.")).filter(|(_, q)| q.parent() == p.parent()).map(|(_, q)| q.clone()));
            if picture {
                todo.extend(pack.starting(&format!("{stem}_")).filter(|(_, q)| (q.starts_with(&near) || q.parent() == p.parent()) && PICTURES.contains(&ext(q).as_str())).map(|(_, q)| q.clone()));
                // (its pictures for the seasons and the night have the same name in folders of theirs)
                todo.extend(pack.find(&key(&name), &near).into_iter().cloned());
                continue;
            }
            if MESHES.contains(&e.as_str()) {
                if let Ok(m) = omsi_o3d::load_mesh(&p) {
                    for t in m.materials.iter().map(|m| m.texture.as_str()).filter(|t| !t.trim().is_empty()) {
                        todo.extend(pack.find(&key(t), &near).into_iter().cloned());
                    }
                }
                continue;
            }
            if PLAIN.contains(&e.as_str()) || std::fs::metadata(&p).map(|m| m.len() > TEXT_MAX).unwrap_or(true) {
                pictures |= e == "oop";
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let text = omsi_cfg::decode_text(&bytes);
            let low = text.to_lowercase();
            pictures |= ["osc", "lua", "html", "htm", "js", "css"].contains(&e.as_str()) || ["freetex", "[ctc", "[usetexture", "[scripttexture", "[htmltexture"].iter().any(|k| low.contains(k));
            for n in text.lines().flat_map(names) {
                todo.extend(pack.find(&key(n), &near).into_iter().cloned());
                if n.contains(['\\', '/']) && !n.contains("://") {
                    let q = omsi_cfg::resolve_path(p.parent().unwrap_or(&near), n);
                    if q.is_file() && !q.starts_with(pack_dir) {
                        outside.insert(q);
                    }
                }
            }
        }
        (out, outside.into_iter().collect())
    }

    /// How many files of the packs looked at nothing on the map leads to.
    pub fn unused(&self) -> usize {
        let seen: HashSet<&PathBuf> = self.seen.iter().map(|(p, _)| p).collect();
        self.packs.values().flat_map(|p| &p.all).filter(|p| !seen.contains(p)).count()
    }
}

/// Whether a file of a map's own folder is part of the map: not a tile it no longer lists, a copy
/// some editor kept, or what a game wrote there while it ran. `tiles`: the tile files in use
/// (lower case); `top`: the file lies where the tiles do.
pub fn of_the_map(name: &str, top: bool, tiles: &HashSet<String>) -> bool {
    let n = name.to_lowercase();
    if n.starts_with('.') || n.ends_with('~') || [".bak", ".old", ".tmp", ".orig", ".tramo-new"].iter().any(|e| n.ends_with(e) || n.ends_with(&crate::own::before(e))) {
        return false;
    }
    if ["thumbs.db", "desktop.ini", "openomsi_climate_cache.cfg", "laststn.osn"].contains(&n.as_str()) {
        return false;
    }
    if top && n.starts_with("tile_") {
        if let Some(i) = n.find(".map") {
            return tiles.contains(&n[..i + 4]);
        }
    }
    true
}
