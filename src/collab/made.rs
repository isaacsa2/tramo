//! The files the editor makes while it builds (junctions, road types, marks, buildings drawn
//! here): a road drawn by one person ends in a junction nobody else has the file of, so those
//! go to the others with the edit.
//!
//! Only what this editor made, below `Sceneryobjects\openMapper` and `Splines\openMapper`: an
//! imported model or a mod's object is somebody's work and is never sent (the window names
//! what is missing instead). And what comes is only written there, never over a file that was
//! there before the session.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use openmapper_collab::MadeFile;

use crate::doc::{Document, TileKey};
use crate::install::Roots;

const ROOTS: [&str; 2] = ["sceneryobjects\\openmapper\\", "splines\\openmapper\\"];
/// The kinds of files such an object or road is made of.
const KINDS: [&str; 11] = ["sco", "sli", "x", "o3d", "cfg", "surf", "bmp", "png", "jpg", "tga", "dds"];
/// How often the files sent are looked at again (a road type made wider keeps its name).
const LOOK_AGAIN: Duration = Duration::from_secs(2);
/// The most of them in one message (the host reads no more than 64 MiB of a guest's), and the
/// largest one sent.
const MESSAGE: usize = 24 << 20;
const LARGEST: usize = 24 << 20;

type Stamp = (u64, Option<SystemTime>);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Here {
    /// This editor's own, as it was sent.
    Mine(Stamp),
    /// It came with the session, as it was written: a newer one takes its place.
    Came(Stamp),
    /// Another one of that name was here before: it stays, and is not sent.
    Own,
}

#[derive(Default)]
pub struct Made {
    files: HashMap<String, (PathBuf, Here)>,
    /// The objects and roads whose files were gathered.
    gathered: HashSet<String>,
    looked: Option<Instant>,
    /// Files that came and stand in another form here already (told once each).
    pub kept: Vec<String>,
}

fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()))
}

/// Whether a file is one this editor made, by its path from the content folder: also what is
/// taken from others, so it is held to plain names.
pub fn is_made(rel: &str) -> bool {
    let low = rel.replace('/', "\\").to_lowercase();
    let plain = |part: &str| !part.trim().is_empty() && !part.starts_with('.') && !part.ends_with(['.', ' ']) && !part.contains([':', '*', '?', '"', '<', '>', '|']) && !part.chars().any(char::is_control) && !device(part);
    ROOTS.iter().any(|r| low.starts_with(r)) && !low.contains("\\openmapper\\imported\\") && low.len() < 240 && low.split('\\').all(plain) && low.rsplit_once('.').is_some_and(|(_, e)| KINDS.contains(&e))
}

/// Names Windows keeps for devices, with any ending.
fn device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").trim_end();
    matches!(stem, "con" | "prn" | "aux" | "nul") || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit()))
}

impl Made {
    /// What of these tiles' files the session does not have yet (None: every tile), and what
    /// changed of the ones it has; in bundles, each for one message.
    pub fn news(&mut self, doc: &Document, roots: &Roots, tiles: Option<&[TileKey]>) -> Vec<Vec<MadeFile>> {
        let mut tops: BTreeSet<String> = BTreeSet::new();
        let mut add = |t: &crate::doc::TileDoc| tops.extend(crate::presets::files_of(&t.tile).into_iter().filter(|f| is_made(f)));
        match tiles {
            None => doc.tiles.values().for_each(&mut add),
            Some(k) => k.iter().filter_map(|k| doc.tiles.get(k)).for_each(&mut add),
        }
        tops.retain(|t| !self.gathered.contains(&t.to_lowercase()));
        let mut go: Vec<(String, PathBuf)> = Vec::new();
        for top in tops {
            let files = crate::export::files_of(&top, roots);
            // (not written yet: looked for again with the next edit)
            if files.is_empty() {
                continue;
            }
            self.gathered.insert(top.to_lowercase());
            go.extend(files.into_iter().filter(|(rel, _)| is_made(rel) && !self.files.contains_key(&rel.to_lowercase())));
        }
        if self.looked.is_none_or(|t| t.elapsed() > LOOK_AGAIN) {
            self.looked = Some(Instant::now());
            for (rel, (path, here)) in &self.files {
                if let (Here::Mine(was) | Here::Came(was), Some(now)) = (here, stamp(path)) {
                    if *was != now {
                        go.push((rel.clone(), path.clone()));
                        // (what it is made of may be other files now)
                        self.gathered.remove(rel);
                    }
                }
            }
        }
        go.sort();
        go.dedup();
        let mut out: Vec<Vec<MadeFile>> = Vec::new();
        let mut room = 0;
        for (rel, path) in go {
            let (Some(at), Ok(data)) = (stamp(&path), std::fs::read(&path)) else { continue };
            self.files.insert(rel.to_lowercase(), (path, Here::Mine(at)));
            if data.len() > LARGEST {
                log::warn!("multiplayer: {rel} is too big to send");
                continue;
            }
            if data.len() > room {
                out.push(Vec::new());
                room = MESSAGE;
            }
            room -= data.len();
            if let Some(b) = out.last_mut() {
                b.push(MadeFile { name: rel, data: Some(data) });
            }
        }
        out
    }

