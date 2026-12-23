//! The trucks' lamps, ported from OpenMTM2 `src/render/truck-object.js` (`createLamps`'s and `createRichLamps`'s beams,
//! `lensTexture`) and `src/render/light-beam.js` (`beamGeometry`, `beamMaterial`, and with "Truck lamps" `shaftGeometry`,
//! `shaftMaterial`, `aimShaft`): the frame's lenses and beams as world-space triangles, drawn by `shaders/glow.wgsl`
//! added to the picture. Which lamp is lit, how bright and where it aims are the app's (`omc_rules::truck_lights`); this
//! only draws them. OMC departs from OpenMTM2's camera-facing lens sprites: a truck's lens is the game's flat bitmap
//! decal on its body, aimed by the lamp and mirrored for lamps on the body's right (`x > 0`), so it rolls and tips with
//! the truck (MONSTER_EXE_ANALYSIS.md 11b, `lens_decal`, `decal_axes`). The lens art also contains optical glow, which
//! must not collapse edge-on: `truck_lens` keeps the central lit glass on the body and draws the surrounding soft light
//! facing the eye, with complementary weights. With ray-traced lamp shadows, a beam is its lamp's light in the air
//! (`lamp_shaft`, `lamp_strength`, lamps.wgsl); its glass and glare (`lamp_glare`) use the same split.
//! The start gantry's glows stay camera-facing.

use crate::scene::Beam;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};

/// The cone's sides, and how its fuzz repeats: twice around, once every 12 ft along (at least once).
const BEAM_SIDES: usize = 24;
const BEAM_TEXTURE_FEET: f32 = 12.0;
const BEAM_TEXTURE_AROUND: f32 = 2.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub(crate) struct GlowVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub along: f32,
    pub strength: f32,
    pub layer: u32,
    pub kind: u32,
    pub normal: [f32; 3],
}

/// A run of the frame's glow vertices drawn with one texture array.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlowRun {
    pub array: usize,
    pub first: u32,
    pub count: u32,
}

/// Appends `verts` as a run of `array`, joined to the last run when it is the same array.
pub(crate) fn push_run(runs: &mut Vec<GlowRun>, out: &mut Vec<GlowVertex>, array: usize, verts: &[GlowVertex]) {
    let first = out.len() as u32;
    out.extend_from_slice(verts);
    match runs.last_mut() {
        Some(r) if r.array == array && r.first + r.count == first => r.count += verts.len() as u32,
        _ => runs.push(GlowRun { array, first, count: verts.len() as u32 }),
    }
}

/// How a lens is drawn (glow.wgsl `kind`): the base look's, its bitmap at an opacity; with "Truck lamps" its bitmap
/// glowing past white, or for a lamp without one a soft round glow in its tone (truck-object.js `lensTexture`). With
/// ray-traced lamp shadows besides (`lamp_glare`): a lamp with a beam its lit glass and glare in its tone (`Glare`), any
/// other its bitmap's shape in its tone (`Toned`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LensKind {
    Base,
    Soft([f32; 3]),
    Bitmap,
    Glare([f32; 3]),
    Toned([f32; 3]),
}

/// A lens quad `half * 2` across in its own plane (`right`, `up` its axes in the scene) at `centre`, its bitmap at
/// `strength` (the base look's opacity, "Truck lamps"' glow). Its bitmap's first row is at the top of the quad, so a
/// decal on the body stands the right way up as the truck does (v = 0 is a texture's first row in WebGPU).
#[allow(clippy::too_many_arguments)]
pub(crate) fn lens_quad(centre: Vec3, half: f32, right: Vec3, up: Vec3, strength: f32, layer: u32, kind: LensKind) -> [GlowVertex; 6] {
    let (kind, tone) = match kind {
        LensKind::Base => (0, [0.0, 1.0, 0.0]),
        LensKind::Soft(tone) => (2, tone),
        LensKind::Bitmap => (3, [0.0, 1.0, 0.0]),
        LensKind::Glare(tone) => (6, tone),
        LensKind::Toned(tone) => (7, tone),
    };
    let corner = |sx: f32, sy: f32, uv: [f32; 2]| GlowVertex {
        pos: (centre + right * (sx * half) + up * (sy * half)).to_array(),
        uv,
        along: 0.0,
        strength,
        layer,
        kind,
        normal: tone,
    };
    let (a, b, c, d) = (corner(-1.0, -1.0, [0.0, 1.0]), corner(1.0, -1.0, [1.0, 1.0]), corner(1.0, 1.0, [1.0, 0.0]), corner(-1.0, 1.0, [0.0, 0.0]));
    [a, b, c, a, c, d]
}

/// How far a lens decal stands off its body along the lamp's aim, feet: a hair, to keep it off the panel's own depth
/// without floating off the body as OpenMTM2's sprite pulled toward the eye did.
const LENS_LIFT_FT: f32 = 0.03;

