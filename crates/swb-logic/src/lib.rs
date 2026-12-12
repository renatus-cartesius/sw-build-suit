//! Logic runtime: microcontroller graphs, function expressions and Lua, at the game's 60 Hz.

pub mod expr;
pub mod lua;
pub mod mc;
pub mod value;

pub use mc::{McRuntime, TICK};
pub use value::{Composite, Value};
