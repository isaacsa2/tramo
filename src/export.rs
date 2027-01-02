//! Export a map for sharing: one `.zip` laid out like OMSI 2 (`maps\<folder>\…` and the
//! files of the content folder the map uses, and no others: [`used`]), with a `readme.txt` saying
//! what it is and what it needs and a list for whoever approves it ([`approval`]). Files of the
//! installation are never packed, nor a mod whose author has not allowed it: the readme lists
//! them as requirements. Dropped onto the window (or unpacked into an OMSI 2 folder) it is the
//! map again.

pub mod approval;
mod used;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::doc::Document;
use crate::install::Roots;

/// What the zip holds and what it needs.
#[derive(Debug, Default)]
pub struct Plan {
    /// (file on disk, its path in the zip with `/`).
    pub files: BTreeMap<String, PathBuf>,
    /// The installation's folders the map uses (`Sceneryobjects\Generic`), with how many
    /// of their files.
    pub stock: BTreeMap<String, usize>,
    /// The content folder's folders packed (`Sceneryobjects\Tramo\Town`).
    pub packed: BTreeSet<String>,
    /// Files the map names that are nowhere.
    pub missing: BTreeSet<String>,
    /// The installation's files the map uses that belong to a paid add-on, by their folder.
    pub paid: BTreeSet<String>,
    /// Files of packs, and of the map's own folder, that nothing uses: not packed.
    pub unused: usize,
    /// The map's folder (`maps\<folder>`).
    pub map: String,
    /// The folders packed and those kept back, once [`for_sharing`] has judged them.
    pub folders: BTreeMap<String, approval::Folder>,
}

/// Where a referenced file is.
enum Found {
    /// In the content folder (packed): its path relative to it.
    Content(PathBuf, String),
    Stock(String),
    Missing,
}

/// A path under `root`, matched without regard to case, part by part (not through openOMSI's
/// overlay, which lays the content folder over the installation).
fn find_in(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut p = root.to_path_buf();
    // (each part as the disk spells it: a disk that ignores case would give back ours)
    for part in rel.split(['\\', '/']).filter(|x| !x.is_empty() && *x != ".") {
        let found = std::fs::read_dir(&p).ok()?.flatten().map(|e| e.path()).find(|q| q.file_name().map(|f| f.to_string_lossy().eq_ignore_ascii_case(part)).unwrap_or(false));
        p = found?;
    }
    Some(p)
}

fn rel_of(p: &Path, root: &Path) -> Option<String> {
    p.strip_prefix(root).ok().map(|r| r.to_string_lossy().replace('/', "\\"))
}

/// The installation folder a stock file belongs to, for the requirements (two levels at
/// most: `Vehicles\VW_Golf_2`, `Texture`).
fn stock_folder(rel: &str) -> String {
    let parts: Vec<&str> = rel.split('\\').collect();
    parts[..(parts.len().saturating_sub(1)).clamp(1, 2)].join("\\")
}

struct Collector<'a> {
    roots: &'a Roots,
    plan: Plan,
    seen: BTreeSet<String>,
    used: used::Used,
    known: Option<&'a approval::Known>,
}

impl<'a> Collector<'a> {
    fn new(roots: &'a Roots) -> Self {
        Collector { roots, plan: Plan::default(), seen: BTreeSet::new(), used: Default::default(), known: None }
    }
}

