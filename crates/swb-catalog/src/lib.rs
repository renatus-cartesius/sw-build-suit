//! The suite's own part catalog.
//!
//! `import` reads a game definitions folder once; everything else loads the catalog JSON.

mod import;
pub use import::import;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Logic node (port) types, as numbered in game files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    Bool,
    Number,
    Power,
    Fluid,
    Electric,
    Composite,
    Video,
    Audio,
    Rope,
}

impl NodeType {
    pub fn from_game(n: i64) -> Option<Self> {
        use NodeType::*;
        Some(match n {
            0 => Bool,
            1 => Number,
            2 => Power,
            3 => Fluid,
            4 => Electric,
            5 => Composite,
            6 => Video,
            7 => Audio,
            8 => Rope,
            _ => return None,
        })
    }
    pub fn game_id(self) -> i64 {
        self as i64
    }
    pub fn name(self) -> &'static str {
        use NodeType::*;
        match self {
            Bool => "bool",
            Number => "number",
            Power => "power",
            Fluid => "fluid",
            Electric => "electric",
            Composite => "composite",
            Video => "video",
            Audio => "audio",
            Rope => "rope",
        }
    }
    /// Signal types carry a value from an output to inputs; the others form shared networks.
    pub fn is_signal(self) -> bool {
        matches!(self, NodeType::Bool | NodeType::Number | NodeType::Composite | NodeType::Video | NodeType::Audio)
    }
}

/// Face direction in part space: 0 +x, 1 -x, 2 +y, 3 -y, 4 +z, 5 -z.
pub type Orientation = u8;

