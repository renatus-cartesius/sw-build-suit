//! Wings, control surfaces and jet engines: a simple, uncalibrated model.
//!
//! The game's own aerodynamics are closed. This is a flat-plate model with a stall: each wing
//! section, control surface or fin is a plate (normal along the part's local x, chord along y,
//! span along z) that takes a normal force from the air flowing across it, plus a small
//! skin-friction drag. A control surface turns its plate about the span axis by its input. Jet
//! engines are found as clusters of touching jet parts (intake, compressor, combustion chamber,
//! turbine, exhaust): a spool state follows the chamber's throttle, and every exhaust pushes the
//! vehicle from the nozzle towards the intake.

use crate::{VOXEL, Vector};

/// Normal force coefficient of a flat plate at angle of attack `alpha` (rad, -pi/2..pi/2): the
/// thin-plate slope 2*pi at small angles, saturating (stall) at 1.25.
pub fn normal_coefficient(alpha: f32) -> f32 {
    1.25 * (5.03 * alpha).tanh()
}

/// Force (N, world frame) of a plate in air moving at `v` (m/s, the air relative to nothing: the
/// plate's velocity through still air, so the force opposes it). `n`, `c`, `s` are the plate's
/// unit normal, chord and span axes; `delta` turns the plate about `s` (a control surface).
pub fn plate_force(n: Vector, c: Vector, s: Vector, delta: f32, v: Vector, rho: f32, area: f32, camber: f32) -> Vector {
    let (sd, cd) = delta.sin_cos();
    let n2 = n * cd + s.cross(n) * sd;
    let c2 = c * cd + s.cross(c) * sd;
    let vn = v.dot(n2);
    let vc = v.dot(c2);
    let speed2 = vn * vn + vc * vc;
    if speed2 < 1e-4 {
        return Vector::ZERO;
    }
    let q = 0.5 * rho * speed2;
    // Angle between the flow and the chord line, folded to -pi/2..pi/2.
    let alpha = vn.atan2(vc.abs());
    // `camber` is the normal force coefficient at zero angle of attack, along +n (a wing's aerofoil).
    let normal = -n2 * (q * area * (normal_coefficient(alpha) - camber));
    // Skin friction along the chord.
    let friction = -c2 * (vc.signum() * q * area * 0.015);
    normal + friction
}

/// Plate area (m^2) of a part from its solid voxels: the voxel count over its thickness along x.
pub fn plate_area(voxels: &[[i32; 3]]) -> f32 {
    if voxels.is_empty() {
        return 0.0;
    }
    let (lo, hi) = voxels.iter().fold((i32::MAX, i32::MIN), |(a, b), v| (a.min(v[0]), b.max(v[0])));
    voxels.len() as f32 / (hi - lo + 1) as f32 * VOXEL * VOXEL
}

/// A jet engine: a combustion chamber with the compressors and exhausts nearest to it.
#[derive(Debug, Clone)]
pub struct Jet {
    pub body: usize,
    pub chamber: usize,
    pub compressors: Vec<usize>,
    pub exhausts: Vec<usize>,
    /// Spool state, 0..1 of full speed.
    pub n: f32,
}

/// A jet part: (its index, `jet_engine_component_type`, body, origin in body-local metres).
pub struct JetPart {
    pub index: usize,
    pub kind: i64,
    pub body: usize,
    pub origin: Vector,
}

/// `jet_engine_component_type`: 0 intake, 1 compressor, 2 combustion chamber, 3 turbine, 4 exhaust.
pub const COMPRESSOR: i64 = 1;
pub const CHAMBER: i64 = 2;
pub const EXHAUST: i64 = 4;

/// One engine per combustion chamber. Every compressor and exhaust on the chamber's body belongs
/// to the nearest chamber, if within `reach` metres (the game joins them with ducts and pipes
/// whose layout varies; a nozzle's thrust direction comes from its own orientation).
pub fn find_jets(parts: &[JetPart], reach: f32) -> Vec<Jet> {
    let chambers: Vec<&JetPart> = parts.iter().filter(|p| p.kind == CHAMBER).collect();
    let mut jets: Vec<Jet> = chambers.iter().map(|c| Jet { body: c.body, chamber: c.index, compressors: vec![], exhausts: vec![], n: 0.0 }).collect();
    for p in parts.iter().filter(|p| p.kind == COMPRESSOR || p.kind == EXHAUST) {
        let best = chambers
            .iter()
            .enumerate()
            .filter(|(_, c)| c.body == p.body && c.origin.distance(p.origin) <= reach)
            .min_by(|a, b| a.1.origin.distance(p.origin).total_cmp(&b.1.origin.distance(p.origin)));
        if let Some((i, _)) = best {
            if p.kind == COMPRESSOR { jets[i].compressors.push(p.index) } else { jets[i].exhausts.push(p.index) }
        }
    }
    jets.retain(|j| !j.exhausts.is_empty());
    jets
}