/// A lens decal's axes in its body's scene frame (MONSTER_EXE_ANALYSIS.md 11b: rotated by its heading, mirrored for
/// lamps with `x > 0`): `body_up` is the body's up axis, `aim` the lamp's aim (scene axes), `mirror` flips the quad left
/// to right for a lamp on the body's right. The quad faces along `aim`; its right is the viewer's right seen from its
/// front (`body_up x aim`), its up perpendicular in the lamp's vertical plane. None for a vertical or zero aim.
pub(crate) fn decal_axes(body_up: Vec3, aim: Vec3, mirror: bool) -> Option<(Vec3, Vec3)> {
    let n = aim.normalize_or_zero();
    let right = body_up.cross(n);
    let r = right.normalize_or_zero();
    if r == Vec3::ZERO {
        return None;
    }
    let up = n.cross(r);
    Some((if mirror { -r } else { r }, up))
}

/// A lamp's lens as the game draws it: a flat bitmap decal on its body (MONSTER_EXE_ANALYSIS.md 11b), not a
/// camera-facing sprite. `at` is the lamp's place in the body's scene frame, `aim` its aim there, `mirror` true for a
/// lamp with body x > 0. It turns with the body's matrix, stands off the panel along its aim by `LENS_LIFT_FT`, and is
/// laid out by `lens_quad`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lens_decal(body: &Mat4, at: Vec3, aim: Vec3, half: f32, strength: f32, layer: u32, kind: LensKind, mirror: bool) -> [GlowVertex; 6] {
    let local_aim = aim.normalize_or(Vec3::NEG_Z);
    let (r, u) = decal_axes(Vec3::Y, local_aim, mirror).unwrap_or((Vec3::X, Vec3::Y));
    let normal = body.transform_vector3(local_aim).normalize_or(Vec3::NEG_Z);
    let centre = body.transform_point3(at) + normal * LENS_LIFT_FT;
    lens_quad(centre, half, body.transform_vector3(r), body.transform_vector3(u), strength, layer, kind)
}

/// A lens's axes turned with its truck, still facing the camera (`right`, `up` its axes in
/// the scene), but its up the truck's (`body_up`, scene) as the camera sees it, so it rolls and tips as the truck does
/// rather than standing upright on the screen as three.js's sprite does; going over to the camera's up as the truck's
/// comes to point at the eye, where it has no way on the screen.
fn turned_with(right: Vec3, up: Vec3, body_up: Vec3) -> (Vec3, Vec3) {
    let (a, b) = (body_up.dot(right), body_up.dot(up));
    let seen = a.hypot(b);
    // How much of the truck's up shows on the screen: from a tenth to four tenths the lens goes over to it.
    let t = ((seen / body_up.length().max(1e-6) - 0.1) / 0.3).clamp(0.0, 1.0);
    let k = t * t * (3.0 - 2.0 * t);
    let (a, b) = if seen > 1e-6 { (a / seen * k, b / seen * k + 1.0 - k) } else { (0.0, 1.0) };
    let n = a.hypot(b);
    if n < 1e-4 {
        return (right, up);
    }
    let (s, c) = (a / n, b / n);
    (right * c - up * s, right * s + up * c)
}

/// The central glass is on the truck, but the soft optical halo must retain its apparent width at grazing angles.
/// Weight only the centre of the lens art on the body; the rest is a view-facing halo. The shader uses `along` on
/// lens vertices as a signed core/halo weight (zero for the original unsplit effect). The complementary weights
/// preserve additive brightness when the layers coincide, rather than doubling the lamp's intensity.
/// A purely procedural soft glow has no physical glass image and stays entirely view-facing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn truck_lens(body: &Mat4, at: Vec3, aim: Vec3, eye: Vec3, right: Vec3, up: Vec3, radius: f32, half: f32,
    strength: f32, layer: u32, kind: LensKind, mirror: bool) -> ([GlowVertex; 6], Option<[GlowVertex; 6]>) {
    let world = body.transform_point3(at);
    let to_eye = eye - world;
    let distance = to_eye.length();
    let toward = to_eye.normalize_or_zero();
    let normal = body.transform_vector3(aim).normalize_or_zero();
    let facing = normal.dot(toward);
    // Fade the physical core away at grazing angles, where the model's own lamp face is still visible. Keep most
    // of the soft halo even straight on (the bitmap often has a baked-in glow rather than a hard glass outline).
    let t = ((facing - 0.25) / 0.65).clamp(0.0, 1.0);
    let core_weight = if matches!(kind, LensKind::Soft(_)) { 0.0 } else { 0.65 * t * t * (3.0 - 2.0 * t) };
    // A small depth-only pull avoids clipping the halo on the panel. The shift is along the actual viewing ray,
    // so the screen-space centre cannot drift from its lamp. Shrink by the same fraction to preserve its apparent
    // size. The analytic traced glare needs the old glass-sized clearance to avoid being cut by its housing.
    let clearance = radius * 0.5 + if matches!(kind, LensKind::Glare(_)) { half * (2.0 / GLARE_SPAN) } else { 0.0 };
    let pull = clearance.max(0.0).min(distance * 0.25);
    let scale = if distance > 1e-6 { 1.0 - pull / distance } else { 1.0 };
    let (right, up) = turned_with(right, up, body.transform_vector3(Vec3::Y));
    let mut halo = lens_quad(world + toward * pull, half * scale, right, up, strength, layer, kind);
    for v in &mut halo {
        v.along = -core_weight;
        if mirror { v.uv[0] = 1.0 - v.uv[0]; }
    }
    let core = (core_weight > 0.0).then(|| {
        let mut quad = lens_decal(body, at, aim, half, strength, layer, kind, mirror);
        for v in &mut quad { v.along = core_weight; }
        quad
    });
    (halo, core)
}