impl Collector<'_> {
    fn locate(&self, rel: &str) -> Found {
        if let Some(p) = find_in(&self.roots.content, rel).filter(|p| p.is_file()) {
            let r = rel_of(&p, &self.roots.content).unwrap_or_else(|| rel.to_string());
            return Found::Content(p, r);
        }
        if let Some(p) = find_in(&self.roots.omsi, rel).filter(|p| p.is_file()) {
            return Found::Stock(rel_of(&p, &self.roots.omsi).unwrap_or_else(|| rel.to_string()));
        }
        Found::Missing
    }

    /// Pack one file of the content folder (`rel`: its path in it).
    fn pack(&mut self, p: &Path, rel: &str) {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // (half-written files of a save)
        if crate::own::renamed(&name).ends_with(".tramo-new") {
            return;
        }
        self.plan.files.entry(rel.replace('\\', "/")).or_insert_with(|| p.to_path_buf());
    }

    /// Pack a content folder with everything in it.
    fn pack_dir(&mut self, dir: &Path) {
        let Some(rel) = rel_of(dir, &self.roots.content) else { return };
        if !self.plan.packed.insert(rel) {
            return;
        }
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Some(r) = rel_of(&p, &self.roots.content) {
                    self.pack(&p, &r);
                }
            }
        }
    }

    /// What an object or a road of a pack uses, of its pack and beyond.
    fn pack_used(&mut self, p: &Path, r: &str) {
        let parts: Vec<&str> = r.split('\\').collect();
        let pack_dir = parts[..2].iter().fold(self.roots.content.clone(), |d, x| d.join(x));
        let (own, beyond) = self.used.of(p, &pack_dir);
        self.plan.packed.insert(parts[..2].join("\\"));
        for f in own {
            if let Some(r) = rel_of(&f, &self.roots.content) {
                self.pack(&f, &r);
            }
        }
        for f in beyond {
            if let Some(r) = rel_of(&f, &self.roots.content) {
                // (a model or script it shares with another pack brings what that uses)
                self.file(&r, true);
            } else if let Some(r) = rel_of(&f, &self.roots.omsi) {
                self.file(&r, false);
            }
        }
    }

    /// A file the map uses (relative to the game's folder); `folder`: what it needs of its pack
    /// comes along (of an object or a road the files it leads to, of a vehicle or a person the
    /// whole folder: their scripts put names together in too many ways).
    fn file(&mut self, rel: &str, folder: bool) {
        let rel = rel.trim();
        if rel.is_empty() || !self.seen.insert(rel.to_lowercase()) {
            return;
        }
        match self.locate(rel) {
            Found::Content(p, r) => {
                let parent = p.parent().map(Path::to_path_buf);
                // (never a category's whole folder: `Sceneryobjects`, `Texture`…)
                let deep = parent.as_ref().and_then(|d| rel_of(d, &self.roots.content)).map(|r| r.contains('\\')).unwrap_or(false);
                let top = r.split('\\').next().unwrap_or("").to_lowercase();
                if folder && deep && ["sceneryobjects", "splines"].contains(&top.as_str()) {
                    self.pack_used(&p, &r);
                } else if folder && deep {
                    self.pack_dir(parent.as_ref().unwrap());
                } else {
                    self.pack(&p, &r);
                }
                self.dependencies(&p, rel);
            }
            Found::Stock(r) => {
                if self.known.is_some_and(|k| k.is_paid(&r)) {
                    self.plan.paid.insert(stock_folder(&r));
                }
                *self.plan.stock.entry(stock_folder(&r)).or_default() += 1;
            }
            Found::Missing => {
                self.plan.missing.insert(rel.to_string());
            }
        }
    }

    /// What a content object or road needs outside its own folder: its model, meshes and
    /// textures (with their PBR maps and settings beside them).
    fn dependencies(&mut self, path: &Path, rel: &str) {
        let lower = rel.to_lowercase();
        let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let mut textures: Vec<(String, Vec<PathBuf>)> = Vec::new();
        if lower.ends_with(".sli") {
            if let Ok(def) = omsi_scenery::Spline::load(path) {
                let dirs = crate::assets::texture_dirs(&self.roots.omsi, &self.roots.content, &dir);
                textures.extend(def.textures.iter().map(|t| (t.file.clone(), dirs.clone())));
            }
        } else if lower.ends_with(".sco") {
            let Ok(sco) = omsi_scenery::SceneryObject::load(path) else { return };
            let (model, model_dir) = match &sco.model_file {
                Some(m) => {
                    let mp = omsi_cfg::resolve_path(&dir, m);
                    self.absolute(&mp);
                    match omsi_model::Model::load(&mp) {
                        Ok(model) => (model, mp.parent().map(Path::to_path_buf).unwrap_or_default()),
                        Err(_) => return,
                    }
                }
                None => (sco.model.clone(), dir.clone()),
            };
            // (the fonts its texts are drawn in, when a mod brought them)
            for tt in &model.text_textures {
                for f in crate::texts::font_files(&tt.font, &self.roots.omsi, &self.roots.content) {
                    self.absolute(&f);
                }
            }
            let mut dirs = crate::assets::texture_dirs(&self.roots.omsi, &self.roots.content, &model_dir);
            dirs.insert(0, omsi_cfg::resolve_path(&dir, "texture"));
            for md in &model.meshes {
                for p in [omsi_cfg::resolve_path(&omsi_cfg::resolve_path(&model_dir, "model"), &md.file), omsi_cfg::resolve_path(&model_dir, &md.file)] {
                    self.absolute(&p);
                    // (a mesh names textures of its own where the model says nothing of them,
                    // as our junctions' do: only one that is ours is read for them)
                    if p.starts_with(&self.roots.content) && p.is_file() {
                        if let Ok(m) = omsi_o3d::load_mesh(&p) {
                            textures.extend(m.materials.into_iter().map(|m| (m.texture, dirs.clone())));
                        }
                    }
                }
                textures.extend(md.materials.iter().map(|m| (m.texture.clone(), dirs.clone())));
            }
        }
        for (name, dirs) in textures {
            if name.trim().is_empty() {
                continue;
            }
            let refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
            if let Some(t) = omsi_texture::find_texture(&name, &refs) {
                self.texture(&t);
            }
        }
    }

    /// A file by its place on disk: packed when it is in the content folder.
    fn absolute(&mut self, p: &Path) {
        if let (true, Some(r)) = (p.is_file(), rel_of(p, &self.roots.content)) {
            self.pack(p, &r);
        }
    }

    /// A texture of the content folder and what goes with it: `name_nn.dds`, `name.bmp.cfg`…
    fn texture(&mut self, t: &Path) {
        let Some(dir) = t.parent() else { return };
        if rel_of(t, &self.roots.content).is_none() {
            return;
        }
        let stem = t.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = t.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let f = e.file_name().to_string_lossy().to_lowercase();
            if f == name || f.starts_with(&format!("{stem}_")) || f.starts_with(&format!("{name}.")) || f.starts_with(&format!("{stem}.")) {
                self.absolute(&e.path());
            }
        }
    }
}

