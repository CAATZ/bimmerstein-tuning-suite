"""Definition-inheritance chain walk + RomRaider-compatible axis merge.

Ported from `ms41def.py` (`chain_for`, `pick_rom`, `_ancestor_chain`, `resolve_tables`,
lines ~93-183) with the same three laws: BASE-vs-derived scoping (most-derived
non-None attribute wins per table name), 3D axes merged by ROLE (X/Y) rather than
name, 2D's single axis merged across either accepted role tag, and `omit="true"`
deleting a table from the effective set. The chain-walk
functions (`_ancestor_chain`, `_resolved_addr_count`, `pick_rom`, `chain_for`) are
ported verbatim; the per-key merge in `resolve_tables` is extended per the plan to
also accumulate description/userlevel/locked/logparam, Switch `<state>` children,
and BitwiseSwitch `<bit>` children. The final step constructs the frozen
dataclasses from `ecueditor.core.defs.model` once the merge is complete, instead
of returning plain dicts.
"""
from __future__ import annotations
from dataclasses import replace
import logging
from xml.etree import ElementTree as ET

from ecueditor.core.defs.model import RomDefinition, RomId, TableDef, AxisDef, ScaleDef
from ecueditor.core.defs.parser import _hexint, _dec, _romid_of_node
from ecueditor.core.errors import DefinitionError

log = logging.getLogger(__name__)

_TABLE_TYPES = {"1D", "2D", "3D", "Switch", "BitwiseSwitch"}


def _base_key(value: str | None) -> str | None:
    if not value or value.casefold() == "none":
        return None
    return value.casefold()


def _role(type_attr: str | None) -> str | None:
    t = (type_attr or "").lower()
    if "x axis" in t:
        return "X"
    if "y axis" in t:
        return "Y"
    return None


def _scale_of(
    node: ET.Element, inherited: ScaleDef | None = None
) -> ScaleDef | None:
    sc = node.find("scaling")
    if sc is None:
        return None

    base = inherited or ScaleDef("", "x", "", "0.00", 1.0, 2.0)

    def text(name: str, previous: str) -> str:
        value = sc.get(name)
        return previous if value is None else value

    def number(name: str, previous: float) -> float:
        value = sc.get(name)
        return previous if value is None else float(value)

    coarse = sc.get("coarseincrement")
    if coarse is None:
        coarse = sc.get("increment")

    return ScaleDef(
        units=text("units", base.units),
        expression=text("expression", base.expression),
        # RomRaider resets this one field whenever a scaling node omits it.
        to_byte=sc.get("to_byte", ""),
        format=text("format", base.format),
        fine_increment=number("fineincrement", base.fine_increment),
        coarse_increment=base.coarse_increment if coarse is None else float(coarse),
    )


def _description_of(node: ET.Element) -> str | None:
    """Return either supported RomRaider description spelling.

    The compact fixtures and some imported definitions use a ``description``
    attribute.  The MS41 definition corpus uses a child ``<description>``
    element, often with meaningful line breaks.  A child element wins when both
    are present because it is the native, potentially multi-line form.
    """
    child = node.find("description")
    if child is not None:
        return "".join(child.itertext()).strip()
    return node.get("description")


def _ancestor_chain(by_xid: dict[str, list[ET.Element]], rom_el: ET.Element) -> list[ET.Element]:
    """Walk base from a specific rom ELEMENT, picking the most-tables variant at each
    ancestor (no recursion into pick_rom). Returns [root ... rom_el]."""
    leaf = (rom_el.findtext("romid/xmlid") or "").casefold()
    ch, cur, seen = [rom_el], _base_key(rom_el.get("base")), {leaf}
    while cur:
        if cur in seen:
            raise DefinitionError(f"inheritance cycle at {cur!r}")
        if cur not in by_xid:
            raise DefinitionError(f"missing base ROM {cur!r}")
        seen.add(cur)
        el = max(by_xid[cur], key=lambda r: len(r.findall("table")))
        ch.append(el)
        cur = _base_key(el.get("base"))
    return ch[::-1]


def _resolved_addr_count(by_xid: dict[str, list[ET.Element]], rom_el: ET.Element) -> int:
    """How many distinct table NAMEs get a storageaddress through this element's chain."""
    names: dict[str, int] = {}
    for layer in _ancestor_chain(by_xid, rom_el):
        for t in layer.findall("table"):
            nm = t.get("name")
            if not nm:
                continue
            if t.get("omit") == "true":
                names.pop(nm.casefold(), None)
                continue
            if t.get("storageaddress"):
                names[nm.casefold()] = 1
    return len(names)


def pick_rom(by_xid: dict[str, list[ET.Element]], xid: str) -> ET.Element | None:
    """Choose the rom element whose full inheritance chain resolves the MOST addressed
    tables. This correctly handles a CAL-ID published under two romid framings with
    different bases."""
    lst = by_xid.get(xid.casefold())
    if not lst:
        return None
    if len(lst) == 1:
        return lst[0]
    return max(lst, key=lambda r: _resolved_addr_count(by_xid, r))