/// A beam (`beamGeometry`): an open cone of 24 sides from `at` along `dir` (both in the body's scene frame), placed by
/// the body's matrix, at `intensity`. three.js's `CylinderGeometry` laid along +z: the rim at v = 1, the lamp at 0.
pub(crate) fn beam_cone(body: &Mat4, at: Vec3, dir: Vec3, beam: &Beam, intensity: f32) -> Vec<GlowVertex> {
    let rot = Quat::from_rotation_arc(Vec3::Z, dir.normalize_or(Vec3::Z));
    let place = *body * Mat4::from_rotation_translation(rot, at);
    let turn = glam::Mat3::from_mat4(place);
    let (len, base, rim) = (beam.length.max(1e-3), beam.base.max(0.01), beam.rim.max(0.01));
    let slope = (base - rim) / len;
    let repeat = [BEAM_TEXTURE_AROUND, (len / BEAM_TEXTURE_FEET).max(1.0)];
    let vertex = |i: usize, top: bool| {
        let u = i as f32 / BEAM_SIDES as f32;
        let theta = u * std::f32::consts::TAU;
        let (s, c) = theta.sin_cos();
        let r = if top { rim } else { base };
        // The cylinder's (r sin, y, r cos), turned by rotateX(pi / 2): (x, -z, y).
        let local = Vec3::new(r * s, -r * c, if top { len } else { 0.0 });
        let normal = turn * Vec3::new(s, -c, slope).normalize();
        let v = if top { 1.0 } else { 0.0 };
        GlowVertex { pos: place.transform_point3(local).to_array(), uv: [u * repeat[0], v * repeat[1]], along: v, strength: intensity, layer: beam.fuzz.map(|f| f.layer).unwrap_or(0), kind: 1, normal: normal.to_array() }
    };
    let mut out = Vec::with_capacity(BEAM_SIDES * 6);
    for i in 0..BEAM_SIDES {
        let (a, b, c, d) = (vertex(i, false), vertex(i + 1, false), vertex(i + 1, true), vertex(i, true));
        out.extend([a, b, c, a, c, d]);
    }
    out
}

/// A vertex of a beam as light in the air (glow.wgsl `vs_shaft`): where it is (scene), where in the beam's own frame,
/// the eye in that frame, the beam's shape (length, radius at the lamp and at its end, 1 with the eye inside), its
/// colour times its intensity, and the lamp (scene), which the ray-traced lamps trace back to (glow.wgsl
/// `RT_LAMP_SHADOWS`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
pub(crate) struct ShaftVertex {
    pub pos: [f32; 3],
    pub local: [f32; 3],
    pub eye: [f32; 3],
    pub shape: [f32; 4],
    pub tint: [f32; 3],
    pub lamp: [f32; 3],
}

/// The vertices of one beam as light in the air (`shaft`): twelve a side (glow.wgsl `SHAFT_VERTS`).
pub(crate) const SHAFT_VERTS: usize = BEAM_SIDES * 12;

/// A beam's lamp, frame and shape in the scene, read back from its `SHAFT_VERTS` vertices (`shaft`): its first side's
/// ring point (0, -radius at the lamp, 0), the lamp (0, 0, 0) and the end (0, 0, length) are its vertices 0, 6 and 9.
/// The beam is a lamp's light in the air (`lamp_shaft`), whose light reaches on past it (`LAMP_REACH` against
/// `AIR_REACH`). The ways its map holds (rt_beams.wgsl) are those its lamp's light goes along (lamps.wgsl), the cone
/// through its lens (its radius at the lamp) from `lamp_back` behind it. With `lights` its light lights what it falls on
/// (lamps.wgsl `lamps_light_of`). For the beams' maps the rays trace (rt.rs `trace_beams`).
pub(crate) fn shaft_frame(v: &[ShaftVertex], lights: bool) -> crate::rt::BeamFrame {
    let lamp = Vec3::from(v[6].pos);
    let z = (Vec3::from(v[9].pos) - lamp).normalize_or(Vec3::Z);
    let y = (lamp - Vec3::from(v[0].pos)).normalize_or(Vec3::Y);
    let x = y.cross(z);
    let w = |a: Vec3| [a.x, a.y, a.z, 0.0];
    let [len, base, rim, _] = v[0].shape;
    let [r, g, b] = v[0].tint;
    let slope = (rim - base).max(0.01) / len;
    let reach = len * (LAMP_REACH / AIR_REACH);
    crate::rt::BeamFrame { lamp: [lamp.x, lamp.y, lamp.z, len], x: w(x), y: w(y), z: w(z), shape: [reach, base, base + slope * reach, slope], light: [r, g, b, lights as u32 as f32] }
}