pub fn orientation_vec(o: Orientation) -> [i32; 3] {
    match o {
        0 => [1, 0, 0],
        1 => [-1, 0, 0],
        2 => [0, 1, 0],
        3 => [0, -1, 0],
        4 => [0, 0, 1],
        _ => [0, 0, -1],
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogicNode {
    pub label: String,
    /// true = input, false = output.
    pub input: bool,
    #[serde(rename = "type")]
    pub ty: NodeType,
    pub pos: [i32; 3],
    pub orientation: Orientation,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub flags: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Voxel {
    pub pos: [i32; 3],
    pub flags: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub physics_shape: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub buoy_pipes: i64,
    /// Row-major 3x3 rotation of the physics shape, when not identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape_rot: Option<[f64; 9]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub pos: [i32; 3],
    pub orientation: Orientation,
    pub shape: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub trans_type: i64,
}

/// Multi-body parts (pivots, pistons, hinges…) place a child part on a second body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChildLink {
    pub part: String,
    pub voxel_location: [i32; 3],
    pub constraint_pos_parent: [f64; 3],
    pub constraint_pos_child: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// Definition file stem; the `d` attribute in vehicle files.
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub short_description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub category: i64,
    /// Behaviour class (`type` in game files).
    pub kind: i64,
    pub mass: f64,
    #[serde(default)]
    pub value: f64,
    #[serde(default)]
    pub flags: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    pub voxel_min: [i32; 3],
    pub voxel_max: [i32; 3],
    pub voxel_physics_min: [i32; 3],
    pub voxel_physics_max: [i32; 3],
    pub voxels: Vec<Voxel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub surfaces: Vec<Surface>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buoyancy_surfaces: Vec<Surface>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<LogicNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child: Option<ChildLink>,
    /// Other definition attributes (behaviour parameters), raw strings.
    #[serde(default)]
    pub attrs: BTreeMap<String, String>,
    /// Other vector elements (force_dir, seat_offset, light_position…).
    #[serde(default)]
    pub vectors: BTreeMap<String, [f64; 3]>,
    /// Editor properties, learned from saved vehicles (`swb catalog learn`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, PropSpec>,
}

/// How a component property is stored in the vehicle file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    /// An attribute of `<o>`: `custom_name="Helm"`.
    Attr,
    /// A child element `<name text="1.5" value="1.5"/>`.
    Value,
    /// Any other child element, copied as an XML template.
    Element,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropSpec {
    pub kind: PropKind,
    /// The most common value seen (attribute value, or `text` of a value element).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// For `Element`: the most common element, as XML.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// In how many saved components it appeared.
    pub seen: u32,
}

/// `flags` bit of parts the game marks as deprecated: hidden from the editor's inventory, kept
/// only so old vehicles still load (old gearboxes, radars, rotors, turbines, winches…).
pub const FLAG_DEPRECATED: i64 = 0x2000_0000;

impl Part {
    pub fn deprecated(&self) -> bool {
        self.flags & FLAG_DEPRECATED != 0
    }
    pub fn param(&self, name: &str) -> Option<f64> {
        self.attrs.get(name).and_then(|v| v.parse().ok())
    }
    pub fn param_or(&self, name: &str, default: f64) -> f64 {
        self.param(name).unwrap_or(default)
    }
    pub fn node(&self, label: &str) -> Option<(usize, &LogicNode)> {
        self.nodes.iter().enumerate().find(|(_, n)| n.label.eq_ignore_ascii_case(label))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub format: u32,
    pub source: String,
    pub parts: BTreeMap<String, Part>,
    /// World constants (gravity, drag, buoyancy…).
    pub constants: BTreeMap<String, f64>,
}

pub const FORMAT: u32 = 1;

impl Catalog {
    pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("cannot read catalog {}: {e} (run `swb catalog import`)", path.display()))?;
        let c: Catalog = serde_json::from_str(&text)?;
        anyhow::ensure!(c.format == FORMAT, "catalog format {} is not {}; re-import it", c.format, FORMAT);
        Ok(c)
    }

    /// Finds `catalog/catalog.json` from `$SWB_CATALOG`, or by walking up from the current directory.
    pub fn load_default() -> anyhow::Result<Self> {
        Self::load(Self::default_path())
    }

    pub fn default_path() -> std::path::PathBuf {
        if let Ok(p) = std::env::var("SWB_CATALOG") {
            return p.into();
        }
        let mut dir = std::env::current_dir().unwrap_or_default();
        loop {
            let p = dir.join("catalog/catalog.json");
            if p.exists() {
                return p;
            }
            if !dir.pop() {
                return "catalog/catalog.json".into();
            }
        }
    }

    pub fn save(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref();
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        // One part per line: diffable, and still compact.
        let mut s = String::from("{\n");
        s += &format!("\"format\": {},\n\"source\": {},\n", self.format, serde_json::to_string(&self.source)?);
        s += &format!("\"constants\": {},\n\"parts\": {{\n", serde_json::to_string(&self.constants)?);
        let n = self.parts.len();
        for (i, (k, p)) in self.parts.iter().enumerate() {
            s += &format!("{}: {}{}\n", serde_json::to_string(k)?, serde_json::to_string(p)?, if i + 1 < n { "," } else { "" });
        }
        s += "}}\n";
        std::fs::write(path, s)?;
        Ok(())
    }

    pub fn part(&self, id: &str) -> Option<&Part> {
        self.parts.get(id)
    }

    /// True for parts that exist only as the second half of a multi-body part.
    pub fn is_child_part(&self, id: &str) -> bool {
        self.parts.values().any(|p| p.child.as_ref().is_some_and(|c| c.part == id))
    }

    pub fn constant(&self, name: &str, default: f64) -> f64 {
        self.constants.get(name).copied().unwrap_or(default)
    }

    /// Case-insensitive search over ids, titles and tags.
    pub fn search<'a>(&'a self, q: &'a str) -> impl Iterator<Item = &'a Part> + 'a {
        let q = q.to_lowercase();
        self.parts.values().filter(move |p| {
            p.id.contains(&q) || p.title.to_lowercase().contains(&q) || p.tags.iter().any(|t| t.contains(&q))
        })
    }
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}
