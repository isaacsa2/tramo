//! What floors, walls and roofs of a construction are made of, each with a small picture drawn
//! here that repeats without a seam.

use serde::{Deserialize, Serialize};
use tramo_mesh::Material;

use crate::i18n::{tr, trc};

/// (In the order of [`Finish::ALL`]: a face's material number while it is being built.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Finish {
    Plaster,
    Brick,
    Concrete,
    Wood,
    Metal,
    Tiles,
    Paving,
    Asphalt,
    RoofTiles,
    Glass,
    Door,
}

/// Texels a side of a picture.
const SIDE: u32 = 128;

impl Finish {
    pub const ALL: [Finish; 11] = [Finish::Plaster, Finish::Brick, Finish::Concrete, Finish::Wood, Finish::Metal, Finish::Tiles, Finish::Paving, Finish::Asphalt, Finish::RoofTiles, Finish::Glass, Finish::Door];
    pub const WALLS: [Finish; 5] = [Finish::Plaster, Finish::Brick, Finish::Concrete, Finish::Wood, Finish::Metal];
    pub const FLOORS: [Finish; 5] = [Finish::Paving, Finish::Tiles, Finish::Concrete, Finish::Asphalt, Finish::Wood];
    pub const ROOFS: [Finish; 3] = [Finish::Metal, Finish::RoofTiles, Finish::Concrete];

    pub fn label(self) -> &'static str {
        match self {
            Finish::Plaster => tr("Plaster"),
            Finish::Brick => tr("Brick"),
            Finish::Concrete => tr("Concrete"),
            Finish::Wood => trc("a material", "Wood"),
            Finish::Metal => tr("Metal"),
            Finish::Tiles => tr("Floor tiles"),
            Finish::Paving => tr("Paving"),
            Finish::Asphalt => tr("Asphalt"),
            Finish::RoofTiles => tr("Roof tiles"),
            Finish::Glass => tr("Glass"),
            Finish::Door => tr("Door"),
        }
    }

    pub fn file(self) -> &'static str {
        match self {
            Finish::Plaster => "TC_plaster.dds",
            Finish::Brick => "TC_brick.dds",
            Finish::Concrete => "TC_concrete.dds",
            Finish::Wood => "TC_wood.dds",
            Finish::Metal => "TC_metal.dds",
            Finish::Tiles => "TC_tiles.dds",
            Finish::Paving => "TC_paving.dds",
            Finish::Asphalt => "TC_asphalt.dds",
            Finish::RoofTiles => "TC_rooftiles.dds",
            Finish::Glass => "TC_glass.dds",
            Finish::Door => "TC_door.dds",
        }
    }

    /// How many metres the picture covers.
    pub fn size(self) -> f32 {
        if self == Finish::Brick { 1.6 } else { 2.0 }
    }

    /// How it treats transparency (`Material::alpha`).
    pub fn alpha(self) -> u8 {
        if self == Finish::Glass { 2 } else { 0 }
    }

    pub fn material(self) -> Material {
        Material { name: format!("{self:?}"), color: [1.0; 4], texture: Some(self.file().into()), alpha: self.alpha(), specular: [0.05; 3], ..Default::default() }
    }

    pub fn picture(self) -> image::RgbaImage {
        // its colour, its joints', how many pieces lie across and down, whether every other row
        // is shifted by half a piece, and how much the pieces and the texels differ
        let (colour, joint, (cols, rows), shifted, pieces, grain) = match self {
            Finish::Plaster => ([228, 222, 208], None, (1, 1), false, 0, 6),
            Finish::Brick => ([158, 82, 62], Some([196, 188, 176]), (8, 16), true, 26, 10),
            Finish::Concrete => ([160, 158, 152], None, (1, 1), false, 0, 12),
            Finish::Wood => ([150, 108, 70], Some([92, 62, 38]), (8, 1), false, 22, 8),
            Finish::Metal => ([150, 156, 162], Some([112, 118, 124]), (8, 1), false, 4, 3),
            Finish::Tiles => ([206, 204, 196], Some([150, 148, 142]), (4, 4), false, 8, 4),
            Finish::Paving => ([168, 160, 150], Some([118, 112, 104]), (8, 16), true, 20, 10),
            Finish::Asphalt => ([82, 82, 84], None, (1, 1), false, 0, 18),
            Finish::RoofTiles => ([150, 72, 52], Some([92, 42, 32]), (8, 8), true, 24, 8),
            Finish::Glass => ([176, 206, 214], None, (1, 1), false, 0, 2),
            Finish::Door => ([66, 84, 104], None, (1, 1), false, 0, 3),
        };
        let (w, h) = (SIDE / cols, SIDE / rows);
        image::RgbaImage::from_fn(SIDE, SIDE, |x, y| {
            let row = y / h;
            let x = if shifted && row % 2 == 1 { (x + w / 2) % SIDE } else { x };
            let in_joint = joint.filter(|_| x % w == 0 || (rows > 1 && y % h == 0));
            let c: [i32; 3] = in_joint.unwrap_or(colour);
            let piece = if in_joint.is_some() { 0 } else { noise(x / w, row, 1) * pieces / 256 };
            let off = piece + noise(x, y, 2) * grain / 256;
            let [r, g, b] = c.map(|v| (v + off).clamp(0, 255) as u8);
            image::Rgba([r, g, b, if self == Finish::Glass { 90 } else { 255 }])
        })
    }
}

/// -128..127, always the same for the same place.
fn noise(x: u32, y: u32, salt: u32) -> i32 {
    let mut h = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ salt.wrapping_mul(0xc2b2_ae3d);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 0xff) as i32 - 128
}