/// A lamp's light across its beam goes out this many times as wide as its drawn cone (lamps.wgsl `lamp_profile`). At
/// 1.3 (its bell the drawn cone's) a headlight lit a spot some 11 degrees across against its pool's 49 and more, and
/// the road was dark about it (user, 2026-12-17): its bell is now twice the cone's.
pub(crate) const LAMP_OUTER: f32 = 2.6;
/// How far a lamp's light reaches, as a share of its drawn cone's length: as far as its pool did (`POOL_REACH`).
const LAMP_REACH: f32 = omc_rules::truck_lights::POOL_REACH as f32;
/// How far its light in the air is drawn, as a share of the cone's length, let down to nothing there (glow.wgsl
/// `lamp_air`): past it the air it lights shows little, and the beams' frusta would cover much more of the picture.
const AIR_REACH: f32 = 1.5;
/// Where along its drawn cone a lamp lights the ground as strongly as its truck's pool did, as a share of the cone's
/// length (`lamp_strength`; lamps.wgsl `LAMP_GROUND_AT` is it over `LAMP_REACH`): nearer, more strongly, as a lamp does;
/// farther, less. At 0.6 with the light falling off as the square the road was dark past the cone (user, 2026-12-17).
const LAMP_AT: f32 = 1.0;
/// The share of its truck's pool a headlight's light is: a pair of them light as one pool did.
pub(crate) const LAMP_SHARE: f32 = 0.5;
/// The least radius of a lamp's lens, feet: a headlight's glass is some inches across, though a cone may start at a point.
const LAMP_LENS: f32 = 0.25;

/// A lamp's lens and the slope of its light (`lamp_shaft`): the lens as wide as its drawn cone where it leaves the lamp
/// (no less than `LAMP_LENS`), the light going out `LAMP_OUTER` times as wide as the cone.
fn lamp_lens(beam: &Beam) -> (f32, f32) {
    let (len, base) = (beam.length.max(1e-3), beam.base.max(0.01));
    (base.max(LAMP_LENS), (beam.rim.max(0.01) - base).max(0.01) / len * LAMP_OUTER)
}

/// How far behind its lamp a lamp's light comes from, feet (lamps.wgsl `lamp_back`): the lamp is its lens, not a point,
/// its light the cone through the lens from a point that far back, so the beam leaves it as wide as the lens and its
/// light by the lamp is finite.
fn lamp_back(beam: &Beam) -> f32 {
    let (lens, slope) = lamp_lens(beam);
    lens / slope
}

/// The strength of a lamp's light (lamps.wgsl, its light falling off from where it comes from, `lamp_back`: in the air as
/// the square of the distance, on the ground as the distance), so that `LAMP_AT` along its drawn cone, straight ahead, it
/// gives `share` of what a pool of `strength` (renderer.rs `PoolLight`, which does not fall off) gave there.
pub(crate) fn lamp_strength(beam: &Beam, strength: f32, share: f32) -> f32 {
    let at = LAMP_AT * beam.length.max(1e-3) + lamp_back(beam);
    share * strength * at * at
}

/// A beam as its lamp's light in the air (`shaft`, lamps.wgsl): the frustum its light fills, from its lens (`lamp_lens`)
/// out to `AIR_REACH` times the drawn cone's length and as wide as it goes, in `light` (its colour times
/// `lamp_strength`).
pub(crate) fn lamp_shaft(body: &Mat4, at: Vec3, dir: Vec3, beam: &Beam, eye: Vec3, light: [f32; 3]) -> Vec<ShaftVertex> {
    let (lens, slope) = lamp_lens(beam);
    let reach = beam.length.max(1e-3) * AIR_REACH;
    shaft(body, at, dir, &Beam { length: reach, base: lens, rim: lens + reach * slope, fuzz: None }, eye, light)
}

/// With ray-traced lamp shadows, "Truck lamps"' lens of a lamp with a beam is drawn as its light shows it (glow.wgsl
/// kind 6, `lamp_glare`): its lit glass, a disc within the lens its light leaves by (`lamp_lens`), and a glare about
/// it, gone by the edge of a quad this many lenses out each way.
pub(crate) const GLARE_SPAN: f32 = 3.0;
/// Its glass's strength as a share of OpenMTM2's lens's glow: the glass fills much more of its quad than the lens's
/// bitmap does, so as bright it would throw several times the light into the lens's glow (lens.rs) and wash out the
/// picture about it.
const GLARE_GLASS: f32 = 0.35;
/// How much brighter its glass and glare are seen straight down its light than from beside its beam: they follow its
/// light toward the eye (lamps.wgsl `lamp_profile`), on top of the lens's own fade as the lamp turns from the eye
/// (truck_lights.rs `rich_lens`).
const GLARE_IN_BEAM: f32 = 1.0;
/// A lamp's glass and glare as drawn (`lamp_glare`): half its side (scene feet) and its strength against white.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Glare {
    pub half: f32,
    pub strength: f32,
}