/// An object's or a road's own files in the content folder: itself, its meshes and textures,
/// each with its path there (nothing when it is not there).
pub fn files_of(rel: &str, roots: &Roots) -> Vec<(String, PathBuf)> {
    let mut c = Collector::new(roots);
    c.file(rel, false);
    c.plan.files.into_iter().map(|(rel, p)| (rel.replace('/', "\\"), p)).collect()
}

/// Take out of the map's folder what is no part of the map ([`used::of_the_map`]). How many files.
fn only_the_map(doc: &Document, files: &mut BTreeMap<String, PathBuf>) -> usize {
    let mut tiles: std::collections::HashSet<String> = doc.global.tiles.iter().map(|t| t.file.to_lowercase()).collect();
    tiles.extend(doc.tiles.keys().map(|k| crate::doc::save::file_of(doc, *k).to_lowercase()));
    // (`[openomsi_flat]` names one, and what else the editor does not write itself may)
    tiles.extend(doc.global_extra.iter().flat_map(|b| &b.lines).map(|l| l.trim().to_lowercase()));
    let before = files.len();
    files.retain(|_, p| {
        let Ok(rel) = p.strip_prefix(&doc.dir) else { return true };
        let parts: Vec<String> = rel.iter().map(|x| x.to_string_lossy().to_lowercase()).collect();
        let Some((name, dirs)) = parts.split_last() else { return true };
        !dirs.iter().any(|d| d.starts_with('.')) && used::of_the_map(name, dirs.is_empty() || *dirs == ["texture", "map"], &tiles)
    });
    before - files.len()
}

/// The files the (saved) map uses that are not the installation's.
pub fn plan(doc: &Document, roots: &Roots) -> Plan {
    collect(doc, roots, None)
}

