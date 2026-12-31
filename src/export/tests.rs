use super::*;

/// A map with an imported model (and its texture and PBR map) and a stock bus stop,
/// exported and imported into a fresh content folder: it opens with every file there, the
/// model's own files packed and the installation's left out.
#[test]
fn an_exported_map_imports_whole() {
    let Some(omsi) = crate::install::find_omsi_root(&crate::install::Prefs::default()) else { return };
    let _map = crate::doc::one_map();
    let base = std::env::temp_dir().join(format!("tramo-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (c1, c2, src) = (base.join("content1"), base.join("content2"), base.join("model"));
    for d in [&c1, &c2, &src] {
        std::fs::create_dir_all(d).unwrap();
    }
    // a model the way a beginner brings one in
    std::fs::write(src.join("kiosk.mtl"), "newmtl a\nKd 1 1 1\nmap_Kd kiosk.png\n").unwrap();
    std::fs::write(src.join("kiosk.obj"), "mtllib kiosk.mtl\nv 0 0 0\nv 2 0 0\nv 2 2 0\nv 0 2 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl a\nf 1/1 2/2 3/3 4/4\n").unwrap();
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 100, 50, 255]));
    img.save(src.join("kiosk.png")).unwrap();
    img.save(src.join("kiosk_nn.png")).unwrap();
    let r = crate::import::import(&src.join("kiosk.obj"), &c1).unwrap();
    let kiosk = r.objects[0].clone();

    let roots = Roots { omsi: omsi.clone(), content: c1.clone() };
    let mut doc = Document::new_map(&roots, "ExportTest", "Export test", 1);
    doc.global.description = "A map to share.".into();
    let t = doc.tiles.get_mut(&(0, 0)).unwrap();
    for (id, file) in [(1, kiosk.clone()), (2, "Sceneryobjects\\Generic\\bus_stop.sco".to_string())] {
        t.tile.objects.push(omsi_map::MapObject { file, id, pos: [100.0 + id as f64 * 10.0, 100.0, 0.0], ..Default::default() });
    }
    crate::doc::save(&mut doc).unwrap();
    let made = crate::mapgen::again::file(&doc.dir);
    std::fs::create_dir_all(made.parent().unwrap()).unwrap();
    std::fs::write(made, "what the generator made").unwrap();

    // (the author says that map and model are theirs)
    let known = approval::Known::here();
    let mine: BTreeSet<String> = ["maps/exporttest", "sceneryobjects/imported"].map(String::from).into();
    let p = for_sharing(&doc, &roots, &BTreeSet::new(), &known);
    assert_eq!(p.map_kept(), Some(&approval::Why::NoWord));
    assert_eq!(p.left_out().count(), 1, "{:?}", p.folders);
    approval::write_words(&p.files, "maps\\ExportTest\\global.cfg", &mine, "Ana", "https://example.org/map").unwrap();

    let zip = base.join("ExportTest.zip");
    let (plan, bytes) = export(&doc, &roots, &zip).unwrap();
    assert!(bytes > 0);
    let names: Vec<&str> = plan.files.keys().map(|s| s.as_str()).collect();
    let has = |part: &str| names.iter().any(|n| n.to_lowercase().contains(&part.to_lowercase()));
    assert!(has("maps/ExportTest/global.cfg") && has("maps/ExportTest/tile_0_0.map"), "{names:?}");
    assert!(has("Imported/kiosk/kiosk.sco") && has("kiosk/model/kiosk_") && has("kiosk/texture/kiosk.png") && has("kiosk_nn.png"), "{names:?}");
    // (and the source Tramo edits it from, so the map's recipient can too)
    assert!(has("kiosk/kiosk.tramo.json"), "{names:?}");
    assert!(!has("generated.bin"), "{names:?}");
    assert!(!has("Generic"), "stock files are not packed: {names:?}");
    assert!(plan.stock.keys().any(|k| k.eq_ignore_ascii_case("Sceneryobjects\\Generic")));
    assert!(plan.missing.is_empty(), "{:?}", plan.missing);
    let text = readme(&doc, &plan);
    assert!(text.contains("Export test") && text.contains("A map to share.") && text.contains("Sceneryobjects\\Generic"));

    // into a fresh content folder: the map and its model are there, nothing is missing
    crate::import::import(&zip, &c2).unwrap();
    let roots2 = Roots { omsi: omsi.clone(), content: c2.clone() };
    let cfg = c2.join("maps").join("ExportTest").join("global.cfg");
    let back = Document::load(&roots2, &cfg, |_| {}).unwrap();
    assert_eq!(back.tiles.len(), 1);
    let dirs = [c2.clone(), omsi.clone()];
    for o in back.tiles.values().flat_map(|t| t.tile.objects.iter()) {
        let p = find_in(&c2, &o.file).or_else(|| find_in(&omsi, &o.file)).unwrap_or_else(|| panic!("{} missing", o.file));
        assert!(crate::check::missing_textures(&p, false, &dirs).is_empty(), "{}", o.file);
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A pack of two houses, and what else lies about; the map stands on one house.
struct Pack {
    base: PathBuf,
    roots: Roots,
    doc: Document,
}

fn pack(name: &str) -> Pack {
    let base = std::env::temp_dir().join(format!("tramo-used-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let roots = Roots { omsi: base.join("omsi"), content: base.join("content") };
    let put = |rel: &str, data: &[u8]| {
        let p = roots.content.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    };
    std::fs::create_dir_all(&roots.omsi).unwrap();
    let img = |rel: &str| {
        put(rel, b"");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255])).save(roots.content.join(rel)).unwrap();
    };
    let house = |n: &str| format!("[friendlyname]\nHouse {n}\n\n[sound]\nsound\\{n}.cfg\n\n[mesh]\n{n}.obj\n\n[matl]\n{n}.bmp\n0\n");
    for n in ["one", "two"] {
        put(&format!("Sceneryobjects/Houses/{n}.sco"), house(n).as_bytes());
        put(&format!("Sceneryobjects/Houses/model/{n}.obj"), b"v 0 0 0\nv 1 0 0\nv 1 1 0\nf 1 2 3\n");
        put(&format!("Sceneryobjects/Houses/sound/{n}.cfg"), format!("[sound]\n{n} hum.wav\n").as_bytes());
        put(&format!("Sceneryobjects/Houses/sound/{n} hum.wav"), b"RIFF");
        // (named .bmp, there as .png; its normal map, and its picture for the winter)
        img(&format!("Sceneryobjects/Houses/texture/{n}.png"));
        img(&format!("Sceneryobjects/Houses/texture/{n}_nn.png"));
        img(&format!("Sceneryobjects/Houses/texture/winter/{n}.png"));
    }
    put("Sceneryobjects/Houses/Readme.txt", b"by somebody");
    put("maps/M/old/notes.bak", b"x");
    let mut doc = crate::selection::tests::flat_map(1);
    doc.dir = roots.content.join("maps/M");
    doc.source = None;
    doc.tiles.get_mut(&(0, 0)).unwrap().tile.objects.push(omsi_map::MapObject { file: "Sceneryobjects\\Houses\\one.sco".into(), id: 5, ..Default::default() });
    for (n, d) in [("global.cfg", "[name]\nM\n"), ("tile_0_0.map", "x"), ("tile_0_0.map.terrain", "x"), ("tile_7_7.map", "taken off the map"), (".git/config", "x"), ("laststn.osn", "x")] {
        put(&format!("maps/M/{n}"), d.as_bytes());
    }
    Pack { base, roots, doc }
}

