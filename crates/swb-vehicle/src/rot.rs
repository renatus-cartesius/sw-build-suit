//! Axis-aligned rotations (the 24 the editor allows).

use std::fmt;

/// 3x3 integer rotation, `m[row][col]`, mapping part space to vehicle space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rot(pub [[i8; 3]; 3]);

impl Default for Rot {
    fn default() -> Self {
        Rot::IDENTITY
    }
}

impl Rot {
    pub const IDENTITY: Rot = Rot([[1, 0, 0], [0, 1, 0], [0, 0, 1]]);

    /// Parses the game's `r` attribute: the matrix listed column by column.
    pub fn parse(r: &str) -> Option<Rot> {
        let v: Vec<f64> = r.split(',').map(|s| s.trim().parse().ok()).collect::<Option<_>>()?;
        if v.len() != 9 {
            return None;
        }
        let mut m = [[0i8; 3]; 3];
        for (k, x) in v.iter().enumerate() {
            m[k % 3][k / 3] = x.round() as i8;
        }
        Some(Rot(m))
    }

    /// The game's `r` attribute text.
    pub fn to_attr(&self) -> String {
        let mut s = Vec::with_capacity(9);
        for c in 0..3 {
            for r in 0..3 {
                s.push(self.0[r][c].to_string());
            }
        }
        s.join(",")
    }

    pub fn apply(&self, v: [i32; 3]) -> [i32; 3] {
        let m = &self.0;
        [0, 1, 2].map(|r| (0..3).map(|c| m[r][c] as i32 * v[c]).sum())
    }

    pub fn apply_f(&self, v: [f64; 3]) -> [f64; 3] {
        let m = &self.0;
        [0, 1, 2].map(|r| (0..3).map(|c| m[r][c] as f64 * v[c]).sum())
    }

    pub fn mul(&self, o: &Rot) -> Rot {
        let mut m = [[0i8; 3]; 3];
        for (r, row) in m.iter_mut().enumerate() {
            for (c, x) in row.iter_mut().enumerate() {
                *x = (0..3).map(|k| self.0[r][k] * o.0[k][c]).sum();
            }
        }
        Rot(m)
    }

    pub fn transpose(&self) -> Rot {
        let m = &self.0;
        Rot([0, 1, 2].map(|r| [0, 1, 2].map(|c| m[c][r])))
    }

    pub fn det(&self) -> i32 {
        let m = self.0.map(|r| r.map(|x| x as i32));
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }

    /// Quarter turns about an axis (0 x, 1 y, 2 z), right-handed in the matrix sense.
    pub fn about(axis: usize, quarter_turns: i32) -> Rot {
        let q = quarter_turns.rem_euclid(4);
        let (s, c): (i8, i8) = [(0, 1), (1, 0), (0, -1), (-1, 0)][q as usize];
        match axis {
            0 => Rot([[1, 0, 0], [0, c, -s], [0, s, c]]),
            1 => Rot([[c, 0, s], [0, 1, 0], [-s, 0, c]]),
            _ => Rot([[c, -s, 0], [s, c, 0], [0, 0, 1]]),
        }
    }

    /// All 24 proper rotations.
    pub fn all() -> Vec<Rot> {
        let mut out: Vec<Rot> = Vec::new();
        for a in 0..4 {
            for b in 0..4 {
                for c in 0..4 {
                    let r = Rot::about(0, a).mul(&Rot::about(1, b)).mul(&Rot::about(2, c));
                    if !out.contains(&r) {
                        out.push(r);
                    }
                }
            }
        }
        out
    }

    /// The rotation taking part +y ("up") to `up` and part +z ("forward") to `fwd`.
    pub fn from_up_forward(up: [i32; 3], fwd: [i32; 3]) -> Option<Rot> {
        Rot::all().into_iter().find(|r| r.apply([0, 1, 0]) == up && r.apply([0, 0, 1]) == fwd)
    }
}

impl fmt::Display for Rot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_attr())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_count() {
        assert_eq!(Rot::all().len(), 24);
        for r in Rot::all() {
            assert_eq!(Rot::parse(&r.to_attr()), Some(r));
            assert_eq!(r.det(), 1);
        }
        // "0,0,-1,0,1,0,1,0,0" is column-major: part +x -> vehicle -z (checked against link positions).
        let r = Rot::parse("0,0,-1,0,1,0,1,0,0").unwrap();
        assert_eq!(r.apply([1, 0, 0]), [0, 0, -1]);
    }
}
