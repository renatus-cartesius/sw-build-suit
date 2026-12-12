//! Signal values. The game computes logic in 32-bit floats.

/// A composite signal: 32 number channels and 32 on/off channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Composite {
    pub nums: [f32; 32],
    pub bools: u32,
}

impl Default for Composite {
    fn default() -> Self {
        Composite { nums: [0.0; 32], bools: 0 }
    }
}

impl Composite {
    /// Channel numbers are 1-based, as in Lua and the editor.
    pub fn num(&self, ch: usize) -> f32 {
        if (1..=32).contains(&ch) { self.nums[ch - 1] } else { 0.0 }
    }
    pub fn bool(&self, ch: usize) -> bool {
        (1..=32).contains(&ch) && self.bools & (1 << (ch - 1)) != 0
    }
    pub fn set_num(&mut self, ch: usize, v: f32) {
        if (1..=32).contains(&ch) {
            self.nums[ch - 1] = v;
        }
    }
    pub fn set_bool(&mut self, ch: usize, v: bool) {
        if (1..=32).contains(&ch) {
            if v {
                self.bools |= 1 << (ch - 1);
            } else {
                self.bools &= !(1 << (ch - 1));
            }
        }
    }
}

/// The value on one logic node.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Value {
    #[default]
    None,
    Bool(bool),
    Num(f32),
    Comp(Composite),
    /// Video/audio streams are not rendered; an id stands for "a signal from source N".
    Video(u32),
    Audio(u32),
}

impl Value {
    pub fn as_bool(&self) -> bool {
        matches!(self, Value::Bool(true))
    }
    pub fn as_num(&self) -> f32 {
        match self {
            Value::Num(n) => *n,
            _ => 0.0,
        }
    }
    pub fn as_comp(&self) -> Composite {
        match self {
            Value::Comp(c) => *c,
            _ => Composite::default(),
        }
    }
}
