//! Bullet Physics (the engine Stormworks uses), built from vendored source, behind a small safe API.

use std::ffi::c_void;

unsafe extern "C" {
    fn swbt_world_new(gx: f32, gy: f32, gz: f32) -> *mut c_void;
    fn swbt_world_free(w: *mut c_void);
    fn swbt_world_set_iterations(w: *mut c_void, n: i32);
    fn swbt_world_step(w: *mut c_void, dt: f32, max_substeps: i32, fixed_dt: f32) -> i32;
    fn swbt_add_ground(w: *mut c_void, y: f32, friction: f32);
    fn swbt_body_new(
        w: *mut c_void,
        boxes: *const f32,
        n: i32,
        mass: f32,
        com: *const f32,
        origin: *const f32,
        lin_damp: f32,
        ang_damp: f32,
        friction: f32,
        restitution: f32,
        inertia_mode: i32,
        inertia: *const f32,
    ) -> i32;
    fn swbt_body_get(w: *mut c_void, i: i32, pos: *mut f32, quat: *mut f32, linvel: *mut f32, angvel: *mut f32);
    fn swbt_body_com_world(w: *mut c_void, i: i32, out: *mut f32);
    fn swbt_body_mass(w: *mut c_void, i: i32) -> f32;
    fn swbt_body_inertia(w: *mut c_void, i: i32, out: *mut f32);
    fn swbt_body_scale_inertia(w: *mut c_void, i: i32, scale: f32);
    fn swbt_body_force(w: *mut c_void, i: i32, f: *const f32, at: *const f32);
    fn swbt_body_impulse(w: *mut c_void, i: i32, f: *const f32, at: *const f32);
    fn swbt_body_velocity_at(w: *mut c_void, i: i32, at: *const f32, out: *mut f32);
    fn swbt_hinge_new(w: *mut c_void, a: i32, b: i32, pivot: *const f32, axis: *const f32) -> i32;
    fn swbt_hinge_motor(w: *mut c_void, j: i32, enable: i32, velocity: f32, max_impulse: f32);
    fn swbt_hinge_limit(w: *mut c_void, j: i32, lo: f32, hi: f32);
    fn swbt_hinge_angle(w: *mut c_void, j: i32) -> f32;
    fn swbt_slider_new(w: *mut c_void, a: i32, b: i32, pivot: *const f32, axis: *const f32, lo: f32, hi: f32) -> i32;
    fn swbt_slider_motor(w: *mut c_void, j: i32, enable: i32, velocity: f32, max_force: f32);
    fn swbt_slider_position(w: *mut c_void, j: i32) -> f32;
    fn swbt_fixed_new(w: *mut c_void, a: i32, b: i32) -> i32;
    fn swbt_joint_remove(w: *mut c_void, j: i32);
}

pub type V3 = [f32; 3];

/// Box child of a compound body: centre and half extents, in the body's origin frame.
#[derive(Debug, Clone, Copy)]
pub struct BoxShape {
    pub center: V3,
    pub half: V3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Inertia {
    /// Bullet's `btCompoundShape::calculateLocalInertia` (bounding-box approximation).
    Compound,
    /// Given principal moments about the centre of mass.
    Explicit(V3),
}

pub struct BodyDesc<'a> {
    pub boxes: &'a [BoxShape],
    pub mass: f32,
    /// Centre of mass, origin frame.
    pub com: V3,
    /// World position of the origin frame at start (no rotation).
    pub origin: V3,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub friction: f32,
    pub restitution: f32,
    pub inertia: Inertia,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BodyState {
    /// Origin-frame position and rotation (x, y, z, w).
    pub pos: V3,
    pub rot: [f32; 4],
    pub linvel: V3,
    pub angvel: V3,
}

/// A Bullet `btDiscreteDynamicsWorld` with the sequential-impulse solver.
pub struct World {
    ptr: *mut c_void,
    bodies: usize,
}

// One world is used by one thread at a time.
unsafe impl Send for World {}

impl World {
    pub fn new(gravity: V3) -> World {
        World { ptr: unsafe { swbt_world_new(gravity[0], gravity[1], gravity[2]) }, bodies: 0 }
    }

    pub fn set_solver_iterations(&mut self, n: i32) {
        unsafe { swbt_world_set_iterations(self.ptr, n) }
    }

    /// `stepSimulation(dt, max_substeps, fixed_dt)`; returns the number of fixed steps taken.
    pub fn step(&mut self, dt: f32, max_substeps: i32, fixed_dt: f32) -> i32 {
        unsafe { swbt_world_step(self.ptr, dt, max_substeps, fixed_dt) }
    }

    /// A static ground plane at height y. Takes a body index (not dynamic).
    pub fn add_ground(&mut self, y: f32, friction: f32) -> usize {
        unsafe { swbt_add_ground(self.ptr, y, friction) };
        self.bodies += 1;
        self.bodies - 1
    }

    pub fn add_body(&mut self, d: &BodyDesc) -> usize {
        assert!(!d.boxes.is_empty(), "a body needs at least one box");
        let flat: Vec<f32> = d.boxes.iter().flat_map(|b| [b.center[0], b.center[1], b.center[2], b.half[0], b.half[1], b.half[2]]).collect();
        let (mode, inertia) = match d.inertia {
            Inertia::Compound => (0, [0.0; 3]),
            Inertia::Explicit(i) => (1, i),
        };
        let i = unsafe {
            swbt_body_new(
                self.ptr,
                flat.as_ptr(),
                d.boxes.len() as i32,
                d.mass,
                d.com.as_ptr(),
                d.origin.as_ptr(),
                d.linear_damping,
                d.angular_damping,
                d.friction,
                d.restitution,
                mode,
                inertia.as_ptr(),
            )
        };
        self.bodies += 1;
        i as usize
    }