/// A lamp's light across its beam (lamps.wgsl `lamp_profile`): `u2` the square of the way's share of the widest way its
/// light goes (`LAMP_OUTER` times its drawn cone's).
fn lamp_profile(u2: f32) -> f32 {
    const FLOOR: f32 = 0.034047455;
    const BELL: f32 = 3.38;
    ((-BELL * u2).exp() - FLOOR).max(0.0) / (1.0 - FLOOR)
}

/// A lamp's glass and glare (glow.wgsl kind 6), with ray-traced lamp shadows: at the lamp's place on the body `at`
/// (scene), its glow `glow`, its aim `aim` (scene; none where its beam is not drawn this frame) and the eye `eye`.
/// Sized by the lens its light leaves by (`lamp_lens`), `GLARE_GLASS` of its glow and stronger as the eye comes into
/// its light (`GLARE_IN_BEAM`). The lit glass and optical glare are split by `truck_lens`.
pub(crate) fn lamp_glare(beam: &Beam, at: Vec3, glow: f32, aim: Option<Vec3>, eye: Vec3) -> Glare {
    let (lens, slope) = lamp_lens(beam);
    let toward = eye - at;
    let way = toward.normalize_or_zero();
    // The way to the eye against the lamp's aim, as a share of the widest way its light goes (lamps.wgsl's `u2`).
    let seen = aim.map_or(0.0, |a| {
        let c = a.normalize_or_zero().dot(way);
        if c <= 1e-3 {
            0.0
        } else {
            lamp_profile((1.0 - c * c).max(0.0) / (c * c * slope * slope))
        }
    });
    Glare { half: GLARE_SPAN * lens, strength: glow * GLARE_GLASS * (1.0 + GLARE_IN_BEAM * seen) }
}

