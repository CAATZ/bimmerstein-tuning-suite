"""Map XDF calibration parameters to the editor's table model."""
from __future__ import annotations

from dataclasses import replace
from math import isfinite
from xml.etree import ElementTree as ET

from ecueditor.core.defs.importers.xdf_layout import XdfLayout, xdf_int
from ecueditor.core.defs.model import AxisDef, AxisRole, ScaleDef, TableDef, TableType
from ecueditor.core.errors import DefinitionError
from ecueditor.core.rom.storage import storage_width


def _dimension(axis: ET.Element | None, embedded: ET.Element, attribute: str) -> int:
    count = axis.findtext("indexcount") if axis is not None else None
    counts = {xdf_int(n, attribute) for n in (count, embedded.get(attribute)) if n is not None}
    if len(counts) > 1 or any(n < 1 for n in counts):
        raise DefinitionError(f"inconsistent or invalid {attribute}")
    if counts:
        return counts.pop()
    if axis is None:
        return 1
    info = axis.find("embedinfo")
    kind = xdf_int(info.get("type", "0"), "axis source") if info is not None else 0
    if kind == 0:
        return max(1, len(axis.findall("LABEL")))
    data = axis.find("EMBEDDEDDATA[@mmedaddress]")
    if kind != 1 or data is None:
        raise DefinitionError("missing axis dimensions")
    rows = xdf_int(data.get("mmedrowcount", "1"), "axis row count")
    columns = xdf_int(data.get("mmedcolcount", "1"), "axis column count")
    if min(rows, columns) != 1:
        raise DefinitionError("expected a one-dimensional axis")
    return max(rows, columns)


def _grid(node: ET.Element) -> tuple[dict[str, ET.Element], int, int]:
    axes: dict[str, ET.Element] = {}
    for axis in node.findall("XDFAXIS"):
        key = axis.get("id", "").lower()
        if key not in {"x", "y", "z"} or key in axes:
            raise DefinitionError(f"unknown or duplicate XDF axis {key!r}")
        axes[key] = axis
    embedded = axes["z"].find("EMBEDDEDDATA") if "z" in axes else None
    if embedded is None:
        raise DefinitionError("missing Z-axis storage")
    rows = _dimension(axes.get("y"), embedded, "mmedrowcount")
    columns = _dimension(axes.get("x"), embedded, "mmedcolcount")
    return axes, rows, columns


def _labels(axis: ET.Element, size: int) -> tuple[float | str, ...]:
    labels: dict[int, str] = {}
    for label in axis.iterfind("LABEL"):
        index = xdf_int(label.get("index", ""), "label index")
        if not 0 <= index < size or index in labels or "value" not in label.attrib:
            raise DefinitionError("invalid axis label")
        labels[index] = label.attrib["value"]
    if len(labels) != size:
        raise DefinitionError("incomplete axis labels")
    values = tuple(labels[i] for i in range(size))
    if xdf_int(axis.findtext("outputtype", "1"), "label output type") == 4:
        return values
    try:
        numeric = tuple(map(float, values))
    except ValueError:
        return values
    return numeric if all(map(isfinite, numeric)) else values


def _axis(role: AxisRole, axis: ET.Element | None, size: int, layout: XdfLayout,
          by_id: dict[int, ET.Element]) -> AxisDef | None:
    if size == 1:
        return None
    indexed = AxisDef(role, None, None, None, size, None)
    if axis is None:
        return indexed

    info = axis.find("embedinfo")
    kind = xdf_int(info.get("type", "0"), "axis source") if info is not None else 0
    source = axis
    name = None
    rows, columns = 1, size
    if kind == 3 and info is not None:
        link_id = xdf_int(info.get("linkobjid", ""), "axis link")
        target = by_id.get(link_id)
        if target is None or target.tag != "XDFTABLE":
            raise DefinitionError(f"unresolved axis table link {link_id:#x}")
        axes, rows, columns = _grid(target)
        if min(rows, columns) != 1 or max(rows, columns) != size:
            raise DefinitionError(f"linked axis {link_id:#x} has incompatible dimensions")
        source = axes["z"]
        name = target.findtext("title")
    elif kind not in {0, 1} or (info is not None and "linkobjid" in info.attrib):
        raise DefinitionError(f"unsupported axis source type {kind}")
    elif kind == 0 and axis.find("LABEL") is not None:
        # Labels already contain display values. Some definitions retain unused raw addresses.
        values = _labels(axis, size)
        display = ET.Element("XDFAXIS")
        display.extend(child for child in axis if child.tag in {"units", "decimalpl"})
        return replace(indexed, scale=layout.scale(display), static_values=values)
    elif kind == 0:
        return indexed

    address, storage, endian, _ = layout.storage(source, rows, columns)
    scale = layout.scale(source)
    if source is not axis and not source.findtext("units") and axis.findtext("units"):
        scale = replace(scale, units=axis.findtext("units", ""))
    return AxisDef(role, address, storage, endian, size, scale, name=name)


def read_xdf_item(node: ET.Element, *, layout: XdfLayout, category: str | None,
                  by_id: dict[int, ET.Element]) -> TableDef:
    name = node.findtext("title", "").strip()
    if not name:
        raise DefinitionError("missing item title")
    x_axis = y_axis = None
    rows = columns = 1
    kind: TableType = "1D"
    bits: tuple[tuple[str, int], ...] = ()
    source = node
    if node.tag == "XDFTABLE":
        axes, rows, columns = _grid(node)
        source = axes["z"]
        x_axis = _axis("X", axes.get("x"), columns, layout, by_id)
        y_axis = _axis("Y", axes.get("y"), rows, layout, by_id)
        if min(rows, columns) > 1:
            kind = "3D"
        elif max(rows, columns) > 1:
            kind = "2D"
    elif node.tag not in {"XDFCONSTANT", "XDFFLAG"}:
        raise DefinitionError(f"unsupported XDF item {node.tag}")
    address, storage, endian, column_major = layout.storage(source, rows, columns)
    scale: ScaleDef | None = None
    if node.tag == "XDFFLAG":
        mask = xdf_int(node.findtext("mask", ""), "flag mask")
        width = 8 * storage_width(storage)
        if mask < 1 or mask & (mask - 1) or mask.bit_length() > width:
            raise DefinitionError("expected a single-bit mask within the flag's storage width")
        storage = f"uint{width}"
        kind = "BitwiseSwitch"
        bits = ((name, mask.bit_length() - 1),)
    else:
        scale = layout.scale(source)
    return TableDef(
        name=name, type=kind, category=category, description=node.findtext("description", "").strip() or None,
        storage_address=address, storage_type=storage, endian=endian, size_x=columns, size_y=rows,
        x_axis=x_axis, y_axis=y_axis, scale=scale, bits=bits, swap_xy=column_major,
    )
