"""Import XML-format XDF calibration definitions."""
from __future__ import annotations

from dataclasses import replace
from pathlib import Path
import re
from xml.etree import ElementTree as ET

from ecueditor.core.checksum.builtins.ms42_ms43 import detect_family
from ecueditor.core.defs.importers.xdf_items import read_xdf_item
from ecueditor.core.defs.importers.xdf_layout import XdfLayout, xdf_int
from ecueditor.core.defs.model import RomDefinition, RomId, TableDef
from ecueditor.core.defs.parser import DefinitionDocument
from ecueditor.core.defs.validation import validate_table
from ecueditor.core.errors import DefinitionError
from ecueditor.core.plugins.registry import register


class _XdfTreeBuilder(ET.TreeBuilder):
    def doctype(self, name, pubid, system):
        raise DefinitionError("XDF document type and entity declarations are unsupported.")


class _SiemensXdfId(RomId):
    requires_identity_on_force = True

    def matches(self, image: bytes, probe: int | None = None) -> bool:
        if detect_family(image) != self.submodel or not super().matches(image, probe):
            return False
        if len(image) == 0x80000:
            # A full BIN holds separate program and calibration software IDs.
            cal = 0x48000 if self.submodel == "ms42" else 0x70000
            return super().matches(image, cal + 8)
        return True


def _rom_id(path: Path, header: ET.Element) -> RomId:
    size = None
    for region in header.findall("REGION"):
        if xdf_int(region.get("type", "0"), "region type") == 0xFFFFFFFF:
            if size is not None:
                raise DefinitionError("XDF declares multiple binary file regions.")
            if xdf_int(region.get("startaddress", "0"), "binary region start") != 0:
                raise DefinitionError("Unsupported XDF binary region start address.")
            size = xdf_int(region.get("size", ""), "binary size")
    if size is None and (legacy_size := header.findtext("binsize")):
        size = xdf_int(legacy_size, "binary size")
    if size is not None and size <= 0:
        raise DefinitionError("XDF binary size must be positive.")

    title = (header.findtext("deftitle") or "").strip().upper()
    # Some 0110C6 calibration definitions spell the version 01100C6.
    if "MS42" in title and "MS43" not in title:
        family = "ms42"
        versions = set(re.findall(r"\b011[0-9A-F]{3}\b", title.replace("01100C6", "0110C6")))
        partial_size, program_id = 0x8000, 0x50036
    elif "MS43" in title and "MS42" not in title:
        family = "ms43"
        versions = set(re.findall(r"(?<![A-Z0-9])(?:MS)?(43[0-9A-F]{4})(?![A-Z0-9])", title))
        partial_size, program_id = 0x10000, 0x6FFBA
    else:
        return RomId(path.name, None, None, filesize=size)
    if len(versions) == 1 and size in (0x80000, partial_size):
        return _SiemensXdfId(path.name, program_id if size == 0x80000 else 8,
                             versions.pop(), filesize=size, submodel=family)
    return RomId(path.name, None, None, filesize=size)


class XdfDocument(DefinitionDocument):
    def __init__(self, path: Path, definition: RomDefinition, warnings: list[str]) -> None:
        self.path = path
        self.definition = definition
        self.warnings = tuple(warnings)

    @property
    def rom_ids(self) -> list[RomId]:
        return [self.definition.romid]

    def resolve(self, xmlid: str) -> RomDefinition:
        if xmlid.casefold() != self.definition.romid.xmlid.casefold():
            raise DefinitionError(f"No definition named {xmlid!r} in {self.path.name}.")
        return self.definition

    def resolve_match(self, romid: RomId) -> RomDefinition:
        return self.resolve(romid.xmlid)


@register("importers", "xdf")
class XdfImporter:
    name = "xdf"

    def can_import(self, path: str | Path) -> bool:
        return Path(path).suffix.lower() == ".xdf"

    def import_document(self, path: str | Path) -> XdfDocument:
        path = Path(path)
        try:
            root = ET.parse(path, ET.XMLParser(target=_XdfTreeBuilder())).getroot()
        except (ET.ParseError, LookupError) as exc:
            raise DefinitionError(f"Cannot read XML XDF {path.name}: {exc}") from exc
        header = root.find("XDFHEADER")
        if root.tag != "XDFFORMAT" or header is None:
            raise DefinitionError("Expected an XML XDF with an XDFFORMAT root and XDFHEADER.")
        rid = _rom_id(path, header)
        layout = XdfLayout.from_header(header)
        categories = {xdf_int(c.get("index", ""), "category index") + 1: c.get("name")
                      for c in header.findall("CATEGORY")}
        by_id: dict[int, ET.Element] = {}
        duplicates: set[int] = set()
        for item in root.findall("XDFTABLE"):
            if item_id := item.get("uniqueid"):
                try:
                    key = xdf_int(item_id, "table ID")
                except DefinitionError:
                    continue  # An invalid optional ID cannot be a link target.
                if key in by_id:
                    duplicates.add(key)
                by_id[key] = item
        for key in duplicates:
            del by_id[key]
        tables: dict[str, TableDef] = {}
        warnings: list[str] = []
        for node in root:
            if node is header:
                continue
            title = node.findtext("title") or node.tag
            try:
                if node.tag not in {"XDFTABLE", "XDFCONSTANT", "XDFFLAG"}:
                    raise DefinitionError(f"unsupported XDF item {node.tag}")
                category = next((categories[index] for member in node.findall("CATEGORYMEM")
                                 if (index := xdf_int(member.get("category", "0"), "category")) in categories), None)
                table = read_xdf_item(node, layout=layout, category=category, by_id=by_id)
                validate_table(table, rid.filesize, "Data")
            except DefinitionError as exc:
                warnings.append(f"{title}: {exc}")
                continue
            if table.name in tables:
                label = f"{table.name} [{table.storage_address:#x}]"
                name, number = label, 2
                while name in tables:
                    name = f"{label} ({number})"
                    number += 1
                table = replace(table, name=name)
            tables[table.name] = table
        if not tables:
            detail = warnings[0] if warnings else "No calibration items were defined."
            raise DefinitionError(f"No supported calibration items in {path.name}. {detail}")
        return XdfDocument(path, RomDefinition(rid, tables), warnings)
