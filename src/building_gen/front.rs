//! Windows, doors, garage gates and shop fronts painted on a building's own plain texture, for
//! the houses that fill streets no building is mapped along: a street of blank boxes reads as
//! nothing built yet.

use glam::{Vec2, Vec3};
use tramo_mesh::Mesh;

use super::{fill_triangle, Spec, GROUND, UPPER};
use crate::building_gen::texture::Facade;

type Colour = [u8; 3];
const GLASS: Colour = [62, 74, 84];
const FRAME: Colour = [206, 202, 194];
const DOOR: Colour = [92, 62, 44];
const GATE: Colour = [128, 132, 134];
const SHOP: Colour = [48, 58, 66];
const SIGNS: [Colour; 5] = [[176, 44, 36], [32, 84, 150], [232, 178, 40], [40, 122, 72], [196, 92, 32]];

/// What is painted on a wall: (from, to along it, from, to up from the storey's floor, m).
struct Panel {
    at: [f32; 4],
    colour: Colour,
}

/// The panels of one storey of a wall `len` m long and `tall` m high.
fn panels(s: &Spec, front: bool, ground: bool, len: f32, tall: f32, salt: usize) -> Vec<Panel> {
    let mut out = Vec::new();
    let mut put = |x0: f32, x1: f32, z0: f32, z1: f32, colour: Colour| {
        if x0 >= 0.25 && x1 <= len - 0.25 && z1 <= tall - 0.1 {
            out.push(Panel { at: [x0, x1, z0, z1], colour });
        }
    };
    let window = |put: &mut dyn FnMut(f32, f32, f32, f32, Colour), mid: f32, w: f32, z0: f32, z1: f32| {
        put(mid - w / 2.0 - 0.1, mid + w / 2.0 + 0.1, z0 - 0.1, z1 + 0.1, FRAME);
        put(mid - w / 2.0, mid - 0.04, z0, z1, GLASS);
        put(mid + 0.04, mid + w / 2.0, z0, z1, GLASS);
    };
    let shop = s.facade == Facade::Commercial;
    if front && ground && shop {
        // roller doors or glass the whole width, a sign over them
        let n = (len / 3.6).floor().max(1.0);
        let w = (len - 0.6) / n;
        for k in 0..n as usize {
            let x = 0.3 + w * k as f32;
            put(x + 0.12, x + w - 0.12, 0.05, 2.5, if (k + salt) % 3 == 0 { GATE } else { SHOP });
        }
        put(0.4, len - 0.4, 2.62, 3.15, SIGNS[salt % SIGNS.len()]);
        return out;
    }
    if front && ground {
        // a gate for the car, the door, a window in what is left
        let mut x = 0.4;
        if len >= 7.5 && salt % 4 != 0 {
            put(x, x + 2.7, 0.05, 2.35, GATE);
            x += 3.1;
        }
        put(x, x + 0.95, 0.05, 2.15, DOOR);
        x += 1.35;
        if len - x >= 1.8 {
            window(&mut put, x + (len - x) / 2.0, 1.4, 1.0, 2.15);
        }
        return out;
    }
    // (the sides stand by the neighbours': fewer windows there)
    let every = if front || shop { 3.0 } else { 4.5 };
    let n = (len / every).floor().max(1.0);
    for k in 0..n as usize {
        window(&mut put, len * (k as f32 + 0.5) / n, 1.3, 1.0, 2.1);
    }
    out
}

/// Paint them: `target` is where each face's corners lie on `img` (0..1).
pub fn paint(s: &Spec, mesh: &Mesh, target: &[Vec<Vec2>], img: &mut image::RgbaImage) {
    let size = img.width() as f32;
    let salt = (s.wall[0] as usize + s.wall[2] as usize) + (s.rings[0].iter().map(|p| p.x + p.y).sum::<f64>() * 10.0) as usize;
    let storey = (s.eaves / s.levels as f64) as f32;
    for (fi, f) in mesh.faces.iter().enumerate() {
        if !matches!(f.material, GROUND | UPPER) {
            continue;
        }
        let pts: Vec<Vec3> = f.verts.iter().map(|v| mesh.positions[*v as usize]).collect();
        // the wall's foot: its lowest edge
        let low = pts.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        let feet: Vec<usize> = (0..pts.len()).filter(|&i| (pts[i].z - low).abs() < 0.01).collect();
        let (Some(&a), Some(&b)) = (feet.first(), feet.get(1)) else { continue };
        let (a, b) = if (a + 1) % pts.len() == b { (a, b) } else { (b, a) };
        let len = (pts[b] - pts[a]).length();
        let ground = low < 0.5;
        // (over one storey the wall is a gable or a parapet: nothing on it)
        if len < 2.0 || low > (s.eaves as f32) - 1.5 {
            continue;
        }
        // where a metre along and a metre up go on the picture, by a third corner
        let along = (pts[b] - pts[a]) / len;
        let Some(c) = (0..pts.len()).max_by(|&i, &j| pts[i].z.total_cmp(&pts[j].z)) else { continue };
        let (cx, cz) = ((pts[c] - pts[a]).dot(along), pts[c].z - low);
        if cz < 1.0 {
            continue;
        }
        let u = (target[fi][b] - target[fi][a]) / len;
        let v = (target[fi][c] - target[fi][a] - u * cx) / cz;
        let front = pts[a].y.abs() < 0.05 && pts[b].y.abs() < 0.05;
        let storeys = if ground { 1 } else { s.levels.saturating_sub(1).max(1) };
        for k in 0..storeys {
            let foot = storey * k as f32;
            for p in panels(s, front, ground, len, storey, salt + k as usize) {
                let at = |x: f32, z: f32| (target[fi][a] + u * x + v * (z + foot)) * size;
                let [x0, x1, z0, z1] = p.at;
                let q = [at(x0, z0), at(x1, z0), at(x1, z1), at(x0, z1)];
                let colour = image::Rgba([p.colour[0], p.colour[1], p.colour[2], 255]);
                fill_triangle(img, [q[0], q[1], q[2]], colour, false);
                fill_triangle(img, [q[0], q[2], q[3]], colour, false);
            }
        }
    }
}