/// Advances a jet's spool state one tick. `throttle` 0..1 at the chamber, `starter` the
/// compressors' start input, `dt` seconds, times up/down in seconds.
pub fn spool(n: f32, throttle: f32, starter: bool, dt: f32, up: f32, down: f32) -> f32 {
    const IDLE: f32 = 0.25;
    let target = if throttle > 0.01 && (n > 0.2 || starter) {
        IDLE + (1.0 - IDLE) * throttle.clamp(0.0, 1.0)
    } else if starter {
        IDLE
    } else {
        0.0
    };
    let tau = if target > n { up } else { down };
    (n + (target - n) / tau * dt).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_lifts_against_the_flow_and_stalls() {
        let (n, c, s) = (Vector::Y, Vector::Z, Vector::X);
        // Flying forward (+z) with the nose up 5 degrees: the air comes from below the chord.
        let a = 5f32.to_radians();
        let v = Vector::new(0.0, -a.sin(), a.cos()) * 50.0;
        let f = plate_force(n, c, s, 0.0, v, 1.2, 10.0, 0.0);
        assert!(f.y > 0.0, "lift {f:?}");
        assert!(f.z < 0.0, "drag {f:?}");
        let f45 = plate_force(n, c, s, 0.0, Vector::new(0.0, -0.7, 0.7) * 50.0, 1.2, 10.0, 0.0);
        assert!(f45.y / (0.5 * 1.2 * 2500.0 * 10.0) < 1.3, "stalled coefficient");
    }

    #[test]
    fn camber_lifts_a_wing_at_zero_angle() {
        let (n, c, s) = (Vector::Y, Vector::Z, Vector::X);
        let f = plate_force(n, c, s, 0.0, Vector::new(0.0, 0.0, 50.0), 1.2, 10.0, 0.2);
        assert!((f.y - 0.5 * 1.2 * 2500.0 * 10.0 * 0.2).abs() < 1.0, "{f:?}");
    }

    #[test]
    fn deflecting_a_surface_changes_the_force() {
        let (n, c, s) = (Vector::Y, Vector::Z, Vector::X);
        let v = Vector::new(0.0, 0.0, 50.0);
        assert!(plate_force(n, c, s, 0.0, v, 1.2, 1.0, 0.0).y.abs() < 1e-3);
        let up = plate_force(n, c, s, 0.2, v, 1.2, 1.0, 0.0).y;
        let down = plate_force(n, c, s, -0.2, v, 1.2, 1.0, 0.0).y;
        assert!(up * down < 0.0 && up.abs() > 10.0, "{up} {down}");
    }

    #[test]
    fn jet_clusters_and_spool() {
        let p = |index, kind, z: f32| JetPart { index, kind, body: 0, origin: Vector::new(0.0, 0.0, z) };
        let parts = [p(0, 0, 0.0), p(1, COMPRESSOR, 1.0), p(2, CHAMBER, 2.0), p(3, 3, 3.0), p(4, EXHAUST, 4.0), p(5, EXHAUST, 40.0), p(6, CHAMBER, 20.0), p(7, EXHAUST, 22.0)];
        let jets = find_jets(&parts, 6.0);
        assert_eq!(jets.len(), 2, "two chambers with an exhaust each; the far exhaust belongs to none");
        assert_eq!(jets[0].exhausts, vec![4]);
        assert_eq!(jets[0].compressors, vec![1]);
        assert_eq!(jets[1].exhausts, vec![7]);
        let mut n = 0.0;
        for _ in 0..600 {
            n = spool(n, 1.0, true, 1.0 / 60.0, 3.0, 2.0);
        }
        assert!(n > 0.95);
        for _ in 0..1200 {
            n = spool(n, 0.0, false, 1.0 / 60.0, 3.0, 2.0);
        }
        assert!(n < 0.01);
    }
}

/// The physics sensor's Euler angles as the game reports them: the sensor part's axes in the
/// game frame (`gx` right, `gy` up, `gz` forward, as world vectors) give the rotation
/// R = Rx(a) · Ry(heading) · Rz(b): `a` a tilt about the **world** x axis (nose down positive
/// when facing +z), `heading` about the vertical (positive turns the nose towards +x), `b` a
/// roll about the sensor's own forward axis (right side up positive). The body's own pitch and
/// roll for a controller are then, for small tilts, `a·cos(heading)` and `b − a·sin(heading)`:
/// fitted to the game's flight logs (the rate channels match their derivatives at 0.999).
/// Returns `(a, heading, b)` with the heading turning the nose towards +x positive; the simulator
/// reports its negative (like the compass) as the yaw channel.
pub fn game_euler(gx: [f32; 3], gy: [f32; 3], gz: [f32; 3]) -> (f32, f32, f32) {
    use std::f32::consts::PI;
    let mut a = (-gz[1]).atan2(gz[2]);
    if a > PI / 2.0 {
        a -= PI;
    } else if a < -PI / 2.0 {
        a += PI;
    }
    let (sa, ca) = a.sin_cos();
    let heading = gz[0].atan2(-sa * gz[1] + ca * gz[2]);
    let b = (ca * gx[1] + sa * gx[2]).atan2(ca * gy[1] + sa * gy[2]);
    (a, heading, b)
}

#[cfg(test)]
mod euler_tests {
    use super::*;

    /// R = Rx(a) Ry(h) Rz(b), columns are the body axes in the world.
    fn axes(a: f32, h: f32, b: f32) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let (sa, ca, sh, ch, sb, cb) = (a.sin(), a.cos(), h.sin(), h.cos(), b.sin(), b.cos());
        let m = [
            [ch * cb, -ch * sb, sh],
            [ca * sb + sa * sh * cb, ca * cb - sa * sh * sb, -sa * ch],
            [sa * sb - ca * sh * cb, sa * cb + ca * sh * sb, ca * ch],
        ];
        ([m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]], [m[0][2], m[1][2], m[2][2]])
    }

    #[test]
    fn euler_angles_round_trip_at_any_heading() {
        for &(a, h, b) in &[(0.0, 0.0, 0.0), (0.3, 1.35, -0.2), (-0.4, -2.5, 0.35), (0.1, 3.0, 0.05), (0.2, 0.5, 0.2)] {
            let (gx, gy, gz) = axes(a, h, b);
            let (ra, rh, rb) = game_euler(gx, gy, gz);
            let wrap = |d: f32| (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            assert!((ra - a).abs() < 1e-4 && wrap(rh - h).abs() < 1e-4 && (rb - b).abs() < 1e-4, "({a}, {h}, {b}) -> ({ra}, {rh}, {rb})");
        }
    }
}