    /// Files of the others into the content folder: those written.
    pub fn take(&mut self, files: Vec<MadeFile>, content: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for f in files {
            let (Some(data), true) = (f.data, is_made(&f.name)) else {
                log::warn!("multiplayer: a file that is not one of the editor's own was not taken");
                continue;
            };
            let key = f.name.replace('/', "\\").to_lowercase();
            let path = crate::doc::safe::own_path(content, &f.name);
            if let Some(there) = stamp(&path) {
                let same = there.0 == data.len() as u64 && std::fs::read(&path).is_ok_and(|b| b == data);
                if same {
                    self.files.entry(key).or_insert((path, Here::Mine(there)));
                    continue;
                }
                if self.files.get(&key).is_none_or(|(_, h)| *h != Here::Came(there)) {
                    if self.files.insert(key, (path, Here::Own)).is_none_or(|(_, h)| h != Here::Own) {
                        self.kept.push(f.name);
                    }
                    continue;
                }
            }
            let written = path.parent().map(std::fs::create_dir_all).transpose().and_then(|_| crate::doc::safe::write_atomic(&path, &data));
            match written {
                Ok(()) => {
                    let at = stamp(&path).unwrap_or((data.len() as u64, None));
                    self.files.insert(key, (path.clone(), Here::Came(at)));
                    out.push(path);
                }
                Err(e) => log::warn!("multiplayer: {} could not be written: {e}", path.display()),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A triangle whose texture only the mesh itself names, as in the junctions we make.
    const MESH: &str = "xof 0303txt 0032\nMesh m {\n 3;\n 0.0;0.0;0.0;,\n 1.0;0.0;0.0;,\n 0.0;1.0;0.0;;\n 1;\n 3;0,1,2;;\n MeshMaterialList {\n  1;\n  1;\n  0;\n  Material {\n   1.0;1.0;1.0;1.0;;\n   0.0;\n   0.0;0.0;0.0;;\n   0.0;0.0;0.0;;\n   TextureFilename {\n    \"road.bmp\";\n   }\n  }\n }\n}\n";

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tramo-made-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn file(name: &str, data: &[u8]) -> MadeFile {
        MadeFile { name: name.into(), data: Some(data.to_vec()) }
    }

    #[test]
    fn only_what_the_editor_made_goes_and_comes() {
        for ok in ["Sceneryobjects\\openMapper\\Town\\junction_1.sco", "Splines/openMapper/Avenue.sli", "Sceneryobjects\\openMapper\\Town\\texture\\a.bmp.cfg"] {
            assert!(is_made(ok), "{ok}");
        }
        for no in [
            "Sceneryobjects\\Generic\\a.sco",
            "Sceneryobjects\\openMapper\\Imported\\House\\House.sco",
            "Sceneryobjects\\openMapper\\..\\Generic\\a.sco",
            "Sceneryobjects\\openMapper\\a.exe",
            "Sceneryobjects\\openMapper\\a.sco:x.bmp",
            "Sceneryobjects\\openMapper\\\\a.sco",
            "Splines\\openMapper\\con.sli",
            "Splines\\openMapper\\lpt1.x\\a.sli",
            "Splines\\openMapper\\a \\b.sli",
            "C:\\Splines\\openMapper\\a.sli",
            "Vehicles\\openMapper\\a.bmp",
        ] {
            assert!(!is_made(no), "{no}");
        }
    }

    #[test]
    fn what_was_here_before_is_never_written_over() {
        let d = dir("keep");
        let road = "Splines\\openMapper\\Avenue.sli";
        let path = d.join("Splines").join("openMapper").join("Avenue.sli");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"mine").unwrap();
        let mut m = Made::default();
        assert!(m.take(vec![file(road, b"theirs")], &d).is_empty());
        assert!(m.take(vec![file(road, b"theirs, wider")], &d).is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");
        // (told once)
        assert_eq!(m.kept.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_came_is_replaced_by_a_newer_one_unless_it_was_changed_here() {
        let d = dir("newer");
        let road = "Splines\\openMapper\\Avenue.sli";
        let mut m = Made::default();
        let w = m.take(vec![file(road, b"one"), file("Splines\\openMapper\\..\\x.sli", b"no")], &d);
        assert_eq!(w.len(), 1);
        assert_eq!(m.take(vec![file(road, b"two!")], &d), w);
        assert_eq!(std::fs::read(&w[0]).unwrap(), b"two!");
        std::fs::write(&w[0], b"changed here").unwrap();
        assert!(m.take(vec![file(road, b"three")], &d).is_empty());
        assert_eq!(std::fs::read(&w[0]).unwrap(), b"changed here");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_junction_goes_with_its_mesh_and_texture_once() {
        let d = dir("goes");
        let at = d.join("Sceneryobjects").join("openMapper").join("Town");
        std::fs::create_dir_all(at.join("model")).unwrap();
        std::fs::write(at.join("j.sco"), "[friendlyname]\r\nJ\r\n\r\n[mesh]\r\nj.x\r\n").unwrap();
        std::fs::write(at.join("model").join("j.x"), MESH).unwrap();
        std::fs::create_dir_all(at.join("texture")).unwrap();
        std::fs::write(at.join("texture").join("road.bmp"), "BM").unwrap();
        std::fs::write(at.join("other.sco"), "").unwrap();
        let roots = Roots { omsi: d.clone(), content: d.clone() };
        let mut doc = crate::selection::tests::flat_map(1);
        crate::selection::tests::add_object(&mut doc, (0, 0), 50, 1.0, 1.0);
        doc.tiles.get_mut(&(0, 0)).unwrap().tile.objects.last_mut().unwrap().file = "Sceneryobjects\\openMapper\\Town\\j.sco".into();
        let mut m = Made::default();
        let names = |v: Vec<Vec<MadeFile>>| v.into_iter().flatten().map(|f| f.name.rsplit('\\').next().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(names(m.news(&doc, &roots, None)), ["j.sco", "j.x", "road.bmp"]);
        assert!(m.news(&doc, &roots, None).is_empty());
        // (made anew under its name: it goes again)
        std::fs::write(at.join("model").join("j.x"), format!("{MESH}\n")).unwrap();
        m.looked = None;
        assert_eq!(names(m.news(&doc, &roots, Some(&[]))), ["j.x"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
