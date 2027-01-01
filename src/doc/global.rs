//! Reading a map's `global.cfg` with the tiles it lists itself, and no others.

use std::path::Path;

use omsi_cfg::CfgFile;
use omsi_map::GlobalCfg;

/// openOMSI's square of flat ground around a map: every tile of it that the map does not list
/// is drawn from one and the same file.
pub const FLAT: &str = "[openomsi_flat]";

/// The settings and tiles of a `global.cfg`. The tiles of [`FLAT`] are left out: they are one
/// file in hundreds of places, and an edit of one would be an edit of them all. The block itself
/// stays in the file as it is, after the tiles (`global_text`).
pub fn parse(file: &CfgFile) -> GlobalCfg {
    let Some(at) = file.lines.iter().position(|l| is_flat(l)) else {
        let mut g = GlobalCfg::parse(file);
        // (a tile is written back under its name: one that would leave the map's folder gets the
        // plain name)
        for t in g.tiles.iter_mut().filter(|t| !super::safe::stays_inside(&t.file)) {
            t.file = super::save::tile_file((t.x, t.y));
        }
        return g;
    };
    let mut own = file.clone();
    // (its reach and its file)
    let end = (at + 1..own.lines.len()).find(|i| omsi_cfg::keyword_of(&own.lines[*i]).is_some()).unwrap_or(own.lines.len());
    own.lines.drain(at..end);
    parse(&own)
}

pub fn load(path: &Path) -> Result<GlobalCfg, omsi_cfg::CfgError> {
    Ok(parse(&CfgFile::read(path)?))
}

pub fn is_flat(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case(FLAT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_never_named_outside_the_map() {
        let text = "[map]\n0\n0\n..\\..\\x.map\n\n[map]\n1\n0\nC:\\x.map\n\n[map]\n2\n0\nOwn name.map\n";
        let g = parse(&CfgFile::from_str("global.cfg", text));
        assert_eq!(g.tiles.iter().map(|t| t.file.as_str()).collect::<Vec<_>>(), ["tile_0_0.map", "tile_1_0.map", "Own name.map"]);
    }

    /// The flat tiles are no tiles of the editor's, and their block stays behind every `[map]`:
    /// the game leaves out a tile listed after it.
    #[test]
    fn the_flat_ground_around_a_map_is_kept_and_not_edited() {
        let text = "[name]\nT\n\n[map]\n0\n0\ntile_0_0.map\n\n[openomsi_flat]\n5\nflat.map\n\n[trailer]\nx\n";
        let file = CfgFile::from_str("global.cfg", text);
        assert_eq!(GlobalCfg::parse(&file).tiles.len(), 121);
        assert_eq!(parse(&file).tiles.len(), 1);
        let mut doc = crate::selection::tests::flat_map(1);
        doc.global = parse(&file);
        doc.global_extra = crate::doc::save::foreign_blocks(&file.lines);
        for x in 0..3 {
            doc.global.tiles.push(omsi_map::MapTileRef { x, y: 0, file: format!("tile_{x}_0.map"), index: x as usize });
        }
        doc.order = vec![(0, 0), (1, 0), (2, 0)];
        let out = crate::doc::save::global_text(&doc);
        assert_eq!(out.matches(FLAT).count(), 1);
        assert!(out.contains("[openomsi_flat]\n5\nflat.map\n") && out.contains("[trailer]\nx\n"), "{out}");
        assert!(out.rfind("[map]") < out.find(FLAT), "{out}");
        let game = GlobalCfg::parse(&CfgFile::from_str("global.cfg", &out));
        assert_eq!(game.tiles.iter().filter(|t| t.file != "flat.map").count(), 3);
    }
}
