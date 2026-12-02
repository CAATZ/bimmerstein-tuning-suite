from __future__ import annotations

import math
import re
import xml.etree.ElementTree as ET
from dataclasses import dataclass

from ecueditor.core.defs.model import ScaleDef
from ecueditor.core.errors import DefinitionError, ScalingError
from ecueditor.core.scaling.expression import compile_expression
from ecueditor.core.scaling.scale import affine_coefficients


def xdf_int(value: str, field: str) -> int:
    value = value.strip()
    try:
        return int(value, 16 if value.lstrip("+-").lower().startswith("0x") else 10)
    except ValueError as exc:
        raise DefinitionError(f"invalid {field} {value!r}") from exc


@dataclass(frozen=True)
class XdfLayout:
    address_bias: int = 0

    @classmethod
    def from_header(cls, header: ET.Element) -> XdfLayout:
        offsets = [node for node in header if node.tag in ("BASEOFFSET", "baseoffset")]
        if not offsets:
            return cls()
        if len(offsets) != 1:
            raise DefinitionError("XDF declares multiple base offsets")
        base = offsets[0]
        if base.tag == "baseoffset":
            if base.attrib:
                raise DefinitionError("unsupported attributes on legacy XDF base offset")
            return cls(xdf_int(base.text or "", "legacy base offset"))
        if "offset" not in base.attrib or (base.text or "").strip():
            raise DefinitionError("invalid XDF base offset")
        magnitude = xdf_int(base.get("offset", "0"), "base offset")
        subtract = xdf_int(base.get("subtract", "0"), "base offset direction")
        if magnitude < 0 or subtract not in (0, 1):
            raise DefinitionError("invalid XDF base offset")
        return cls(-magnitude if subtract else magnitude)

    def address(self, declared: int) -> int:
        offset = declared + self.address_bias
        if declared < 0 or offset < 0:
            raise DefinitionError("XDF address falls before the start of the image")
        return offset

    def storage(self, owner: ET.Element, rows: int = 1,
                columns: int = 1) -> tuple[int, str, str, bool]:
        data = owner.find("EMBEDDEDDATA")
        if data is None or "mmedaddress" not in data.attrib:
            raise DefinitionError("missing embedded data address")
        known = {"mmedaddress", "mmedelementsizebits", "mmedtypeflags", "mmedrowcount",
                 "mmedcolcount", "mmedmajorstridebits", "mmedminorstridebits"}
        extra = data.attrib.keys() - known
        if extra:
            raise DefinitionError(f"unsupported embedded data attribute {min(extra)!r}")
        address = self.address(xdf_int(data.attrib["mmedaddress"], "address"))
        bits = xdf_int(data.get("mmedelementsizebits", "8"), "element width")
        flags = xdf_int(data.get("mmedtypeflags", "0"), "type flags")
        if bits not in (8, 16, 32) or flags & ~0x07:
            raise DefinitionError(f"unsupported {bits}-bit storage with type flags {flags:#x}")
        axis = owner.tag == "XDFAXIS" and owner.get("id", "").lower() in ("x", "y")
        column_major = bool(flags & 4) and not axis
        line_length, lines = (rows, columns) if column_major else (columns, rows)
        if axis:
            line_length, lines = rows * columns, 1
        for field, steps in (("mmedmajorstridebits", line_length), ("mmedminorstridebits", lines)):
            stride = xdf_int(data.get(field, "0"), field)
            if stride < 0 or (steps > 1 and stride not in (0, bits)):
                raise DefinitionError(f"unsupported {field} {stride} for {bits}-bit storage")
        dimensions = [(rows, columns)]
        if axis and 1 in (rows, columns):
            dimensions.append((columns, rows))
        for idx, key in enumerate(("mmedrowcount", "mmedcolcount")):
            if key in data.attrib:
                count = xdf_int(data.attrib[key], key)
                dimensions = [shape for shape in dimensions if shape[idx] == count]
        if rows < 1 or columns < 1 or not dimensions:
            raise DefinitionError(f"embedded dimensions disagree with {(rows, columns)}")
        storage_type = f"{'int' if flags & 1 else 'uint'}{bits}"
        return address, storage_type, "little" if flags & 2 else "big", column_major

    @staticmethod
    def scale(owner: ET.Element) -> ScaleDef:
        output = xdf_int(owner.findtext("outputtype", "1"), "output type")
        if output not in (0, 1, 2, 3):
            raise DefinitionError(f"unsupported XDF output type {output}")
        places = xdf_int(owner.findtext("decimalpl", "2"), "decimal places")
        if not 0 <= places <= 15:
            raise DefinitionError(f"unsupported precision of {places} decimal places")
        expression = "x"
        maths = owner.findall("MATH")
        if maths:
            if len(maths) != 1 or maths[0].attrib.keys() != {"equation"}:
                raise DefinitionError("per-cell or multiple XDF equations are unsupported")
            equation = maths[0]
            expression = equation.attrib["equation"].strip()
            variables = list(equation)
            if variables:
                var = variables[0]
                if (len(variables) != 1 or var.tag != "VAR" or var.attrib.keys() != {"id"}
                        or len(var) or not re.fullmatch(r"[A-Za-z_][A-Za-z_0-9]*", var.attrib["id"])):
                    raise DefinitionError("unsupported XDF equation variable")
                name = var.attrib["id"]
                if name.lower() != "x" and re.search(r"\bx\b", expression, re.IGNORECASE):
                    raise DefinitionError("undeclared XDF equation variable X")
                expression = re.sub(rf"\b{name}\b", "x", expression, flags=re.IGNORECASE)
        try:
            compile_expression(expression)
            slope, intercept = affine_coefficients(expression)
            if not slope or not math.isfinite(slope) or not math.isfinite(intercept):
                raise ScalingError("non-invertible equation")
        except (ScalingError, ArithmeticError, RecursionError) as exc:
            raise DefinitionError(f"unsupported XDF equation {expression!r}") from exc
        units = owner.findtext("units", "").strip() or "raw value"
        fmt = "0." + "0" * places if places else "0"
        if output == 3:
            if not slope.is_integer() or not intercept.is_integer():
                raise DefinitionError("fractional hexadecimal conversion is unsupported")
            data = owner.find("EMBEDDEDDATA")
            bits = xdf_int(data.get("mmedelementsizebits", "8"), "element width") if data is not None else 8
            if bits not in (8, 16, 32):
                raise DefinitionError(f"unsupported hexadecimal element width {bits}")
            fmt = "0x" + "0" * (bits // 4)
        return ScaleDef(units, expression, "", fmt, abs(slope), 2 * abs(slope), (slope, intercept))
