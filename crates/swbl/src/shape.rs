//! Shapes for `loft`: a solid built from cross-sections.
//!
//! A section is a superellipse in the plane across the loft's axis: `ellipse(w, h)` is round,
//! `rect(w, h)` a rectangle with slightly rounded corners, `superellipse(w, h, offset, n)` any
//! exponent in between. `w` and `h` are half-sizes in voxels, measured to the outermost voxel
//! centre (a section with `w = 4` is 9 voxels wide), `offset` moves the section along the second
//! axis. Between sections every number is interpolated, one cross-section per voxel along the
//! axis, so a fuselage is a handful of stations and its nose and tail follow.

use std::collections::{HashMap, HashSet, VecDeque};

/// One station of a loft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Section {
    pub pos: i32,
    pub w: f64,
    pub h: f64,
    pub offset: f64,
    /// Superellipse exponent: 2 is an ellipse, large is a rectangle.
    pub n: f64,
}

pub const RECT_EXPONENT: f64 = 8.0;

/// A shape call's name and numbers as a section at `pos`: `ellipse(w, h, offset)`,
/// `rect(w, h, offset)`, `superellipse(w, h, offset, n)`.
pub fn section(pos: i32, name: &str, args: &[f64]) -> Result<Section, String> {
    let arg = |i: usize, d: Option<f64>| args.get(i).copied().or(d).ok_or_else(|| format!("`{name}` needs a width and a height"));
    let n = match name {
        "ellipse" => 2.0,
        "rect" => RECT_EXPONENT,
        "superellipse" => arg(3, None).map_err(|_| "`superellipse(w, h, offset, n)` needs the exponent n".to_string())?,
        _ => return Err(format!("unknown shape `{name}` (ellipse, rect, superellipse)")),
    };
    let max = if name == "superellipse" { 4 } else { 3 };
    if args.len() > max {
        return Err(format!("`{name}` takes at most {max} numbers"));
    }
    let s = Section { pos, w: arg(0, None)?, h: arg(1, None)?, offset: arg(2, Some(0.0))?, n };
    if s.w < 0.0 || s.h < 0.0 || s.n <= 0.0 {
        return Err("sizes must not be negative and the exponent must be positive".into());
    }
    Ok(s)
}

/// The cells (a, b) of the cross-section at one position.
fn cells(s: &Section) -> Vec<(i32, i32)> {
    let (rw, rh) = (s.w + 0.5, s.h + 0.5);
    let (a_max, b_lo, b_hi) = (rw.ceil() as i32, (s.offset - rh).floor() as i32, (s.offset + rh).ceil() as i32);
    let mut out = vec![];
    for a in -a_max..=a_max {
        for b in b_lo..=b_hi {
            let (u, v) = (a as f64 / rw, (b as f64 - s.offset) / rh);
            if u.abs().powf(s.n) + v.abs().powf(s.n) <= 1.0 + 1e-9 {
                out.push((a, b));
            }
        }
    }
    out
}

/// The voxels (a, b, s) of a loft through `sections`, hollowed to `hollow` voxels of wall (0 =
/// solid). Positions between stations interpolate; outside the first and last station there is
/// nothing.
pub fn loft(sections: &[Section], hollow: u32) -> Result<HashSet<(i32, i32, i32)>, String> {
    let mut st = sections.to_vec();
    st.sort_by_key(|s| s.pos);
    if st.len() < 2 {
        return Err("a loft needs at least two sections".into());
    }
    if st.windows(2).any(|w| w[0].pos == w[1].pos) {
        return Err("two loft sections at the same position".into());
    }
    let mut solid = HashSet::new();
    for w in st.windows(2) {
        let (p, q) = (w[0], w[1]);
        let last = q.pos == st[st.len() - 1].pos;
        for pos in p.pos..(if last { q.pos + 1 } else { q.pos }) {
            let t = (pos - p.pos) as f64 / (q.pos - p.pos) as f64;
            let l = |x: f64, y: f64| x + (y - x) * t;
            let s = Section { pos, w: l(p.w, q.w), h: l(p.h, q.h), offset: l(p.offset, q.offset), n: l(p.n, q.n) };
            for (a, b) in cells(&s) {
                solid.insert((a, b, pos));
            }
        }
    }
    if hollow == 0 {
        return Ok(solid);
    }
    // Wall layers by distance from the outside: layer 1 touches empty space.
    const DIRS: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
    let mut layer: HashMap<(i32, i32, i32), u32> = HashMap::new();
    let mut queue = VecDeque::new();
    for &c in &solid {
        if DIRS.iter().any(|d| !solid.contains(&(c.0 + d.0, c.1 + d.1, c.2 + d.2))) {
            layer.insert(c, 1);
            queue.push_back(c);
        }
    }
    while let Some(c) = queue.pop_front() {
        let d = layer[&c];
        if d >= hollow {
            continue;
        }
        for dv in DIRS {
            let n = (c.0 + dv.0, c.1 + dv.1, c.2 + dv.2);
            if solid.contains(&n) && !layer.contains_key(&n) {
                layer.insert(n, d + 1);
                queue.push_back(n);
            }
        }
    }
    Ok(layer.into_iter().filter(|(_, d)| *d <= hollow).map(|(c, _)| c).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ellipse_section_is_round_and_symmetric() {
        let s = section(0, "ellipse", &[4.0, 4.0]).unwrap();
        let c: HashSet<_> = cells(&s).into_iter().collect();
        assert!(c.contains(&(4, 0)) && c.contains(&(0, 4)) && c.contains(&(-4, 0)));
        assert!(!c.contains(&(4, 4)), "no corners");
        assert_eq!(c.len(), cells(&s).len());
        for &(a, b) in &c {
            assert!(c.contains(&(-a, -b)) && c.contains(&(-a, b)), "symmetric");
        }
    }

    #[test]
    fn a_rect_section_keeps_its_corners() {
        let c: HashSet<_> = cells(&section(0, "rect", &[3.0, 2.0]).unwrap()).into_iter().collect();
        assert!(c.contains(&(3, 2)) || c.contains(&(3, 1)));
        assert!(c.contains(&(0, 2)) && c.contains(&(3, 0)));
    }

    #[test]
    fn loft_interpolates_and_hollows() {
        let st = [section(0, "ellipse", &[1.0, 1.0]).unwrap(), section(10, "ellipse", &[6.0, 6.0]).unwrap()];
        let solid = loft(&st, 0).unwrap();
        let width = |z: i32| solid.iter().filter(|c| c.2 == z && c.1 == 0).map(|c| c.0).max().unwrap();
        assert!(width(0) <= 1 && width(10) >= 6 && width(5) > width(0) && width(5) < width(10));
        assert!(!solid.iter().any(|c| c.2 > 10 || c.2 < 0));
        let shell = loft(&st, 1).unwrap();
        assert!(shell.len() < solid.len());
        assert!(!shell.contains(&(0, 0, 5)), "the middle is empty");
        assert!(shell.contains(&(0, 0, 0)) && shell.contains(&(0, 0, 10)), "end caps");
    }

    #[test]
    fn bad_sections_are_refused() {
        assert!(section(0, "blob", &[1.0, 1.0]).is_err());
        assert!(section(0, "ellipse", &[1.0]).is_err());
        assert!(section(0, "superellipse", &[1.0, 1.0, 0.0]).is_err());
        assert!(loft(&[section(0, "ellipse", &[1.0, 1.0]).unwrap()], 0).is_err());
    }
}
