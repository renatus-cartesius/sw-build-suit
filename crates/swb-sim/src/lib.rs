//! Simulation engine: vehicles as Bullet rigid bodies (the engine Stormworks uses) with joints,
//! the game's logic, and part behaviours (controls, sensors, motors, force emitters), stepped at
//! the game's 60 Hz.
//!
//! Frames: physics runs in a right-handed frame, `phys = (x, y, -z)` of the game's left-handed
//! one (x east, y up, z north). Sensors report in game coordinates.

pub mod aero;
pub mod drivetrain;
pub mod parts;
pub mod scenario;
pub mod vehicle;
pub mod world;

pub use vehicle::VehicleSim;
pub use drivetrain::DriveParams;
pub use world::{Frame, Params, SimConfig, World};

pub const VOXEL: f32 = 0.25;
pub const DT: f32 = 1.0 / 60.0;
/// Longest a world runs: one hour of game time. `World::step` does nothing past it, so no
/// session, test or command simulates forever.
pub const MAX_TICKS: u64 = 60 * 3600;

pub use glam::{Mat3, Quat, Vec3 as Vector};

/// Game-space vector (metres) to physics space.
pub fn g2p(v: [f32; 3]) -> Vector {
    Vector::new(v[0], v[1], -v[2])
}

/// Physics-space vector to game space.
pub fn p2g(v: Vector) -> [f32; 3] {
    [v.x, v.y, -v.z]
}