/// A beam as light in the air (light-beam.js `shaftGeometry`, `aimShaft`): its frustum closed at both ends, from `at`
/// along `dir` (the body's scene frame) placed by the body's matrix, for the eye at `eye` (scene), in `tint` (its tone
/// times its intensity). The faces wind outward, so a face seen from outside is a front face.
pub(crate) fn shaft(body: &Mat4, at: Vec3, dir: Vec3, beam: &Beam, eye: Vec3, tint: [f32; 3]) -> Vec<ShaftVertex> {
    let rot = Quat::from_rotation_arc(Vec3::Z, dir.normalize_or(Vec3::Z));
    let place = *body * Mat4::from_rotation_translation(rot, at);
    let (len, base, rim) = (beam.length.max(1e-3), beam.base.max(0.01), beam.rim.max(0.01));
    let e = place.inverse().transform_point3(eye);
    let radius = base + (rim - base) / len * e.z;
    let inside = e.z > 0.0 && e.z < len && e.x.hypot(e.y) < radius;
    let shape = [len, base, rim, inside as u32 as f32];
    let lamp = place.transform_point3(Vec3::ZERO).to_array();
    let vertex = |local: Vec3| ShaftVertex { pos: place.transform_point3(local).to_array(), local: local.to_array(), eye: e.to_array(), shape, tint, lamp };
    let ring = |i: usize, top: bool| {
        let (s, c) = (i as f32 / BEAM_SIDES as f32 * std::f32::consts::TAU).sin_cos();
        let r = if top { rim } else { base };
        Vec3::new(r * s, -r * c, if top { len } else { 0.0 })
    };
    let mut out = Vec::with_capacity(BEAM_SIDES * 12);
    let (lamp, end) = (Vec3::ZERO, Vec3::new(0.0, 0.0, len));
    for i in 0..BEAM_SIDES {
        let (a, b, c, d) = (ring(i, false), ring(i + 1, false), ring(i + 1, true), ring(i, true));
        out.extend([a, b, c, a, c, d, lamp, b, a, end, d, c].map(vertex));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::TextureRef;

    #[test]
    fn the_ground_light_matches_its_pool_where_the_strength_says() {
        let at = LAMP_AT / LAMP_REACH;
        assert!(include_str!("shaders/lamps.wgsl").contains(&format!("const LAMP_GROUND_AT: f32 = {at};")), "lamps.wgsl LAMP_GROUND_AT != {at}");
    }

    #[test]
    fn a_beam_runs_from_the_lamp_along_its_aim() {
        let beam = Beam { length: 75.0, base: 0.5, rim: 10.0, fuzz: Some(TextureRef { array: 0, layer: 3 }) };
        let v = beam_cone(&Mat4::IDENTITY, Vec3::new(1.0, 3.0, -8.0), Vec3::new(0.0, 0.0, -1.0), &beam, 0.14);
        assert_eq!(v.len(), 24 * 6);
        let lamp = v.iter().filter(|p| p.along == 0.0).map(|p| (Vec3::from(p.pos) - Vec3::new(1.0, 3.0, -8.0)).length()).fold(0.0f32, f32::max);
        assert!((lamp - 0.5).abs() < 1e-4, "the lamp's end is the base radius about it");
        assert!(v.iter().filter(|p| p.along == 1.0).all(|p| (p.pos[2] - (-83.0)).abs() < 1e-3), "the rim 75 ft along the aim");
        assert_eq!(v[0].layer, 3);
        assert!((v.iter().map(|p| p.uv[1]).fold(0.0f32, f32::max) - 75.0 / 12.0).abs() < 1e-4);
    }

    #[test]
    fn a_lens_faces_the_camera() {
        let q = lens_quad(Vec3::new(0.0, 5.0, 0.0), 0.5, Vec3::X, Vec3::Y, 0.7, 2, LensKind::Base);
        assert_eq!(q[0].pos, [-0.5, 4.5, 0.0]);
        assert_eq!(q[2].pos, [0.5, 5.5, 0.0]);
        assert!(q.iter().all(|v| v.strength == 0.7 && v.kind == 0));
        let soft = lens_quad(Vec3::ZERO, 1.3, Vec3::X, Vec3::Y, 7.0, 0, LensKind::Soft([1.0, 0.92, 0.8]));
        assert!(soft.iter().all(|v| v.kind == 2 && v.normal == [1.0, 0.92, 0.8] && v.strength == 7.0));
    }

    #[test]
    fn a_shaft_is_its_beams_frustum_closed_and_wound_outward() {
        let beam = Beam { length: 75.0, base: 0.5, rim: 10.0, fuzz: None };
        let v = shaft(&Mat4::IDENTITY, Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, 0.0, -1.0), &beam, Vec3::new(0.0, 3.0, 20.0), [1.0; 3]);
        assert_eq!(v.len(), 24 * 12);
        // Behind the lamp: outside it; the eye in the beam's frame on its axis, 20 ft behind.
        assert_eq!(v[0].shape[3], 0.0);
        assert!((v[0].eye[2] + 20.0).abs() < 1e-3 && v[0].eye[0].abs() < 1e-3);
        // Every face's normal (by its winding) points away from the beam's axis or out of its ends.
        for t in v.chunks(3) {
            let (a, b, c) = (Vec3::from(t[0].local), Vec3::from(t[1].local), Vec3::from(t[2].local));
            let n = (b - a).cross(c - a);
            let mid = (a + b + c) / 3.0;
            let out = if n.z.abs() > n.truncate().length() { Vec3::new(0.0, 0.0, if mid.z < 1.0 { -1.0 } else { 1.0 }) } else { Vec3::new(mid.x, mid.y, 0.0) };
            assert!(n.dot(out) > 0.0, "a face wound inward at {mid}");
        }
        let inside = shaft(&Mat4::IDENTITY, Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), &beam, Vec3::new(0.0, 0.0, -30.0), [1.0; 3]);
        assert_eq!(inside[0].shape[3], 1.0);
    }

    /// The frame read back from a shaft's vertices places every vertex: lamp + x * local.x + y * local.y + z * local.z.
    #[test]
    fn a_shafts_frame_is_read_back_from_its_vertices() {
        let beam = Beam { length: 75.0, base: 0.5, rim: 10.0, fuzz: None };
        let body = Mat4::from_rotation_translation(Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.2), Vec3::new(30.0, 4.0, -12.0));
        let v = shaft(&body, Vec3::new(1.0, 3.0, -8.0), Vec3::new(0.2, -0.1, -1.0), &beam, Vec3::new(0.0, 3.0, 20.0), [1.0; 3]);
        assert_eq!(v.len(), SHAFT_VERTS);
        let f = shaft_frame(&v, true);
        let axis = |a: [f32; 4]| Vec3::new(a[0], a[1], a[2]);
        for p in &v {
            let l = Vec3::from(p.local);
            let at = axis(f.lamp) + axis(f.x) * l.x + axis(f.y) * l.y + axis(f.z) * l.z;
            assert!((at - Vec3::from(p.pos)).length() < 1e-3, "{at} against {:?}", p.pos);
        }
        // Its light reaches on past the beam drawn (`LAMP_REACH` against `AIR_REACH`), as wide.
        let k = LAMP_REACH / AIR_REACH;
        assert!((f.shape[0] - 75.0 * k).abs() < 1e-3 && f.shape[1] == 0.5 && (f.shape[2] - (0.5 + 9.5 * k)).abs() < 1e-3);
        assert!((f.shape[3] - 9.5 / 75.0).abs() < 1e-6);
        assert_eq!(f.lamp[3], 75.0);
        assert_eq!(f.light, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(shaft_frame(&v, false).light[3], 0.0);
    }

    /// A lamp's light in the air is drawn half again its drawn cone's length and `LAMP_OUTER` as wide, from its lens: the
    /// cone through the lens from `lamp_back` behind it. A pair of them, `LAMP_AT` of the cone along, light as its truck's
    /// pool did.
    #[test]
    fn a_lamps_light_reaches_past_its_drawn_cone() {
        let beam = Beam { length: 75.0, base: 0.5, rim: 10.0, fuzz: None };
        let v = lamp_shaft(&Mat4::IDENTITY, Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, 0.0, -1.0), &beam, Vec3::new(0.0, 3.0, 20.0), [2.0; 3]);
        let [len, base, rim, _] = v[0].shape;
        assert_eq!((len, base), (112.5, 0.5));
        let slope = LAMP_OUTER * 9.5 / 75.0;
        assert!(((rim - base) / len - slope).abs() < 1e-6);
        assert_eq!(v[0].tint, [2.0; 3]);
        let back = lamp_back(&beam);
        assert!((back - 0.5 / slope).abs() < 1e-4 && (rim / (len + back) - base / back).abs() < 1e-5);
        let s = lamp_strength(&beam, 2.4, LAMP_SHARE);
        assert!((2.0 * s / (LAMP_AT * 75.0 + back).powi(2) - 2.4).abs() < 1e-4);
        // A cone from a point still leaves a lens.
        let point = Beam { length: 40.0, base: 0.0, rim: 3.0, fuzz: None };
        let v = lamp_shaft(&Mat4::IDENTITY, Vec3::ZERO, Vec3::Z, &point, Vec3::new(0.0, 3.0, 20.0), [1.0; 3]);
        assert_eq!(v[0].shape[1], LAMP_LENS);
        assert!((lamp_back(&point) - LAMP_LENS / (LAMP_OUTER * 2.99 / 40.0)).abs() < 1e-3);
    }

    /// With ray-traced lamp shadows a lamp's glass and glare are sized by the lens its light leaves by, stay at the
    /// lamp's place on its body and are stronger with the eye in its light.
    #[test]
    fn a_lamps_glare_is_its_lens_and_brighter_down_its_light() {
        let beam = Beam { length: 75.0, base: 0.5, rim: 10.0, fuzz: None };
        let eye = Vec3::new(0.0, 0.0, -40.0);
        let g = lamp_glare(&beam, Vec3::ZERO, 7.0, Some(Vec3::NEG_Z), eye);
        // A quad three lenses out each way, sized by the lens its light leaves by.
        assert!((g.half - 1.5).abs() < 1e-5);
        // Beside its beam, or with no beam drawn: its share of its glow; straight down its light, more by
        // `GLARE_IN_BEAM`.
        let side = 7.0 * GLARE_GLASS;
        assert!((lamp_glare(&beam, Vec3::ZERO, 7.0, Some(Vec3::X), eye).strength - side).abs() < 1e-5);
        assert!((lamp_glare(&beam, Vec3::ZERO, 7.0, None, eye).strength - side).abs() < 1e-5);
        assert!((g.strength - side * (1.0 + GLARE_IN_BEAM)).abs() < 1e-4);
        // At twice its drawn cone's edge its light is about an eighth of its middle's.
        let edge = lamp_glare(&beam, Vec3::ZERO, 7.0, Some(Vec3::new(19.0 / 75.0, 0.0, -1.0)), eye).strength / side - 1.0;
        assert!(edge > 0.1 * GLARE_IN_BEAM && edge < 0.15 * GLARE_IN_BEAM, "{edge}");
        // A cone from a point still has a lens.
        let point = Beam { length: 40.0, base: 0.0, rim: 3.0, fuzz: None };
        let far = lamp_glare(&point, Vec3::ZERO, 1.0, None, Vec3::new(0.0, 0.0, -100.0));
        assert!((far.half - GLARE_SPAN * LAMP_LENS).abs() < 1e-4);
    }

    #[test]
    fn a_lens_decal_lies_on_its_body_mirrored_on_the_right_and_turns_with_the_truck() {
        // A front lamp (scene aim -Z): its quad faces the front, its right the viewer's right there (-X).
        let q = lens_decal(&Mat4::IDENTITY, Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Z, 1.0, 0.5, 3, LensKind::Bitmap, false);
        assert!((q[0].pos[0] - 1.0).abs() < 1e-5 && (q[0].pos[1] - 4.0).abs() < 1e-5 && (q[0].pos[2] + LENS_LIFT_FT).abs() < 1e-5);
        // Its bitmap is upright: the top corners sample the bitmap's first row (v = 0), the bottom its last (v = 1).
        assert_eq!((q[0].uv, q[2].uv), ([0.0, 1.0], [1.0, 0.0]));
        // Mirrored for x > 0: the right-hand lamp's quad is flipped left to right.
        let m = lens_decal(&Mat4::IDENTITY, Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Z, 1.0, 0.5, 3, LensKind::Bitmap, true);
        assert!((m[0].pos[0] + q[0].pos[0]).abs() < 1e-5 && (m[0].pos[1] - q[0].pos[1]).abs() < 1e-5, "mirrored right");
        assert_eq!((q[0].kind, q[0].layer, q[0].strength), (3, 3, 0.5));
        // Left and right tail lamps angled outward mirror each other: the left unmirrored, the right (x > 0) mirrored.
        let h = 0.26f32;
        let (lr, lu) = decal_axes(Vec3::Y, Vec3::new(-h.sin(), 0.0, -h.cos()), false).unwrap();
        let (rr, ru) = decal_axes(Vec3::Y, Vec3::new(h.sin(), 0.0, -h.cos()), true).unwrap();
        assert!((lr.x + rr.x).abs() < 1e-5 && (lr.y - rr.y).abs() < 1e-5 && (lr.z - rr.z).abs() < 1e-5, "mirrored right axis: {lr} {rr}");
        assert!((lu - ru).length() < 1e-5);
        // A body rolled and yawed carries the decal with it: its face is the body's turned aim.
        let body = Mat4::from_rotation_translation(Quat::from_euler(glam::EulerRot::YXZ, 0.7, 0.0, 1.1), Vec3::new(10.0, 2.0, -4.0));
        let aim = Vec3::new(0.2, -0.1, -0.97).normalize();
        let rq = lens_decal(&body, Vec3::new(0.5, 3.0, 1.0), aim, 0.8, 1.0, 0, LensKind::Base, false);
        let face = (Vec3::from(rq[1].pos) - Vec3::from(rq[0].pos)).cross(Vec3::from(rq[2].pos) - Vec3::from(rq[0].pos)).normalize();
        let expect = body.transform_vector3(aim).normalize();
        assert!((face - expect).length() < 1e-4, "the decal's face turns with the body: {face} vs {expect}");
        assert_eq!(decal_axes(Vec3::Y, Vec3::Y, false), None, "a vertical aim has no heading");
        let glare = lens_decal(&Mat4::IDENTITY, Vec3::ZERO, Vec3::NEG_Z, 1.0, 2.0, 0, LensKind::Glare([1.0, 0.92, 0.8]), false);
        assert!(glare.iter().all(|v| v.kind == 6 && v.normal == [1.0, 0.92, 0.8] && v.strength == 2.0));
        let toned = lens_decal(&Mat4::IDENTITY, Vec3::ZERO, Vec3::NEG_Z, 1.0, 2.0, 4, LensKind::Toned([1.0, 0.045, 0.02]), false);
        assert!(toned.iter().all(|v| v.kind == 7 && v.layer == 4));
    }
    #[test]
    fn truck_lens_halo_stays_round_at_grazing_angles_and_is_anchored_to_the_lamp() {
        let body = Mat4::from_rotation_translation(Quat::from_rotation_y(0.6), Vec3::new(2.0, 4.0, -8.0));
        let at = Vec3::new(0.7, 0.2, -2.0);
        let aim = Vec3::NEG_Z;
        let world = body.transform_point3(at);
        let normal = body.transform_vector3(aim);
        let side = body.transform_vector3(Vec3::X);
        for kind in [LensKind::Base, LensKind::Bitmap, LensKind::Toned([1.0, 0.0, 0.0]), LensKind::Glare([1.0; 3]), LensKind::Soft([1.0; 3])] {
            let eye = world + side * 20.0;
            let right = Vec3::Y.cross(side).normalize();
            let (halo, core) = truck_lens(&body, at, aim, eye, right, Vec3::Y, 0.8, 1.4, 4.0, 7, kind, false);
            let a = Vec3::from(halo[0].pos);
            let b = Vec3::from(halo[1].pos);
            let c = Vec3::from(halo[2].pos);
            let midpoint = (a+c)*0.5;
            assert!(core.is_none(), "grazing core must not create a flat floating stripe");
            assert!((midpoint-world).cross(side).length() < 1e-5);
            assert!((b-a).dot(side).abs() < 1e-5 && (c-b).dot(side).abs() < 1e-5);
            assert!(((b-a).length() - (c-b).length()).abs() < 1e-5);
            assert!(((b-a).length() / (eye-midpoint).length() - 2.8/20.0).abs() < 1e-5);
            let front = world + normal * 20.0;
            let right = Vec3::Y.cross(normal).normalize();
            let (halo, core) = truck_lens(&body, at, aim, front, right, Vec3::Y, 0.8, 1.4, 4.0, 7, kind, true);
            if matches!(kind, LensKind::Soft(_)) {
                assert!(core.is_none());
                assert_eq!(halo[0].along, 0.0);
            } else {
                let core = core.unwrap();
                assert!((halo[0].along + core[0].along).abs() < 1e-6);
                assert!((core[0].along - 0.65).abs() < 1e-6);
                let centre = (Vec3::from(core[0].pos)+Vec3::from(core[2].pos))*0.5;
                assert!((centre-world-normal*LENS_LIFT_FT).length() < 1e-5);
                assert_eq!(halo[0].uv[0], 1.0, "mirror the halo's bitmap too");
            }
        }
    }

    #[test]
    fn lens_halo_is_rebuilt_for_each_camera_including_the_mirror() {
        let at = Vec3::new(0.8, 3.0, 0.0);
        let first = at + Vec3::NEG_Z * 10.0;
        let second = at + Vec3::X * 10.0;
        let (main, _) = truck_lens(&Mat4::IDENTITY, at, Vec3::NEG_Z, first, Vec3::NEG_X, Vec3::Y, 1.0, 1.0, 1.0, 0, LensKind::Bitmap, false);
        let (mirror, _) = truck_lens(&Mat4::IDENTITY, at, Vec3::NEG_Z, second, Vec3::NEG_Z, Vec3::Y, 1.0, 1.0, 1.0, 0, LensKind::Bitmap, false);
        let normal = |q: [GlowVertex; 6]| (Vec3::from(q[1].pos)-Vec3::from(q[0].pos)).cross(Vec3::from(q[2].pos)-Vec3::from(q[0].pos)).normalize();
        assert!(normal(main).dot(normal(mirror)).abs() < 1e-6);
    }

}
