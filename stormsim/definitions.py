"""Read Stormworks component definitions from the game install.

The game's definition files are not strict XML (some attribute values contain
characters ElementTree rejects), so this module pulls out only what the
simulator needs with regular expressions: mass, voxel bounds and logic nodes.
"""
from __future__ import annotations

import json
import os
import re
from dataclasses import asdict, dataclass, field

# Game folder: set STORMWORKS_DIR if the game is installed somewhere else.
DEFAULT_GAME_DIR = os.environ.get("STORMWORKS_DIR", r"C:\Program Files (x86)\Steam\steamapps\common\Stormworks")
# Parts read from the game are remembered here, so the simulator also works on
# a PC without the game (or with the game somewhere else).
CACHE_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "parts_cache.json")

# Logic node types used in definitions and vehicle files.
NODE_BOOL, NODE_NUMBER, NODE_TORQUE, NODE_WATER, NODE_ELECTRIC, NODE_COMPOSITE = 0, 1, 2, 3, 4, 5
NODE_VIDEO, NODE_AUDIO = 6, 7


@dataclass
class LogicNode:
    label: str
    mode: int          # 0 = output, 1 = input
    type: int          # NODE_* constant
    pos: tuple         # voxel offset in component space
    orientation: int = 0


@dataclass
class Definition:
    name: str          # file name without .xml, e.g. "fan_large"
    title: str         # in-game name, e.g. "Large Ducted Fan"
    mass: float
    voxel_min: tuple = (0, 0, 0)
    voxel_max: tuple = (0, 0, 0)
    nodes: list = field(default_factory=list)
    attrs: dict = field(default_factory=dict)  # raw <definition> attributes


_ATTR = re.compile(r'([\w:]+)="([^"]*)"')


def _xyz(tag_text: str) -> tuple:
    a = dict(_ATTR.findall(tag_text))
    return tuple(int(float(a.get(k, 0))) for k in ("x", "y", "z"))


def parse_definition(name: str, text: str) -> Definition:
    head = re.search(r"<definition\s([^>]*)>", text)
    attrs = dict(_ATTR.findall(head.group(1))) if head else {}
    d = Definition(
        name=name,
        title=attrs.get("name", name),
        mass=float(attrs.get("mass", 1.0)),
        attrs=attrs,
    )
    m = re.search(r"<voxel_min[^>]*>", text)
    if m:
        d.voxel_min = _xyz(m.group(0))
    m = re.search(r"<voxel_max[^>]*>", text)
    if m:
        d.voxel_max = _xyz(m.group(0))
    block = re.search(r"<logic_nodes>(.*?)</logic_nodes>", text, re.S)
    if block:
        for m in re.finditer(r"<logic_node\s([^>]*)>\s*<position([^>]*)/>", block.group(1), re.S):
            a = dict(_ATTR.findall(m.group(1)))
            d.nodes.append(LogicNode(
                label=a.get("label", ""),
                mode=int(a.get("mode", 0)),
                type=int(a.get("type", 0)),
                pos=_xyz(m.group(2)),
                orientation=int(a.get("orientation", 0)),
            ))
    return d


class DefinitionLibrary:
    """Lazy loader for rom/data/definitions/<name>.xml."""

    def __init__(self, game_dir: str = DEFAULT_GAME_DIR):
        self.dir = os.path.join(game_dir, "rom", "data", "definitions")
        self._cache: dict[str, Definition] = {}
        try:
            with open(CACHE_FILE, encoding="utf-8") as f:
                self._stored = json.load(f)
        except (OSError, ValueError):
            self._stored = {}

    def _remember(self, d: Definition):
        if self._stored.get(d.name) == asdict(d):
            return
        self._stored[d.name] = asdict(d)
        try:
            with open(CACHE_FILE, "w", encoding="utf-8") as f:
                json.dump(self._stored, f, indent=0, sort_keys=True)
        except OSError:
            pass

    def get(self, name: str) -> Definition:
        name = name or "01_block"
        if name not in self._cache:
            path = os.path.join(self.dir, name + ".xml")
            if os.path.exists(path):
                with open(path, encoding="utf-8", errors="replace") as f:
                    self._cache[name] = parse_definition(name, f.read())
                self._remember(self._cache[name])
            elif name in self._stored:
                a = dict(self._stored[name])
                a["nodes"] = [LogicNode(**{**n, "pos": tuple(n["pos"])}) for n in a["nodes"]]
                a["voxel_min"], a["voxel_max"] = tuple(a["voxel_min"]), tuple(a["voxel_max"])
                self._cache[name] = Definition(**a)
            else:
                # Unknown part: treat as a 1-voxel, 1-mass block so the
                # vehicle still loads; the caller can warn about it.
                self._cache[name] = Definition(name=name, title=name + " (missing definition)", mass=1.0)
        return self._cache[name]
