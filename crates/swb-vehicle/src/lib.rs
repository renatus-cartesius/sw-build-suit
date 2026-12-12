//! Typed model of Stormworks vehicle and microcontroller files.

pub mod learn;
pub mod mc;
pub mod rot;
pub mod vehicle;

pub use mc::{McComp, McInput, McNode, Microcontroller};
pub use rot::Rot;
pub use vehicle::{Body, CompRef, Component, Link, NodeRef, ResolvedLink, Vehicle, fmt_f};
