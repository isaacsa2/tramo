//! Objects with lamps made in one click, ready to edit further: a signal head of chosen lamps
//! on a pole (it links to a crossing's light program like OMSI 2's `Ampel_Kfz_1`: its lenses
//! face -y, lit by its script from the crossing's phase), and a street lamp that glows and
//! lights the ground at night.

use glam::{Mat4, Vec3};
use tramo_mesh::primitives::Primitive;
use tramo_mesh::{Material, Mesh, Model, Part};

use crate::editable::{Lamp, Light, LightKind, PartVar, Signal, Source, When};

/// A shape built, turned and moved into place, all its faces of one material.
fn shape(p: Primitive, m: Mat4, material: u32, smooth: bool) -> Mesh {
    let mut mesh = p.build();
    mesh.transform(m);
    for f in &mut mesh.faces {
        f.material = material;
        f.smooth = smooth && p.round();
    }
    mesh
}

/// A disc facing -y (a lens) of radius `r` and thickness `t`, its front at `y`.
fn lens(r: f32, t: f32, at: Vec3, material: u32) -> Mesh {
    shape(Primitive::Cylinder { radius: r, height: t, segments: 24 }, Mat4::from_translation(at) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), material, true)
}

/// What a signal's heads are built up in.
struct Heads {
    lamps: Vec<Lamp>,
    body: Mesh,
    parts: Vec<Part>,
    lights: Vec<Light>,
    vars: Vec<PartVar>,
    materials: Vec<Material>,
}

const PITCH: f32 = 0.265;

impl Heads {
    fn new(lamps: &[Lamp]) -> Heads {
        let lamps: Vec<Lamp> = if lamps.is_empty() { vec![Lamp::Red, Lamp::Yellow, Lamp::Green] } else { lamps.to_vec() };
        let mut materials = vec![
            Material::colored("Housing", [0.13, 0.14, 0.13, 1.0]),
            Material::colored("Pole", [0.45, 0.46, 0.47, 1.0]),
            Material::colored("Lens", [0.07, 0.07, 0.08, 1.0]),
        ];
        for lamp in &lamps {
            let c = lamp.rgb().map(|v| v as f32 / 255.0);
            materials.push(Material { name: format!("{} lit", lamp.var()), color: [c[0], c[1], c[2], 1.0], emissive: c, ..Default::default() });
        }
        Heads { lamps, body: Mesh::default(), parts: Vec::new(), lights: Vec::new(), vars: Vec::new(), materials }
    }

    fn high(&self) -> f32 {
        self.lamps.len() as f32 * PITCH + 0.08
    }

    /// One head with its foot at `at` (`board`: a dark board round it, as one hung over a
    /// road has).
    fn head(&mut self, at: Vec3, board: bool) {
        let (body_h, n) = (self.high(), self.vars.len() / self.lamps.len().max(1));
        self.body.append(&shape(Primitive::Cube { size: Vec3::new(0.32, 0.22, body_h) }, Mat4::from_translation(at + Vec3::new(0.0, 0.01, 0.0)), 0, false), 0);
        if board {
            self.body.append(&shape(Primitive::Cube { size: Vec3::new(0.62, 0.015, body_h + 0.28) }, Mat4::from_translation(at + Vec3::new(0.0, -0.06, -0.14)), 0, false), 0);
        }
        for (i, lamp) in self.lamps.iter().enumerate() {
            let z = body_h - 0.04 - PITCH * (i as f32 + 0.5);
            self.body.append(&lens(0.1, 0.02, at + Vec3::new(0.0, -0.1, z), 2), 0);
            self.body.append(&shape(Primitive::Cube { size: Vec3::new(0.26, 0.16, 0.012) }, Mat4::from_translation(at + Vec3::new(0.0, -0.18, z + 0.11)), 0, false), 0);
            // the lit lens: shown while the script has its variable on
            let name = if n == 0 { format!("{}Lit", lamp.var()) } else { format!("{}Lit{}", lamp.var(), n + 1) };
            self.parts.push(Part::new(&name, lens(0.098, 0.022, at + Vec3::new(0.0, -0.104, z), 3 + i as u32)));
            self.vars.push(PartVar { part: name, var: lamp.var().into(), value: 1.0 });
            self.lights.push(Light { kind: LightKind::Glow, pos: at + Vec3::new(0.0, -0.13, z), dir: Vec3::Y, color: lamp.rgb(), size: 0.3, range: 0.0, cone: Some((20.0, 50.0)), when: When::Var(lamp.var().into()), star: true, brightness: 1.0 });
        }
    }

