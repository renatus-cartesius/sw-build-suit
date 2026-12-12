"""Load a Stormworks vehicle XML file and resolve its logic wiring.

Coordinates stay in voxels here (1 voxel = 0.25 m); the physics module
converts to metres.
"""
from __future__ import annotations

import re
import warnings
import xml.etree.ElementTree as ET
from dataclasses import dataclass, field

import numpy as np

from .definitions import (NODE_BOOL, NODE_COMPOSITE, NODE_NUMBER, Definition,
                          DefinitionLibrary, LogicNode)

VOXEL = 0.25  # metres per voxel

# logic_node_link "type" attribute -> node type
LINK_TYPES = {0: NODE_BOOL, 1: NODE_NUMBER, 5: NODE_COMPOSITE}


def _f(el, attr="value", default=0.0):
    """Stormworks omits attributes that equal 0."""
    if el is None:
        return default
    v = el.get(attr)
    return float(v) if v not in (None, "") else default


def _vec(el) -> np.ndarray:
    if el is None:
        return np.zeros(3)
    return np.array([float(el.get(k, 0)) for k in ("x", "y", "z")])


def _rotation(text: str | None) -> np.ndarray:
    """The 'r' attribute lists the matrix column by column."""
    if not text:
        return np.eye(3)
    m = np.array([float(v) for v in text.split(",")]).reshape(3, 3)
    return m.T


@dataclass
class Component:
    index: int
    body: int
    definition: Definition
    rot: np.ndarray            # 3x3, component space -> vehicle space
    vp: np.ndarray             # voxel position of the component origin
    o: ET.Element              # raw <o> element (properties live here)
    nodes: list = field(default_factory=list)       # LogicNode list
    node_world: list = field(default_factory=list)  # vehicle-space voxel pos per node

    @property
    def name(self) -> str:
        return self.definition.name

    def node(self, label_prefix: str) -> int | None:
        for i, n in enumerate(self.nodes):
            if n.label.startswith(label_prefix):
                return i
        return None

    def voxel_centroid(self) -> np.ndarray:
        lo = np.array(self.definition.voxel_min, float)
        hi = np.array(self.definition.voxel_max, float)
        return self.vp + self.rot @ ((lo + hi) / 2)

    def voxel_corners(self) -> np.ndarray:
        """Centres of the eight corner voxels of the component's bounding box."""
        lo = np.array(self.definition.voxel_min, float)
        hi = np.array(self.definition.voxel_max, float)
        corners = np.array([[x, y, z] for x in (lo[0], hi[0]) for y in (lo[1], hi[1]) for z in (lo[2], hi[2])])
        return self.vp + corners @ self.rot.T


@dataclass
class Vehicle:
    path: str
    components: list
    # (component index, input node index) -> (component index, output node index)
    wires: dict
    unmatched_links: list


def _protect_attribute_newlines(text: str) -> str:
    """XML parsers turn raw newlines inside attributes into spaces, which would
    break Lua scripts stored in script="...". Escape them first."""
    def fix(m):
        v = m.group(1)
        if "\n" in v or "\r" in v or "\t" in v:
            v = v.replace("\r", "&#13;").replace("\n", "&#10;").replace("\t", "&#9;")
        return '="' + v + '"'
    return re.sub(r'="([^"]*)"', fix, text)


def microcontroller_nodes(o: ET.Element) -> list:
    mdef = o.find("microprocessor_definition")
    nodes = []
    if mdef is None:
        return nodes
    for n in mdef.findall("./nodes/n"):
        nd = n.find("node")
        p = nd.find("position")
        pos = (int(_f(p, "x")), 0, int(_f(p, "z")))
        ln = LogicNode(label=nd.get("label", ""), mode=int(nd.get("mode", 0)),
                       type=int(nd.get("type", 0)), pos=pos)
        ln.bridge_id = int(n.get("component_id"))   # links the node to an MC bridge
        nodes.append(ln)
    return nodes


def load_vehicle(path: str, library: DefinitionLibrary | None = None) -> Vehicle:
    library = library or DefinitionLibrary()
    with open(path, encoding="utf-8") as f:
        root = ET.fromstring(_protect_attribute_newlines(f.read()))

    components = []
    for b_i, body in enumerate(root.findall("./bodies/body")):
        for c in body.findall("./components/c"):
            o = c.find("o")
            d = library.get(c.get("d") or "01_block")
            if d.title.endswith("(missing definition)"):
                warnings.warn(f"no definition for component '{c.get('d')}', treating it as a plain block")
            comp = Component(index=len(components), body=b_i, definition=d,
                             rot=_rotation(o.get("r")), vp=_vec(o.find("vp")), o=o)
            comp.nodes = microcontroller_nodes(o) if d.name == "microprocessor" else list(d.nodes)
            comp.node_world = [tuple(np.rint(comp.vp + comp.rot @ np.array(n.pos, float)).astype(int))
                               for n in comp.nodes]
            components.append(comp)
    if len({c.body for c in components}) > 1:
        warnings.warn("vehicle has several physics bodies (hinges, pistons...); simulating them as one rigid body")

    # index logic nodes by voxel position
    by_pos: dict = {}
    for comp in components:
        for i, (n, wp) in enumerate(zip(comp.nodes, comp.node_world)):
            by_pos.setdefault(wp, []).append((comp.index, i, n))

    wires, unmatched = {}, []
    for link in root.findall("./logic_node_links/logic_node_link"):
        ltype = int(link.get("type", 0))
        if ltype not in LINK_TYPES:
            continue  # electric, fluid, video, audio: not simulated as signals
        ntype = LINK_TYPES[ltype]
        ends = []
        for tag in ("voxel_pos_0", "voxel_pos_1"):
            wp = tuple(_vec(link.find(tag)).astype(int))
            cands = [e for e in by_pos.get(wp, []) if e[2].type == ntype]
            ends.append(cands)
        outs = [e for side in ends for e in side if e[2].mode == 0]
        ins = [e for side in ends for e in side if e[2].mode == 1]
        if len(outs) == 1 and len(ins) == 1:
            o_c, o_n, _ = outs[0]
            i_c, i_n, _ = ins[0]
            wires[(i_c, i_n)] = (o_c, o_n)
        else:
            unmatched.append((ltype, [tuple(_vec(link.find(t)).astype(int)) for t in ("voxel_pos_0", "voxel_pos_1")]))
    return Vehicle(path=path, components=components, wires=wires, unmatched_links=unmatched)


def describe(v: Vehicle) -> str:
    from collections import Counter
    lines = [f"{v.path}: {len(v.components)} components"]
    counts = Counter(c.definition.title for c in v.components)
    for title, n in counts.most_common():
        lines.append(f"  {n:4d} x {title}")
    lines.append(f"  {len(v.wires)} logic wires resolved, {len(v.unmatched_links)} links not matched")
    for (i_c, i_n), (o_c, o_n) in sorted(v.wires.items()):
        oc, ic = v.components[o_c], v.components[i_c]
        lines.append(f"    {oc.definition.title}#{o_c}.{oc.nodes[o_n].label!r} -> {ic.definition.title}#{i_c}.{ic.nodes[i_n].label!r}")
    for lt, ends in v.unmatched_links:
        lines.append(f"    unmatched link type {lt} between {tuple(map(int, ends[0]))} and {tuple(map(int, ends[1]))}")
    return "\n".join(lines)