fn collect(doc: &Document, roots: &Roots, known: Option<&approval::Known>) -> Plan {
    let mut c = Collector::new(roots);
    c.known = known;
    c.plan.map = rel_of(&doc.dir, &roots.content).unwrap_or_default();
    c.pack_dir(&doc.dir);
    crate::geo::export_filter(&doc.dir, &mut c.plan.files);
    // (what the generator made, for generating again: no part of the map for who plays it)
    let made = crate::mapgen::again::file(&doc.dir);
    c.plan.files.retain(|_, p| *p != made);
    c.plan.unused = only_the_map(doc, &mut c.plan.files);
    // its scripts for openOMSI, if it has them: the project, and its Rust plugin built
    if let Some(folder) = doc.dir.file_name() {
        let p = crate::script::project::Project::of(&roots.content, &folder.to_string_lossy());
        if p.dir.is_dir() {
            c.pack_dir(&p.dir);
        }
        let rust = p.rust_dir().with_extension("oop");
        if let Some(r) = rel_of(&rust, &roots.content).filter(|_| rust.is_file()) {
            c.pack(&rust, &r);
        }
    }
    for t in doc.tiles.values() {
        for o in t.tile.objects.iter().chain(t.tile.attach_objects.iter()) {
            c.file(&o.file, true);
        }
        for s in t.tile.splines.iter().filter(|s| !s.deleted) {
            c.file(&s.file, true);
        }
        for a in &t.tile.spline_attachments {
            c.file(&a.file, true);
        }
    }
    for g in &doc.global.ground_textures {
        c.file(&g.texture, false);
        c.file(&g.detail_texture, false);
    }
    let tr = &doc.traffic;
    for g in &tr.groups {
        for v in &g.vehicles {
            c.file(&v.file, true);
        }
        for tg in &g.typgroups {
            c.file(&tg.file, true);
        }
    }
    for f in tr.parked.iter().chain(&tr.humans).chain(&tr.drivers) {
        c.file(f, true);
    }
    c.plan.unused += c.used.unused();
    for (rel, p) in approval::papers(&c.plan.files) {
        c.plan.files.entry(rel).or_insert(p);
    }
    c.plan
}

/// What exporting the (saved) map for others packs: the files it uses, each folder judged. The
/// ones that may not be passed on are still in `files` until [`leave_out`]; `mine`: the folders
/// the author says are theirs.
pub fn for_sharing(doc: &Document, roots: &Roots, mine: &BTreeSet<String>, known: &approval::Known) -> Plan {
    let mut p = collect(doc, roots, Some(known));
    p.folders = approval::judge_files(&p.files, mine, known);
    p
}

impl Plan {
    /// Whether the map itself may be passed on.
    pub fn map_kept(&self) -> Option<&approval::Why> {
        self.folders.get(&approval::group_of(&format!("{}\\global.cfg", self.map)))?.kept.as_ref()
    }

    /// Take the folders out that may not be passed on; the map itself stays, whoever made it.
    pub fn leave_out(&mut self) {
        let map = approval::group_of(&format!("{}\\global.cfg", self.map));
        let kept: BTreeSet<&String> = self.folders.iter().filter(|(g, f)| f.kept.is_some() && **g != map).map(|(g, _)| g).collect();
        self.files.retain(|rel, _| !kept.contains(&approval::group_of(rel)));
        self.packed.retain(|p| !kept.contains(&approval::group_of(&format!("{p}\\x"))));
    }

    /// The folders that stay out, with why.
    pub fn left_out(&self) -> impl Iterator<Item = &approval::Folder> {
        let map = approval::group_of(&format!("{}\\global.cfg", self.map));
        self.folders.iter().filter(move |(g, f)| f.kept.is_some() && **g != map).map(|(_, f)| f)
    }
}

