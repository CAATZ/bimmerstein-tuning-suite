from __future__ import annotations
import re
from pathlib import Path
from xml.etree import ElementTree as ET
from ecueditor.core.defs.model import RomId, RomDefinition
from ecueditor.core.memory import image_size_compatible, probe_offset, model_for_match
from ecueditor.core.memory.base import MemoryModel
from ecueditor.core.errors import DefinitionError


def _hexint(v: str | None) -> int | None:
    if v is None: return None
    try: return int(v, 16)
    except ValueError:
        try: return int(v)
        except ValueError: return None


def _dec(v: str | None) -> int | None:
    if v is None: return None
    try: return int(v)
    except ValueError: return None


def _filesize(v: str | None) -> int | None:
    if not v: return None
    s = v.strip().lower()
    if s.endswith("kb"): return int(s[:-2]) * 1024
    if s.endswith("mb"): return int(s[:-2]) * 1024 * 1024
    if s.endswith("b"):  return int(s[:-1])
    try: return int(s)
    except ValueError: return None


def _load_root(path: str | Path) -> ET.Element:
    try:
        raw = Path(path).read_text(encoding="utf-8", errors="replace")
    except FileNotFoundError as exc:
        raise DefinitionError(f"definition file not found: {path}") from exc
    raw = re.sub(r"<!DOCTYPE.*?\]>", "", raw, flags=re.DOTALL)
    raw = re.sub(r"&(?!(amp|lt|gt|quot|apos);)", "&amp;", raw)
    try:
        root = ET.fromstring(raw)
    except ET.ParseError as exc:
        raise DefinitionError(f"cannot parse {path}: {exc}") from exc
    for node in root.iter():
        if isinstance(node.tag, str):
            node.tag = node.tag.casefold()
    _validate_supported_dialect(root)
    return root


def _validate_supported_dialect(root: ET.Element) -> None:
    supported_scale_attributes = {
        "base",
        "category",
        "coarseincrement",
        "expression",
        "fineincrement",
        "format",
        "increment",
        "name",
        "to_byte",
        "units",
    }
    if next(root.iter("scalingbase"), None) is not None:
        raise DefinitionError("unsupported RomRaider <scalingbase> inheritance")
    for table in root.iter("table"):
        table_name = table.get("name") or "<unnamed>"
        base = table.get("base")
        if base is not None and base.casefold() != "none":
            raise DefinitionError(
                f"unsupported table-base inheritance on {table_name!r}"
            )
        scales = table.findall("scaling")
        if len(scales) > 1:
            raise DefinitionError(
                f"unsupported multiple scaling categories on {table_name!r}"
            )
        if scales:
            scale = scales[0]
            unsupported = sorted(set(scale.attrib) - supported_scale_attributes)
            if unsupported:
                raise DefinitionError(
                    f"unsupported scaling attributes {unsupported!r} on {table_name!r}"
                )
            scale_base = scale.get("base")
            category = scale.get("category")
            if scale_base is not None and scale_base.casefold() != "none":
                raise DefinitionError(
                    f"unsupported scaling-base inheritance on {table_name!r}"
                )
            if category is not None and category.casefold() != "default":
                raise DefinitionError(
                    f"unsupported scaling category {category!r} on {table_name!r}"
                )


def _romid_of_node(rom: ET.Element) -> RomId:
    rid = rom.find("romid")
    if rid is None:
        raise DefinitionError("<rom> has no <romid>")
    mm = rid.find("memmodel")
    return RomId(
        xmlid=rid.findtext("xmlid") or "",
        internal_id_address=_hexint(rid.findtext("internalidaddress")),
        internal_id_string=rid.findtext("internalidstring"),
        ecuid=rid.findtext("ecuid"),
        filesize=_filesize(rid.findtext("filesize")),
        memmodel=mm.text if mm is not None else None,
        memmodel_endian=mm.get("endian") if mm is not None else None,
        no_ram_offset=rid.find("noramoffset") is not None,
    )


class DefinitionDocument:
    def __init__(self, path: str | Path, root: ET.Element) -> None:
        self.path = Path(path)
        self._root = root
        self._rom_nodes = list(root.iter("rom"))

    @property
    def rom_ids(self) -> list[RomId]:
        out: list[RomId] = []
        for rom in self._rom_nodes:
            if rom.find("romid") is not None:
                out.append(_romid_of_node(rom))
        return out

    def find_matches(self, image: bytes) -> list[tuple[RomId, MemoryModel]]:
        """Return every framing-compatible RomId match in document order."""
        size = len(image)
        out: list[tuple[RomId, MemoryModel]] = []
        for r in self.rom_ids:
            if not image_size_compatible(r, size):
                continue
            probe = probe_offset(r, size)
            if r.matches(image, probe=probe):
                out.append((r, model_for_match(r, size)))
        return out

    def find_matching(self, image: bytes) -> tuple[RomId, MemoryModel] | None:
        matches = self.find_matches(image)
        return matches[0] if matches else None

    def _nodes_by_xmlid(self) -> dict[str, list[ET.Element]]:
        by_xid: dict[str, list[ET.Element]] = {}
        for rom in self._rom_nodes:
            rid = rom.find("romid")
            xid = rid.findtext("xmlid") if rid is not None else None
            if xid:
                by_xid.setdefault(xid.casefold(), []).append(rom)
        return by_xid

    def resolve(self, xmlid: str) -> "RomDefinition":
        from ecueditor.core.defs.inheritance import resolve_rom
        by_xid = self._nodes_by_xmlid()
        key = xmlid.casefold()
        if key not in by_xid:
            raise DefinitionError(f"no <rom> with xmlid {xmlid!r}")
        return resolve_rom(by_xid, key)

    def resolve_match(self, romid: RomId) -> "RomDefinition":
        """Resolve the exact matched node, including duplicate xmlid framing variants."""
        from ecueditor.core.defs.inheritance import resolve_rom_element

        by_xid = self._nodes_by_xmlid()
        for rom in by_xid.get(romid.xmlid.casefold(), ()):
            if _romid_of_node(rom) == romid:
                return resolve_rom_element(by_xid, rom)
        raise DefinitionError(f"matched definition {romid.xmlid!r} is no longer present")


def parse_definition_file(path: str | Path) -> DefinitionDocument:
    return DefinitionDocument(path, _load_root(path))