def chain_for(by_xid: dict[str, list[ET.Element]], xid: str) -> list[str]:
    """inheritance chain, ROOT first ... derived last (RomRaider apply order)."""
    ch: list[str] = []
    cur: str | None = xid.casefold()
    seen: set[str] = set()
    while cur:
        if cur in seen:
            raise DefinitionError(f"inheritance cycle at {cur!r}")
        if cur not in by_xid:
            raise DefinitionError(f"missing base ROM {cur!r}")
        ch.append(cur)
        seen.add(cur)
        r = pick_rom(by_xid, cur)
        cur = _base_key(r.get("base") if r is not None else None)
    return ch[::-1]


def _merge_axis(a: dict, ax: ET.Element) -> None:
    """Merge one axis-layer XML node's attributes into the accumulator dict `a`
    (most-derived non-None wins per key, applied layer by layer in chain order)."""
    if ax.get("name") is not None:
        a["name"] = ax.get("name")
    for k in ("storageaddress", "storagetype", "endian", "sizex", "sizey", "type", "logparam"):
        v = ax.get(k)
        if v is not None:
            a[k] = v
    sc = _scale_of(ax, a.get("scale"))
    if sc is not None:
        a["scale"] = sc
    data = ax.findall("data")
    if data:
        a["static"] = [d.text for d in data]


def _build_axis(a: dict, role: str, parent_size_x: int | None, parent_size_y: int | None,
                table_name: str | None = None) -> AxisDef:
    size = _dec(a.get("sizex")) if role == "X" else _dec(a.get("sizey"))
    if size is None:
        size = parent_size_x if role == "X" else parent_size_y
    static_values: tuple[float | str, ...] | None = None
    raw_static = a.get("static")
    if raw_static:
        parsed: list[float | str] = []
        for v in raw_static:
            if v is None:
                continue
            s = v.strip()
            try:
                parsed.append(float(s))
            except ValueError:
                # non-numeric <data> — pervasive in real defs (static-axis prose used as
                # row/column labels, e.g. 'Byte 4' in BMWMS41BASE): a normal condition, hence
                # debug. Kept (not dropped) as a stripped string so the UI can render it as a
                # header label; build_table still builds no axis sub-Table for it (table.py).
                log.debug("keeping non-numeric static <data> %r as a label on %s axis of table %r",
                          v, role, table_name)
                parsed.append(s)
        static_values = tuple(parsed) or None
    return AxisDef(
        role=role,  # type: ignore[arg-type]
        storage_address=_hexint(a.get("storageaddress")),
        storage_type=a.get("storagetype"),
        endian=a.get("endian"),
        size=size,
        scale=a.get("scale"),
        static_values=static_values,
        name=a.get("name"),
        logparam=a.get("logparam"),
    )


def _resolve_table_layers(layers: list[ET.Element]) -> dict[str, dict]:
    eff: dict[str, dict] = {}
    for rom_el in layers:
        for tbl in rom_el.findall("table"):
            nm = tbl.get("name")
            if not nm:
                continue
            key = nm.casefold()
            if tbl.get("omit") == "true":
                eff.pop(key, None)
                continue
            e = eff.setdefault(key, {"name": nm, "axes": {}, "states": [], "bits": []})
            e["name"] = nm
            for k in ("storageaddress", "sizex", "sizey", "storagetype", "endian", "type",
                      "category", "userlevel", "locked", "logparam",
                      "swapxy", "flipx", "flipy"):
                v = tbl.get(k)
                if v is not None:
                    e[k] = v
            description = _description_of(tbl)
            if description is not None:
                e["description"] = description
            sc = _scale_of(tbl, e.get("scale"))
            if sc is not None:
                e["scale"] = sc
            # RomRaider replaces a same-name state in place and appends new states.
            for state in tbl.findall("state"):
                item = (state.get("name", ""), state.get("data", "0"))
                index = next((
                    i for i, existing in enumerate(e["states"])
                    if existing[0].casefold() == item[0].casefold()
                ), None)
                if index is None:
                    e["states"].append(item)
                else:
                    e["states"][index] = item
            # Bitwise presets append in RomRaider; duplicate names are allowed.
            e["bits"].extend(
                (bit.get("name", ""), _dec(bit.get("position")))
                for bit in tbl.findall("bit")
            )
            # child <table> nodes are axes, keyed by ROLE (X/Y) -- never by name.
            for ax in tbl.findall("table"):
                role = _role(ax.get("type"))
                if role is None:
                    continue
                # RomRaider Table2D owns one axis and accepts either X/Y tags.  Some MS41
                # derived definitions change that tag while supplying only a new address.
                # Keep one accumulator so the base metadata follows the derived role.
                key = "2D" if e.get("type") == "2D" else role
                a = e["axes"].setdefault(key, {})
                _merge_axis(a, ax)
    return {e["name"]: e for e in eff.values()}


