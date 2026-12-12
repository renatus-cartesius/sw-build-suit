//! One-off import of the game's definitions into a `Catalog`.

use crate::*;
use anyhow::{Context, Result};
use swb_xml::Element;

/// `game_dir` may be the game install root, or a definitions folder directly.
pub fn import(game_dir: &Path) -> Result<Catalog> {
    let defs = [game_dir.join("rom/data/definitions"), game_dir.to_path_buf()]
        .into_iter()
        .find(|p| p.join("01_block.xml").exists())
        .with_context(|| format!("no definitions folder (with 01_block.xml) under {}", game_dir.display()))?;

    let mut cat = Catalog { format: FORMAT, source: defs.display().to_string(), ..Default::default() };
    let mut entries: Vec<_> = std::fs::read_dir(&defs)?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.extension().is_none_or(|x| x != "xml") {
            continue;
        }
        let id = p.file_stem().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(&p)?;
        let text = String::from_utf8_lossy(&bytes);
        let doc = swb_xml::parse(&text).with_context(|| format!("parsing {}", p.display()))?;
        let part = part_from(&id, &doc.root).with_context(|| format!("reading {}", p.display()))?;
        cat.parts.insert(id, part);
    }

    for c in [
        game_dir.join("sdk/data/game_constants.xml"),
        game_dir.join("rom/data/game_constants.xml"),
        defs.join("../../../sdk/data/game_constants.xml"),
    ] {
        if let Ok(t) = std::fs::read_to_string(&c) {
            let d = swb_xml::parse(&t)?;
            for a in &d.root.attrs {
                if let Ok(v) = a.raw.trim().parse() {
                    cat.constants.insert(a.name.clone(), v);
                }
            }
            break;
        }
    }
    Ok(cat)
}

fn xyz_i(e: Option<&Element>) -> [i32; 3] {
    let f = |k| e.and_then(|e| e.attr_f64(k)).unwrap_or(0.0).round() as i32;
    [f("x"), f("y"), f("z")]
}

fn xyz_f(e: &Element) -> [f64; 3] {
    let f = |k| e.attr_f64(k).unwrap_or(0.0);
    [f("x"), f("y"), f("z")]
}

fn surfaces(e: Option<&Element>) -> Vec<Surface> {
    let Some(e) = e else { return vec![] };
    e.children_named("surface")
        .map(|s| Surface {
            pos: xyz_i(s.child("position")),
            orientation: s.attr_i64("orientation").unwrap_or(0) as u8,
            shape: s.attr_i64("shape").unwrap_or(0),
            rotation: s.attr_i64("rotation").unwrap_or(0),
            trans_type: s.attr_i64("trans_type").unwrap_or(0),
        })
        .collect()
}

const LIFTED: &[&str] = &["name", "category", "type", "mass", "value", "flags", "tags", "child_name"];

fn part_from(id: &str, d: &Element) -> Result<Part> {
    let i = |k: &str| d.attr_i64(k).unwrap_or(0);

    let voxels = d
        .child("voxels")
        .map(|v| {
            v.children_named("voxel")
                .map(|x| {
                    let rot = x.child("physics_shape_rotation").map(|r| {
                        let mut m = [0.0; 9];
                        for (k, slot) in m.iter_mut().enumerate() {
                            *slot = r.attr_f64(&format!("{}{}", k / 3, k % 3)).unwrap_or(0.0);
                        }
                        m
                    });
                    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                    Voxel {
                        pos: xyz_i(x.child("position")),
                        flags: x.attr_i64("flags").unwrap_or(0),
                        physics_shape: x.attr_i64("physics_shape").unwrap_or(0),
                        buoy_pipes: x.attr_i64("buoy_pipes").unwrap_or(0),
                        shape_rot: rot.filter(|m| *m != identity),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let mut nodes = Vec::new();
    if let Some(ln) = d.child("logic_nodes") {
        for n in ln.children_named("logic_node") {
            let t = n.attr_i64("type").unwrap_or(0);
            let ty = NodeType::from_game(t).with_context(|| format!("unknown node type {t}"))?;
            nodes.push(LogicNode {
                label: n.attr("label").unwrap_or_default(),
                input: n.attr_i64("mode").unwrap_or(0) == 1,
                ty,
                pos: xyz_i(n.child("position")),
                orientation: n.attr_i64("orientation").unwrap_or(0) as u8,
                description: n.attr("description").unwrap_or_default(),
                flags: n.attr_i64("flags").unwrap_or(0),
            });
        }
    }

    let child = d.attr("child_name").filter(|c| !c.is_empty()).map(|c| ChildLink {
        part: c,
        voxel_location: xyz_i(d.child("voxel_location_child")),
        constraint_pos_parent: d.child("constraint_pos_parent").map(xyz_f).unwrap_or_default(),
        constraint_pos_child: d.child("constraint_pos_child").map(xyz_f).unwrap_or_default(),
    });

    let mut attrs = BTreeMap::new();
    for a in &d.attrs {
        if LIFTED.contains(&a.name.as_str()) {
            continue;
        }
        let v = swb_xml::unescape(&a.raw);
        if !v.is_empty() {
            attrs.insert(a.name.clone(), v);
        }
    }

    let mut vectors = BTreeMap::new();
    for e in d.elements() {
        let is_vec = !e.attrs.is_empty() && e.children.is_empty() && e.attrs.iter().all(|a| matches!(a.name.as_str(), "x" | "y" | "z"));
        let lifted = matches!(
            e.name.as_str(),
            "voxel_min" | "voxel_max" | "voxel_physics_min" | "voxel_physics_max" | "voxel_location_child" | "constraint_pos_parent" | "constraint_pos_child"
        );
        if is_vec && !lifted {
            vectors.insert(e.name.clone(), xyz_f(e));
        }
    }

    let tooltip = d.child("tooltip_properties");
    Ok(Part {
        id: id.to_string(),
        title: d.attr("name").unwrap_or_else(|| id.to_string()),
        short_description: tooltip.and_then(|t| t.attr("short_description")).unwrap_or_default(),
        description: tooltip.and_then(|t| t.attr("description")).unwrap_or_default(),
        category: i("category"),
        kind: i("type"),
        mass: d.attr_f64("mass").unwrap_or(1.0),
        value: d.attr_f64("value").unwrap_or(0.0),
        flags: i("flags"),
        tags: d.attr("tags").map(|t| t.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default(),
        voxel_min: xyz_i(d.child("voxel_min")),
        voxel_max: xyz_i(d.child("voxel_max")),
        voxel_physics_min: xyz_i(d.child("voxel_physics_min")),
        voxel_physics_max: xyz_i(d.child("voxel_physics_max")),
        voxels,
        surfaces: surfaces(d.child("surfaces")),
        buoyancy_surfaces: surfaces(d.child("buoyancy_surfaces")),
        nodes,
        child,
        attrs,
        vectors,
        props: BTreeMap::new(),
    })
}