/// The readme of the zip.
pub fn readme(doc: &Document, plan: &Plan) -> String {
    let folder = doc.dir.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let mut o = String::new();
    o.push_str(&format!("{}\n{}\n\n", doc.display_name(), "=".repeat(doc.display_name().chars().count().max(3))));
    let desc = doc.global.description.trim();
    if !desc.is_empty() {
        o.push_str(desc);
        o.push_str("\n\n");
    }
    let tt = &doc.timetable;
    o.push_str(&format!("Map folder: maps\\{folder}\n{} tiles, {} lines, {} trips.\n\n", doc.tiles.len(), tt.lines.len(), tt.trips.len()));
    o.push_str("Install\n-------\nDrop this .zip onto Tramo's window (or use its Import button), or unpack it into\nthe OMSI 2 folder (or openOMSI's content folder). Then choose the map in openOMSI.\n\n");
    o.push_str("Needs\n-----\nOMSI 2 with these folders of its own (not included):\n");
    for (f, n) in &plan.stock {
        o.push_str(&format!("  {f}  ({n} file{})\n", if *n == 1 { "" } else { "s" }));
    }
    if !plan.paid.is_empty() {
        o.push_str("\nPaid add-ons from Steam it uses files of (each player needs them):\n");
        for f in &plan.paid {
            o.push_str(&format!("  {f}\n"));
        }
    }
    if plan.left_out().next().is_some() {
        o.push_str("\nMods it uses that are not included, because their authors have not allowed it.\nInstall them yourself:\n");
        for f in plan.left_out() {
            o.push_str(&format!("  {}{}\n", f.name, if f.link.is_empty() { String::new() } else { format!("  {}", f.link) }));
        }
    }
    if !plan.packed.is_empty() {
        o.push_str("\nIncluded besides the map (made for it, imported or from mods):\n");
        for f in plan.packed.iter().filter(|f| !f.to_lowercase().starts_with("maps\\")) {
            o.push_str(&format!("  {f}\n"));
        }
    }
    if plan.packed.iter().any(|f| f.to_lowercase().starts_with("plugins\\")) {
        o.push_str("\nThe map has a Lua script for openOMSI (plugins\\map_...). It is code, so Tramo's Import does not install it: read it, and copy that folder into openOMSI's plugins folder if you trust it.\n");
    }
    if !plan.missing.is_empty() {
        o.push_str("\nNamed by the map but not found when it was exported (they will be missing):\n");
        for f in &plan.missing {
            o.push_str(&format!("  {f}\n"));
        }
    }
    o.push_str(&format!("\nExported with Tramo {} ({} files).\n", env!("CARGO_PKG_VERSION"), plan.files.len()));
    o.replace('\n', "\r\n")
}

/// The package's list of itself, but for its files.
fn list(doc: &Document, plan: &Plan) -> approval::List {
    let map = plan.folders.get(&approval::group_of(&format!("{}\\global.cfg", plan.map)));
    approval::List {
        format: 1,
        made_with: format!("Tramo {}", env!("CARGO_PKG_VERSION")),
        map: plan.map.replace('\\', "/"),
        name: doc.display_name().to_string(),
        author: map.map(|f| f.author.clone()).unwrap_or_default(),
        link: map.map(|f| f.link.clone()).unwrap_or_default(),
        folders: plan.folders.values().filter(|f| f.kept.is_none() || map == Some(f)).map(Into::into).collect(),
        left_out: plan.left_out().map(Into::into).collect(),
        needs: plan.stock.clone(),
        paid_addons: plan.paid.iter().cloned().collect(),
        missing: plan.missing.iter().cloned().collect(),
        files: BTreeMap::new(),
    }
}

/// Everything a package is written from: the map can be edited on meanwhile.
pub struct Job {
    pub plan: Plan,
    readme: String,
    list: approval::List,
}

impl Job {
    /// `plan`: from [`for_sharing`].
    pub fn new(doc: &Document, mut plan: Plan) -> Job {
        plan.leave_out();
        Job { readme: readme(doc, &plan), list: list(doc, &plan), plan }
    }

    /// Write the zip: the readme, the planned files and the list of them. Its size.
    pub fn write(mut self, out: &Path) -> anyhow::Result<(Plan, u64)> {
        let tmp = out.with_extension("zip.tramo-new");
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(std::fs::File::create(&tmp)?));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("readme.txt", opts)?;
        z.write_all(self.readme.as_bytes())?;
        for (rel, p) in &self.plan.files {
            let data = std::fs::read(p).map_err(|e| anyhow::anyhow!("{}: {e}", p.display()))?;
            z.start_file(rel.as_str(), opts.large_file(data.len() > u32::MAX as usize))?;
            z.write_all(&data)?;
            self.list.files.insert(rel.clone(), approval::ListFile { bytes: data.len() as u64, sha256: crate::vcs::hash(&data) });
        }
        z.start_file(approval::LIST, opts)?;
        z.write_all(&serde_json::to_vec_pretty(&self.list)?)?;
        z.finish()?.flush()?;
        std::fs::rename(&tmp, out)?;
        let bytes = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
        let p = &self.plan;
        log::info!("export: {} files ({:.1} MB) to {}; {} unused left behind, {} mods kept back, {} installation folders needed, {} missing", p.files.len(), bytes as f64 / 1e6, out.display(), p.unused, p.left_out().count(), p.stock.len(), p.missing.len());
        Ok((self.plan, bytes))
    }
}