def resolve_tables(by_xid: dict[str, list[ET.Element]], xid: str) -> tuple[dict[str, dict], list[str]]:
    """Return ({name: merged-attrs}, chain) for the CAL-ID `xid`, merging the chain
    (most-derived wins per key), 3D axes keyed by role, and 2D's single axis across
    either role tag. Mirrors ms41def.resolve_tables but additionally accumulates
    states/bits/description/userlevel/locked/logparam so the frozen dataclasses can
    be built from this dict in one shot."""
    ch = chain_for(by_xid, xid)
    layers = [rom_el for layer in ch if (rom_el := pick_rom(by_xid, layer)) is not None]
    eff = _resolve_table_layers(layers)
    return eff, ch


def _table_type(raw: str | None) -> str:
    if raw in _TABLE_TYPES:
        return raw
    raise DefinitionError(f"unknown/missing table type {raw!r}")


def _build_table(e: dict) -> TableDef:
    ttype = _table_type(e.get("type"))
    axes = e.get("axes", {})
    nm = e["name"]
    if ttype == "2D" and "2D" in axes:
        curve = axes["2D"]
        curve_role = _role(curve.get("type")) or "Y"
        axis = _build_axis(
            curve, curve_role, _dec(e.get("sizex")), _dec(e.get("sizey")), nm
        )
        curve_size = _dec(e.get("sizey"))
        if curve_size is None:
            curve_size = _dec(e.get("sizex"))
        if curve_size is not None:
            axis = replace(axis, size=curve_size)
        x_axis, y_axis = (axis, None) if curve_role == "X" else (None, axis)
    else:
        x_axis = _build_axis(axes["X"], "X", _dec(e.get("sizex")), _dec(e.get("sizey")), nm) if "X" in axes else None
        y_axis = _build_axis(axes["Y"], "Y", _dec(e.get("sizex")), _dec(e.get("sizey")), nm) if "Y" in axes else None
        if x_axis is not None and (size_x := _dec(e.get("sizex"))) is not None:
            x_axis = replace(x_axis, size=size_x)
        if y_axis is not None and (size_y := _dec(e.get("sizey"))) is not None:
            y_axis = replace(y_axis, size=size_y)

    userlevel = e.get("userlevel")
    locked = e.get("locked")

    return TableDef(
        name=e["name"],
        type=ttype,  # type: ignore[arg-type]
        category=e.get("category"),
        storage_address=_hexint(e.get("storageaddress")),
        storage_type=e.get("storagetype"),
        endian=e.get("endian"),
        size_x=_dec(e.get("sizex")),
        size_y=_dec(e.get("sizey")),
        scale=e.get("scale"),
        x_axis=x_axis,
        y_axis=y_axis,
        description=e.get("description"),
        states=tuple(e.get("states") or ()),
        bits=tuple(e.get("bits") or ()),
        logparam=e.get("logparam"),
        user_level=int(userlevel) if userlevel is not None else 1,
        locked=(locked == "true") if locked is not None else False,
        swap_xy=str(e.get("swapxy", "false")).lower() == "true",
        flip_x=str(e.get("flipx", "false")).lower() == "true",
        flip_y=str(e.get("flipy", "false")).lower() == "true",
    )


def _rom_id_of(rom_el: ET.Element) -> RomId:
    return _romid_of_node(rom_el)


def _checksum_type_for_layers(layers: list[ET.Element]) -> str | None:
    result: str | None = None
    for rom_el in layers:
        cs = rom_el.find("checksum")
        if cs is not None and cs.get("type") is not None:
            result = cs.get("type")
    return result


def resolve_rom_element(
    nodes_by_xmlid: dict[str, list[ET.Element]], leaf: ET.Element
) -> RomDefinition:
    """Resolve one exact leaf element rather than the best variant of its xmlid."""
    layers = _ancestor_chain(nodes_by_xmlid, leaf)
    eff = _resolve_table_layers(layers)
    tables: dict[str, TableDef] = {}
    romid = _rom_id_of(leaf)
    for name, e in eff.items():
        try:
            tables[name] = _build_table(e)
        except DefinitionError as exc:
            # RomRaider definition sets commonly contain address-only override stubs whose
            # matching base table is absent. They cannot become editable tables, but their
            # omission is expected and can occur repeatedly while candidate framings are
            # inspected. Keep that diagnostic available without flooding a normal console.
            report = log.debug if e.get("type") is None else log.warning
            report("dropping table %r while resolving rom %r: %s", name, romid.xmlid, exc)
    return RomDefinition(
        romid=romid,
        tables=tables,
        checksum_type=_checksum_type_for_layers(layers),
    )


def resolve_rom(nodes_by_xmlid: dict[str, list[ET.Element]], xmlid: str) -> RomDefinition:
    leaf = pick_rom(nodes_by_xmlid, xmlid)
    if leaf is None:
        raise DefinitionError(f"no <rom> with xmlid {xmlid!r}")
    return resolve_rom_element(nodes_by_xmlid, leaf)