    fn pole(&mut self, p: Primitive, m: Mat4) {
        self.body.append(&shape(p, m, 1, true), 0);
    }

    fn source(mut self, name: &str) -> Source {
        self.parts.insert(0, Part::new("Body", self.body));
        Source { name: name.into(), model: Model { parts: self.parts, materials: self.materials }, lights: self.lights, signal: Some(Signal { lamps: self.lamps }), part_vars: self.vars, ..Default::default() }
    }
}

/// A signal head of `lamps` (top to bottom) on a pole 3.2 m high.
pub fn signal_head(lamps: &[Lamp]) -> Source {
    let mut h = Heads::new(lamps);
    h.pole(Primitive::Cylinder { radius: 0.06, height: 3.2, segments: 16 }, Mat4::from_translation(Vec3::new(0.0, 0.12, 0.0)));
    h.head(Vec3::new(0.0, 0.0, 3.0), false);
    h.source("Signal head")
}

/// A signal of a wide road: a mast at the kerb with an arm `reach` metres over the lanes
/// (toward −x; `left`: toward +x), a head hung at its end and one on the mast at a driver's
/// height at the line.
pub fn signal_mast(reach: f32, left: bool) -> Source {
    let mut h = Heads::new(&[]);
    let side = if left { 1.0 } else { -1.0 };
    let (pole_y, arm_z) = (0.16, 6.0);
    h.pole(Primitive::Cone { radius_bottom: 0.1, radius_top: 0.07, height: arm_z + 0.15, segments: 16 }, Mat4::from_translation(Vec3::new(0.0, pole_y, 0.0)));
    h.pole(Primitive::Cylinder { radius: 0.05, height: reach + 0.15, segments: 12 }, Mat4::from_translation(Vec3::new(0.0, pole_y, arm_z)) * Mat4::from_rotation_y(side * std::f32::consts::FRAC_PI_2));
    // (its underside 5.4 m clear of the road: a bus and a lorry pass under it)
    let hang = arm_z + 0.06 - h.high() * 0.5;
    h.head(Vec3::new(side * reach, 0.0, hang), true);
    h.head(Vec3::new(0.0, 0.0, 2.5), false);
    h.source("Signal mast")
}