    pub fn state(&self, i: usize) -> BodyState {
        let mut s = BodyState::default();
        unsafe { swbt_body_get(self.ptr, i as i32, s.pos.as_mut_ptr(), s.rot.as_mut_ptr(), s.linvel.as_mut_ptr(), s.angvel.as_mut_ptr()) };
        s
    }

    pub fn com_world(&self, i: usize) -> V3 {
        let mut o = [0.0; 3];
        unsafe { swbt_body_com_world(self.ptr, i as i32, o.as_mut_ptr()) };
        o
    }

    pub fn mass(&self, i: usize) -> f32 {
        unsafe { swbt_body_mass(self.ptr, i as i32) }
    }

    pub fn inertia(&self, i: usize) -> V3 {
        let mut o = [0.0; 3];
        unsafe { swbt_body_inertia(self.ptr, i as i32, o.as_mut_ptr()) };
        o
    }

    /// Multiplies a body's rotational inertia by `scale`.
    pub fn scale_inertia(&mut self, i: usize, scale: f32) {
        unsafe { swbt_body_scale_inertia(self.ptr, i as i32, scale) }
    }

    /// Force at a world point, for the next step.
    pub fn force(&mut self, i: usize, f: V3, at: V3) {
        unsafe { swbt_body_force(self.ptr, i as i32, f.as_ptr(), at.as_ptr()) }
    }

    pub fn impulse(&mut self, i: usize, f: V3, at: V3) {
        unsafe { swbt_body_impulse(self.ptr, i as i32, f.as_ptr(), at.as_ptr()) }
    }

    pub fn velocity_at(&self, i: usize, at: V3) -> V3 {
        let mut o = [0.0; 3];
        unsafe { swbt_body_velocity_at(self.ptr, i as i32, at.as_ptr(), o.as_mut_ptr()) };
        o
    }

    pub fn hinge(&mut self, a: usize, b: usize, pivot: V3, axis: V3) -> usize {
        unsafe { swbt_hinge_new(self.ptr, a as i32, b as i32, pivot.as_ptr(), axis.as_ptr()) as usize }
    }

    pub fn hinge_motor(&mut self, j: usize, enable: bool, velocity: f32, max_impulse: f32) {
        unsafe { swbt_hinge_motor(self.ptr, j as i32, enable as i32, velocity, max_impulse) }
    }

    pub fn hinge_limit(&mut self, j: usize, lo: f32, hi: f32) {
        unsafe { swbt_hinge_limit(self.ptr, j as i32, lo, hi) }
    }

    pub fn hinge_angle(&self, j: usize) -> f32 {
        unsafe { swbt_hinge_angle(self.ptr, j as i32) }
    }

    pub fn slider(&mut self, a: usize, b: usize, pivot: V3, axis: V3, lo: f32, hi: f32) -> usize {
        unsafe { swbt_slider_new(self.ptr, a as i32, b as i32, pivot.as_ptr(), axis.as_ptr(), lo, hi) as usize }
    }

    pub fn slider_motor(&mut self, j: usize, enable: bool, velocity: f32, max_force: f32) {
        unsafe { swbt_slider_motor(self.ptr, j as i32, enable as i32, velocity, max_force) }
    }

    pub fn slider_position(&self, j: usize) -> f32 {
        unsafe { swbt_slider_position(self.ptr, j as i32) }
    }

    pub fn fixed(&mut self, a: usize, b: usize) -> usize {
        unsafe { swbt_fixed_new(self.ptr, a as i32, b as i32) as usize }
    }

    pub fn remove_joint(&mut self, j: usize) {
        unsafe { swbt_joint_remove(self.ptr, j as i32) }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        unsafe { swbt_world_free(self.ptr) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_falls_and_rests() {
        let mut w = World::new([0.0, -10.0, 0.0]);
        w.add_ground(0.0, 0.8);
        let b = w.add_body(&BodyDesc {
            boxes: &[BoxShape { center: [0.0; 3], half: [0.5; 3] }],
            mass: 10.0,
            com: [0.0; 3],
            origin: [0.0, 3.0, 0.0],
            linear_damping: 0.0,
            angular_damping: 0.0,
            friction: 0.8,
            restitution: 0.0,
            inertia: Inertia::Compound,
        });
        for _ in 0..240 {
            w.step(1.0 / 60.0, 1, 1.0 / 60.0);
        }
        let y = w.state(b).pos[1];
        assert!((y - 0.5).abs() < 0.05, "rests at {y}");
        assert!((w.mass(b) - 10.0).abs() < 1e-4);
    }

    #[test]
    fn compound_inertia_uses_bounding_box() {
        // Two small boxes 2 m apart: Bullet's compound inertia comes from the whole AABB.
        let mut w = World::new([0.0; 3]);
        let boxes = [BoxShape { center: [-1.0, 0.0, 0.0], half: [0.1; 3] }, BoxShape { center: [1.0, 0.0, 0.0], half: [0.1; 3] }];
        let b = w.add_body(&BodyDesc {
            boxes: &boxes,
            mass: 12.0,
            com: [0.0; 3],
            origin: [0.0; 3],
            linear_damping: 0.0,
            angular_damping: 0.0,
            friction: 0.5,
            restitution: 0.0,
            inertia: Inertia::Compound,
        });
        let i = w.inertia(b);
        // AABB 2.2 x 0.2 x 0.2 (plus margin): Iyy = m/12 (lx^2 + lz^2) ~ 4.9, close to the
        // point-mass value m*r^2 = 12 here; Ixx (about the long axis) is tiny.
        assert!(i[1] > 3.0 && i[0] < 0.5, "{i:?}");
    }
}
