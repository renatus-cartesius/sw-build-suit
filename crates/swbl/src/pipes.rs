//! Pipe networks: how power and fluid travel through a vehicle.
//!
//! Parts expose transfer surfaces (`trans_type` 1 = power, 2 = fluid). Two surfaces join when
//! they face each other on neighbouring voxels of the same body. Parts without logic nodes
//! (pipes, `trans_*`) join all their surfaces into one junction; a part's logic nodes (an
//! engine's RPS, a tank's fluid port) stay separate ends. Advanced wheels are fed on their axle
//! ends (local ±x), see [`wheel_sides`].

use swb_catalog::{Catalog, NodeType};
use swb_vehicle::{CompRef, Vehicle};

#[derive(Debug, Clone)]
pub struct End {
    pub comp: CompRef,
    /// Vehicle-space voxel and outward direction of the surface.
    pub voxel: [i32; 3],
    pub dir: [i32; 3],
    /// 1 power, 2 fluid.
    pub kind: i64,
    /// Index of the part's logic node on this surface, if any.
    pub node: Option<usize>,
    /// True for node-less parts (pipes).
    pub pipe: bool,
}

pub struct Networks {
    pub ends: Vec<End>,
    /// Network id of each end.
    pub net: Vec<usize>,
}

impl Networks {
    /// The end of a part's logic node, if that node sits on a transfer surface.
    pub fn node_end(&self, comp: CompRef, node: usize) -> Option<usize> {
        self.ends.iter().position(|e| e.comp == comp && e.node == Some(node))
    }

    pub fn joined(&self, a: usize, b: usize) -> bool {
        self.net[a] == self.net[b]
    }

    /// Networks with at least one node end: (network id, node ends).
    pub fn groups(&self) -> Vec<(usize, Vec<usize>)> {
        let mut m: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for (i, e) in self.ends.iter().enumerate() {
            if e.node.is_some() {
                m.entry(self.net[i]).or_default().push(i);
            }
        }
        m.into_iter().collect()
    }

    /// Number of pipe parts in each network.
    pub fn pipe_count(&self, net: usize) -> usize {
        let mut comps: Vec<CompRef> = self.ends.iter().enumerate().filter(|(i, e)| e.pipe && self.net[*i] == net).map(|(_, e)| e.comp).collect();
        comps.sort();
        comps.dedup();
        comps.len()
    }
}

/// Advanced wheels take power on the two ends of their axle, local +x and -x, not on the face
/// the definition gives (-y): across the game's vehicles, 75 powered wheels touch a transfer
/// surface on a local x side and only incidental ones on y (`examples/wheelside.rs`).
pub fn wheel_sides(part: &str) -> Option<Vec<[i32; 3]>> {
    part.starts_with("wheel_advanced").then(|| vec![[1, 0, 0], [-1, 0, 0]])
}

fn find(p: &mut [usize], mut i: usize) -> usize {
    while p[i] != i {
        p[i] = p[p[i]];
        i = p[i];
    }
    i
}

pub fn networks(v: &Vehicle, cat: &Catalog) -> Networks {
    let mut ends = vec![];
    for (r, c) in v.components() {
        let Some(part) = cat.part(&c.part) else { continue };
        for sf in part.surfaces.iter().filter(|s| s.trans_type > 0) {
            let d = swb_catalog::orientation_vec(sf.orientation);
            let node = part
                .nodes
                .iter()
                .position(|n| n.pos == sf.pos && swb_catalog::orientation_vec(n.orientation) == d && matches!(n.ty, NodeType::Power | NodeType::Fluid));
            // Wheels in the game's default orientation (no `r`) need nothing special: their power
            // face comes out on the axle's inner end. Rotated ones: see `wheel_sides`.
            let sides = if c.effective_rot() != c.rot { None } else { wheel_sides(&c.part) };
            for d in sides.unwrap_or(vec![d]) {
                ends.push(End { comp: r, voxel: c.to_vehicle(sf.pos), dir: c.effective_rot().apply(d), kind: sf.trans_type, node, pipe: part.nodes.is_empty() });
            }
        }
    }
    let mut parent: Vec<usize> = (0..ends.len()).collect();
    let union = |p: &mut Vec<usize>, a: usize, b: usize| {
        let (ra, rb) = (find(p, a), find(p, b));
        if ra != rb {
            p[ra] = rb;
        }
    };
    let mut first: std::collections::HashMap<CompRef, usize> = Default::default();
    for (i, e) in ends.iter().enumerate() {
        if e.pipe {
            match first.get(&e.comp) {
                Some(&f) => union(&mut parent, f, i),
                None => {
                    first.insert(e.comp, i);
                }
            }
        }
    }
    let mut at: std::collections::HashMap<(usize, [i32; 3], [i32; 3]), Vec<usize>> = Default::default();
    for (i, e) in ends.iter().enumerate() {
        at.entry((e.comp.0, e.voxel, e.dir)).or_default().push(i);
    }
    for (i, e) in ends.iter().enumerate() {
        let n = [e.voxel[0] + e.dir[0], e.voxel[1] + e.dir[1], e.voxel[2] + e.dir[2]];
        if let Some(js) = at.get(&(e.comp.0, n, [-e.dir[0], -e.dir[1], -e.dir[2]])) {
            for &j in js {
                union(&mut parent, i, j);
            }
        }
    }
    let net = (0..ends.len()).map(|i| find(&mut parent, i)).collect();
    Networks { ends, net }
}