/// A street lamp: a pole 6 m high with an arm over the road (toward -y) and a head that
/// glows at night and lights the ground under it.
pub fn street_lamp() -> Source {
    let materials = vec![
        Material::colored("Pole", [0.42, 0.44, 0.45, 1.0]),
        Material { name: "Glass".into(), color: [1.0, 0.86, 0.6, 1.0], emissive: [0.0; 3], ..Default::default() },
        Material { name: "Glass lit".into(), color: [1.0, 0.86, 0.6, 1.0], emissive: [1.0, 0.82, 0.55], ..Default::default() },
    ];
    let mut body = Mesh::default();
    body.append(&shape(Primitive::Cone { radius_bottom: 0.11, radius_top: 0.06, height: 6.0, segments: 16 }, Mat4::IDENTITY, 0, true), 0);
    body.append(&shape(Primitive::Cylinder { radius: 0.04, height: 1.5, segments: 12 }, Mat4::from_translation(Vec3::new(0.0, 0.0, 5.9)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2), 0, true), 0);
    body.append(&shape(Primitive::Cube { size: Vec3::new(0.32, 0.6, 0.12) }, Mat4::from_translation(Vec3::new(0.0, -1.55, 5.85)), 0, false), 0);
    body.append(&shape(Primitive::Cube { size: Vec3::new(0.26, 0.5, 0.03) }, Mat4::from_translation(Vec3::new(0.0, -1.55, 5.83)), 1, false), 0);
    let glass = shape(Primitive::Cube { size: Vec3::new(0.26, 0.5, 0.03) }, Mat4::from_translation(Vec3::new(0.0, -1.55, 5.825)), 2, false);
    let at = Vec3::new(0.0, -1.55, 5.8);
    Source {
        name: "Street lamp".into(),
        model: Model { parts: vec![Part::new("Body", body), Part::new("GlassLit", glass)], materials },
        lights: vec![
            Light { kind: LightKind::Glow, pos: at, dir: Vec3::NEG_Z, color: [255, 214, 150], size: 1.6, range: 0.0, cone: None, when: When::Night, star: false, brightness: 0.9 },
            Light { kind: LightKind::Ground, pos: at, dir: Vec3::NEG_Z, color: [255, 214, 150], size: 0.0, range: 9.0, cone: None, when: When::Night, star: false, brightness: 1.0 },
        ],
        part_vars: vec![PartVar { part: "GlassLit".into(), var: "NightlightA".into(), value: 1.0 }],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mast_reaches_over_the_lanes_and_clears_a_bus() {
        for left in [false, true] {
            let s = signal_mast(5.0, left);
            let far = s.lights.iter().map(|l| l.pos.x).fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
            assert_eq!(far, if left { 5.0 } else { -5.0 });
            // six lamps, each lit part's variable one of the three
            assert_eq!((s.lights.len(), s.part_vars.len()), (6, 6));
            let names: std::collections::BTreeSet<_> = s.part_vars.iter().map(|v| v.part.clone()).collect();
            assert_eq!(names.len(), 6);
            // nothing over the road lower than 5.2 m, and the arm reaches the head
            let body = &s.model.parts[0].mesh;
            let over: Vec<_> = body.positions.iter().filter(|v| v.x.abs() > 1.0).collect();
            assert!(over.iter().all(|v| v.z > 5.2), "{:?}", over.iter().map(|v| v.z).fold(9.0f32, f32::min));
            assert!(body.positions.iter().any(|v| (v.x.abs() - 5.15).abs() < 0.01 && v.x.is_sign_positive() == left));
        }
    }

    #[test]
    fn a_signal_head_is_an_object_openomsi_reads_as_one() {
        let dir = std::env::temp_dir().join(format!("om-signal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let roots = crate::install::Roots { omsi: dir.join("omsi"), content: dir.join("content") };
        let src = signal_head(&[Lamp::Red, Lamp::Yellow, Lamp::Green]);
        let rel = crate::editable::new_rel(&roots, "M", "SignalHead");
        crate::editable::save(&roots, &rel, &src).unwrap();
        let path = omsi_cfg::resolve_path(&roots.content, &rel);
        let sco = omsi_scenery::sco::SceneryObject::load(&path).unwrap();
        assert!(sco.is_traffic_light);
        assert!(sco.traffic_lights.is_empty());
        // the body and a lit lens for each lamp, each lens shown by its variable
        assert_eq!(sco.model.meshes.len(), 4);
        assert_eq!(sco.model.meshes[1].visible.as_ref().map(|v| v.0.as_str()), Some("Red"));
        assert_eq!(sco.model.meshes[0].light_enh_2.len(), 3);
        assert!(path.parent().unwrap().join("script").join("signal.osc").is_file());
        let lamp = street_lamp();
        let rel2 = crate::editable::new_rel(&roots, "M", "Lamp");
        crate::editable::save(&roots, &rel2, &lamp).unwrap();
        let sco2 = omsi_scenery::sco::SceneryObject::load(&omsi_cfg::resolve_path(&roots.content, &rel2)).unwrap();
        assert_eq!(sco2.model.meshes.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