impl Drop for Pack {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn nothing_known() -> approval::Known {
    approval::Known::with(Default::default())
}

#[test]
fn only_what_the_map_uses_is_packed() {
    let p = pack("used");
    let plan = plan(&p.doc, &p.roots);
    let names: Vec<&str> = plan.files.keys().map(String::as_str).collect();
    let house = |n: &str| ["", "model/", "sound/", "sound/", "texture/", "texture/", "texture/winter/"].iter().zip([format!("{n}.sco"), format!("{n}.obj"), format!("{n}.cfg"), format!("{n} hum.wav"), format!("{n}.png"), format!("{n}_nn.png"), format!("{n}.png")]).map(|(d, f)| format!("Sceneryobjects/Houses/{d}{f}")).collect::<Vec<_>>();
    for f in house("one") {
        assert!(names.contains(&f.as_str()), "{f} is used: {names:?}");
    }
    for f in house("two") {
        assert!(!names.contains(&f.as_str()), "{f} is not used");
    }
    assert!(names.contains(&"Sceneryobjects/Houses/Readme.txt"));
    let map: Vec<&&str> = names.iter().filter(|n| n.starts_with("maps/")).collect();
    assert_eq!(map, [&"maps/M/global.cfg", &"maps/M/tile_0_0.map", &"maps/M/tile_0_0.map.terrain"]);
    assert_eq!(plan.unused, 7 + 4);
}

/// Where a script may put a picture's name together, every picture of the object comes.
#[test]
fn a_scripted_object_keeps_all_its_pictures() {
    let p = pack("script");
    std::fs::write(p.roots.content.join("Sceneryobjects/Houses/one.lua"), "show('t' .. n .. '.png')").unwrap();
    let plan = plan(&p.doc, &p.roots);
    assert!(plan.files.contains_key("Sceneryobjects/Houses/one.lua"));
    assert!(plan.files.contains_key("Sceneryobjects/Houses/texture/two.png"));
    assert!(!plan.files.contains_key("Sceneryobjects/Houses/two.sco"));
}

fn share(p: &Pack, folder: &str, text: &str) {
    std::fs::write(p.roots.content.join(folder).join("openomsi-share.txt"), text).unwrap();
}

#[test]
fn a_mod_goes_only_with_its_authors_word() {
    let p = pack("word");
    let known = nothing_known();
    let why = |mine: &BTreeSet<String>| for_sharing(&p.doc, &p.roots, mine, &known).folders["sceneryobjects/houses"].kept.clone();
    let mine: BTreeSet<String> = ["maps/m", "sceneryobjects/houses"].map(String::from).into();
    let none = BTreeSet::new();
    assert_eq!(why(&none), Some(approval::Why::NoWord));
    assert_eq!(why(&mine), None);
    // its author's no counts, whoever says it is theirs
    share(&p, "Sceneryobjects/Houses", "share = no\nlink = https://example.org/houses");
    assert_eq!(why(&mine), Some(approval::Why::SaidNo));
    share(&p, "maps/M", "share = yes\nauthor = Ana");
    let out = p.base.join("m.zip");
    let (plan, _) = export(&p.doc, &p.roots, &out).unwrap();
    assert!(plan.map_kept().is_none() && !plan.files.keys().any(|f| f.contains("Houses")));
    assert!(readme(&p.doc, &plan).contains("Sceneryobjects\\Houses  https://example.org/houses"));
    let c = approval::check_package(&out, &known).unwrap();
    assert!(c.approved() && c.listed, "{c:?}");
    assert_eq!(c.left_out, ["Sceneryobjects\\Houses"]);
    // and its yes
    share(&p, "Sceneryobjects/Houses", "share = yes");
    assert_eq!(why(&none), None);
    // but not for a protected model, a marked folder, or a paid add-on
    let mesh = p.roots.content.join("Sceneryobjects/Houses/model/one.o3d");
    std::fs::write(&mesh, [0x84, 0x19, 7, 3, 0, 0, 0, 0]).unwrap();
    assert!(matches!(why(&mine), Some(approval::Why::Protected(_))));
    std::fs::remove_file(&mesh).unwrap();
    std::fs::write(p.roots.content.join("Sceneryobjects/Houses/NoShare.txt"), "").unwrap();
    assert_eq!(why(&mine), Some(approval::Why::NoShare));
    std::fs::remove_file(p.roots.content.join("Sceneryobjects/Houses/NoShare.txt")).unwrap();
    let mut paid = omsi_cfg::steam_dlc::Paid::default();
    paid.add(("Sceneryobjects/Houses/one.sco".into(), 1, String::new()));
    let f = for_sharing(&p.doc, &p.roots, &mine, &approval::Known::with(paid)).folders["sceneryobjects/houses"].kept.clone();
    assert!(matches!(f, Some(approval::Why::Paid(_))), "{f:?}");
}

/// A loose picture has no folder of its own: the map's author speaks for it, by name.
#[test]
fn the_map_speaks_for_its_loose_files() {
    let mut p = pack("loose");
    std::fs::create_dir_all(p.roots.content.join("Texture")).unwrap();
    std::fs::write(p.roots.content.join("Texture/ground.png"), b"x").unwrap();
    p.doc.global.ground_textures.push(omsi_map::global::GroundTex { texture: "Texture\\ground.png".into(), ..Default::default() });
    share(&p, "maps/M", "share = yes\nauthor = Ana\n");
    let known = nothing_known();
    let mine: BTreeSet<String> = ["texture".to_string()].into();
    let first = for_sharing(&p.doc, &p.roots, &BTreeSet::new(), &known);
    assert_eq!(first.folders["texture"].kept, Some(approval::Why::NoWord));
    approval::write_words(&first.files, "maps\\M\\global.cfg", &mine, "", "").unwrap();
    assert_eq!(for_sharing(&p.doc, &p.roots, &BTreeSet::new(), &known).folders["texture"].kept, None);
    let text = std::fs::read_to_string(p.roots.content.join("maps/M/openomsi-share.txt")).unwrap();
    assert!(text.contains("author = Ana") && text.contains("also   = Texture/ground.png"), "{text}");
}

#[test]
fn a_package_that_was_tampered_with_is_found_out() {
    let p = pack("tamper");
    share(&p, "maps/M", "share = yes");
    let known = nothing_known();
    let out = p.base.join("m.zip");
    export(&p.doc, &p.roots, &out).unwrap();
    assert!(approval::check_package(&out, &known).unwrap().approved());
    // the same package with one file changed, one added, one gone, and some that never belong
    let mut from = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    let bad = p.base.join("bad.zip");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for i in 0..from.len() {
        let mut f = from.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut d = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut d).unwrap();
        if name.ends_with(".terrain") {
            continue;
        }
        if name.ends_with("tile_0_0.map") {
            d.push(b'!');
        }
        z.start_file(name, o).unwrap();
        z.write_all(&d).unwrap();
    }
    for n in ["Sceneryobjects/Sneaked/a.sco", "maps/M/run.exe", "Sceneryobjects/../../evil.txt", "loose.txt"] {
        z.start_file(n, o).unwrap();
        z.write_all(b"x").unwrap();
    }
    z.finish().unwrap();
    let c = approval::check_package(&bad, &known).unwrap();
    assert!(!c.approved());
    use approval::Problem::*;
    for want in [Changed("maps/m/tile_0_0.map".into()), Gone("maps/m/tile_0_0.map.terrain".into()), NotListed("sceneryobjects/sneaked/a.sco".into()), Program("maps/M/run.exe".into()), Place("Sceneryobjects/../../evil.txt".into()), Place("loose.txt".into())] {
        assert!(c.problems.contains(&want), "{want:?} in {:?}", c.problems);
    }
    assert!(c.folders.iter().any(|f| f.name == "Sceneryobjects\\Sneaked" && f.kept == Some(approval::Why::NoWord)));
}