/// Put the planned files into an OMSI 2 folder (`maps\<folder>`, the objects, roads and
/// textures made for the map), the way unpacking the exported zip into it would. A file that is
/// already there and as new as ours is left alone. (copied, left alone)
pub fn install_into(plan: &Plan, omsi: &Path) -> anyhow::Result<(usize, usize)> {
    let (mut copied, mut same) = (0, 0);
    for (rel, src) in &plan.files {
        let dst = rel.split('/').fold(omsi.to_path_buf(), |p, part| p.join(part));
        let (sm, dm) = (std::fs::metadata(src)?, std::fs::metadata(&dst).ok());
        if let Some(dm) = dm {
            let newer = match (sm.modified(), dm.modified()) {
                (Ok(s), Ok(d)) => d >= s,
                _ => false,
            };
            if dm.len() == sm.len() && newer {
                same += 1;
                continue;
            }
        }
        if let Some(dir) = dst.parent() {
            std::fs::create_dir_all(dir).map_err(|e| anyhow::anyhow!("{}: {e}", dir.display()))?;
        }
        // (under a temporary name first: a program that is reading the file never sees half of it)
        let tmp = dst.with_extension("tramo-new");
        std::fs::copy(src, &tmp).map_err(|e| anyhow::anyhow!("{}: {e}", dst.display()))?;
        std::fs::rename(&tmp, &dst).map_err(|e| anyhow::anyhow!("{}: {e}", dst.display()))?;
        copied += 1;
    }
    Ok((copied, same))
}

/// Export the saved map to `out`, with what may be passed on.
pub fn export(doc: &Document, roots: &Roots, out: &Path) -> anyhow::Result<(Plan, u64)> {
    Job::new(doc, for_sharing(doc, roots, &BTreeSet::new(), &approval::Known::here())).write(out)
}

/// `tramo --check-package map.zip`: may this package be passed on? 0 when it may, 1 when not.
pub fn cli_check(path: &Path) -> i32 {
    // (the paid add-ons this computer knows of are among the rules)
    if let Some(omsi) = crate::install::find_omsi_root(&crate::install::Prefs::load()) {
        let _ = Roots::new(omsi);
    }
    let c = match approval::check_package(path, &approval::Known::here()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return 2;
        }
    };
    println!("{} ({}): {} files, {:.1} MB", c.name, c.map, c.files, c.bytes as f64 / 1e6);
    println!("SHA-256 {}", c.sha256);
    for f in &c.folders {
        println!("  {} {}{}", if f.kept.is_some() { "NO " } else { "yes" }, f.name, f.kept.as_ref().map(|w| format!(": {}", w.text())).unwrap_or_default());
    }
    for p in &c.problems {
        println!("  !! {}", p.text());
    }
    for f in &c.code {
        println!("  code to read: {f}");
    }
    println!("{}", if c.approved() { "READY: it may be passed on" } else { "NOT READY" });
    i32::from(!c.approved())
}

/// `tramo --export path/to/global.cfg out.zip`: export a map without a window.
pub fn cli_export(cfg: &Path, out: &Path) -> i32 {
    let Some(omsi) = crate::install::find_omsi_root(&crate::install::Prefs::load()) else {
        eprintln!("no OMSI 2 installation found");
        return 2;
    };
    let roots = Roots::new(omsi);
    let doc = match Document::load(&roots, cfg, |_| {}) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{}: {e}", cfg.display());
            return 2;
        }
    };
    if doc.source.is_some() {
        eprintln!("{}: save the map into the content folder first (open and save it in Tramo)", cfg.display());
        return 2;
    }
    match export(&doc, &roots, out) {
        Ok((plan, bytes)) => {
            for f in plan.left_out() {
                println!("left out: {} ({})", f.name, f.kept.as_ref().map(|w| w.text()).unwrap_or_default());
            }
            println!("{}: {} files, {:.1} MB; needs {} installation folders; {} missing", out.display(), plan.files.len(), bytes as f64 / 1e6, plan.stock.len(), plan.missing.len());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// `tramo --import file`: import a mod, a map's zip or a model into the content folder,
/// as dropping it on the window does.
pub fn cli_import(path: &Path) -> i32 {
    match crate::import::import(path, &crate::install::content_dir()) {
        Ok(r) => {
            println!("{}", r.message);
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod tests;
