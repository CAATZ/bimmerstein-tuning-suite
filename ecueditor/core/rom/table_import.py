from __future__ import annotations

from dataclasses import dataclass
import math
from typing import Any

import numpy as np

from ecueditor.core.errors import ECUEditorError
from ecueditor.core.mapstudio import QuantizedTableProposal, fingerprint_table
from ecueditor.core.rom.cell import DataCell
from ecueditor.core.rom.image import RomImage
from ecueditor.core.rom.table import (
    BitwiseSwitchTable, SwitchTable, Table, cell_file_offsets, iter_storage_cells,
)


@dataclass(frozen=True)
class ImportPreview:
    """Exact raw proposal plus the unchanged destination snapshot used to approve it."""
    report: dict[str, Any]
    proposal: QuantizedTableProposal | None
    baseline: bytes
    fingerprint: tuple[object, ...]
    target: RomImage
    table: Table


def _all_table_cells(table: Table) -> tuple[DataCell, ...]:
    cells: list[DataCell] = list(table.cells)
    if table.x_axis is not None:
        cells.extend(table.x_axis.cells)
    if table.y_axis is not None:
        cells.extend(table.y_axis.cells)
    return tuple({id(cell): cell for cell in cells}.values())


def _require_editable(table: Table) -> None:
    if table.definition.locked:
        raise ValueError("table is locked by the active definition")
    if isinstance(table, (SwitchTable, BitwiseSwitchTable)):
        raise ValueError("use the switch API for switch tables")


def _storage_metadata(rom: RomImage, table: Table) -> dict[int, dict[str, Any]]:
    memory_model = rom.memory_model_for(table)
    endian = rom.endian_default_for(table)
    result: dict[int, dict[str, Any]] = {}
    for cell, address, storage_type, little in iter_storage_cells(table, endian):
        offsets = cell_file_offsets(memory_model, address, storage_type)
        result[id(cell)] = {
            "storage_address": address,
            "file_offsets": list(offsets),
            "storage_type": storage_type,
            "endian": "little" if little else "big",
        }
    return result


def _axis_table(table: Table, role: str) -> Table | None:
    return table.x_axis if role == "x" else table.y_axis


def _axis_values(table: Table, role: str, length: int) -> list[float]:
    axis = _axis_table(table, role)
    if axis is not None and len(axis.cells) >= length:
        return [float(cell.real()) for cell in axis.cells[:length]]
    definition = table.definition.x_axis if role == "x" else table.definition.y_axis
    if definition is not None and definition.static_values is not None:
        try:
            values = [float(value) for value in definition.static_values[:length]]
        except (TypeError, ValueError):
            values = []
        if len(values) == length:
            return values
    return [float(index) for index in range(length)]


def _import_label(value: str | None) -> str:
    return " ".join((value or "").split()).casefold()


def _import_kind(table: Table) -> str:
    if table.definition.type not in {"1D", "2D", "3D"}:
        raise ValueError("Import requires a numerical table, not a switch")
    sx, sy = table.shape()
    if sx < 1 or sy < 1 or len(table.cells) != sx * sy:
        raise ValueError("Table dimensions do not match its stored cells")
    if sx == sy == 1:
        return "scalar"
    return "map" if sx > 1 and sy > 1 else "curve-x" if sx > 1 else "curve-y"


def _import_axes(table: Table) -> dict[str, list[float] | None]:
    axes = {
        role: None if axis is None else [float(cell.real()) for cell in axis.cells]
        for role, axis in (("x", table.x_axis), ("y", table.y_axis))
    }
    if any(values is not None and not all(math.isfinite(value) for value in values) for values in axes.values()):
        raise ValueError("An import axis contains non-finite values")
    return axes


def _import_coordinates(table: Table, axes: dict[str, Any]) -> dict[str, Any]:
    return {
        role: axes[role] if axes[role] is not None else _axis_values(table, role, size)
        for role, size in zip(("x", "y"), table.shape())
    }


def _import_compatibility(
    target: RomImage, table: Table, donor: RomImage, source: Table,
) -> str | None:
    try:
        if target is donor:
            raise ValueError("Choose a separate donor BIN")
        if target._force_loaded or donor._force_loaded:
            raise ValueError("Import requires normally matched definitions; forced sessions are not supported")
        _require_editable(table)
        if _import_kind(table) != _import_kind(source):
            raise ValueError("Donor and destination must have the same numeric kind and X/Y orientation")
        sx, sy = table.shape()
        dx, dy = source.shape()
        if dx > sx or dy > sy:
            raise ValueError("Each donor dimension must be the same as or smaller than the destination")
        if table.cells[0].scale.units.strip() != source.cells[0].scale.units.strip():
            raise ValueError("Donor and destination data units do not match")
        integer_types = {"uint8", "int8", "uint16", "int16", "uint32", "int32"}
        for owner in (table, source, table.x_axis, table.y_axis, source.x_axis, source.y_axis):
            if owner is not None and owner.definition.storage_address is not None:
                if (owner.definition.storage_type or "uint8") not in integer_types:
                    raise ValueError("Import supports only integer-backed numerical storage")
        for role, count, donor_count in (("x", sx, dx), ("y", sy, dy)):
            axis, other = _axis_table(table, role), _axis_table(source, role)
            definition = getattr(table.definition, f"{role}_axis")
            other_definition = getattr(source.definition, f"{role}_axis")
            if axis is None and other is None:
                if count > 1:
                    if _import_label(table.name) != _import_label(source.name):
                        raise ValueError("Index-only axes require the same calibration name")
                    if definition is not None or other_definition is not None:
                        labels = None if definition is None else (definition.name, definition.static_values)
                        other_labels = None if other_definition is None else (other_definition.name, other_definition.static_values)
                        if count != donor_count or labels != other_labels:
                            raise ValueError(f"Categorical {role.upper()} axes require matching labels and dimensions")
                continue
            if axis is None or other is None:
                raise ValueError(f"A numerical {role.upper()} axis is required in both tables")
            if len(axis.cells) != count or len(other.cells) != donor_count:
                raise ValueError(f"{role.upper()} axis length does not match its table dimension")
            if axis.cells[0].scale.units.strip() != other.cells[0].scale.units.strip():
                raise ValueError(f"{role.upper()} axis units do not match")
            if count > 1:
                left_log = _import_label(definition.logparam if definition else None)
                right_log = _import_label(other_definition.logparam if other_definition else None)
                left_name = _import_label(definition.name if definition else None)
                right_name = _import_label(other_definition.name if other_definition else None)
                if not (
                    left_log == right_log if left_log and right_log
                    else left_name and left_name == right_name
                ):
                    raise ValueError(f"{role.upper()} axis quantities do not match or are unidentified")
    except (ValueError, ECUEditorError) as exc:
        return str(exc)
    return None


def _import_validate_grid(
    table: Table, values: Any, axes: dict[str, Any], *, roles_to_validate: set[str] | None = None,
) -> None:
    import numpy as np
    from ecueditor.core.mapstudio import (
        CurveData, MapData, MapValidationError, collapse_duplicate_curve, collapse_duplicate_map,
    )
    kind = _import_kind(table)
    sx, sy = table.shape()
    array = np.asarray(values, dtype=float)
    coordinates = _import_coordinates(table, axes)
    if roles_to_validate is not None:
        # Validation-only coordinates: ignore untouched axes, not their data rows/columns.
        coordinates = {
            role: coordinates[role] if role in roles_to_validate else np.arange(size)
            for role, size in zip(("x", "y"), table.shape())
        }
    if array.shape != (sy, sx):
        raise ValueError("Imported data dimensions do not match its table")
    if not np.all(np.isfinite(array)):
        raise ValueError("Imported data contains non-finite values")
    for role, size in (("x", sx), ("y", sy)):
        axis = np.asarray(coordinates[role], dtype=float)
        if axis.ndim != 1 or axis.size != size:
            raise ValueError(f"{role.upper()} axis length does not match its table dimension")
        if not np.all(np.isfinite(axis)):
            raise ValueError(f"{role.upper()} axis contains non-finite values")
    if kind == "map":
        collapse_duplicate_map(MapData(coordinates["x"], coordinates["y"], array))
    elif kind != "scalar":
        role = "x" if kind == "curve-x" else "y"
        try:
            collapse_duplicate_curve(CurveData(coordinates[role], array.reshape(-1)))
        except MapValidationError as exc:
            if role == "y":
                raise MapValidationError(str(exc).replace("X axis", "Y axis").replace("X breakpoint", "Y breakpoint")) from exc
            raise


def _import_quantize(
    cells: list[DataCell], values: Any, label: str,
) -> tuple[list[tuple[DataCell, int]], list[float], int]:
    pairs, shown, rounded = [], [], 0
    if len(cells) != len(values):
        raise ValueError(f"{label} dimensions do not match the destination")
    for cell, requested in zip(cells, values):
        value = float(requested)
        if not math.isfinite(value):
            raise ValueError(f"{label} contains a non-finite value")
        # Preserve an exact no-op even when a definition's inverse is approximate.
        candidate = cell.raw if value == cell.real() else cell.scale.to_raw(value)
        if not math.isfinite(candidate):
            raise ValueError(f"{label} inverse scaling produces a non-finite value")
        raw = round(candidate)
        if raw < cell.storage_min or raw > cell.storage_max:
            raise ValueError(f"{label} value {value:.12g} is outside its storage range")
        real = float(cell.scale.to_real(raw))
        if not math.isfinite(real):
            raise ValueError(f"{label} scaling produces a non-finite value")
        rounded += not math.isclose(real, value, rel_tol=1e-12, abs_tol=1e-12)
        pairs.append((cell, int(raw)))
        shown.append(real)
    return pairs, shown, rounded


def _import_physical_preview(
    session: RomImage, table: Table, pairs: list[tuple[DataCell, int]],
) -> tuple[list[dict[str, Any]], str | None, list[str]]:
    from ecueditor.core.mapstudio import MapValidationError
    from ecueditor.core.rom.storage import storage_width, write_int, write_int_at
    from ecueditor.core.rom.table import build_table

    metadata = _storage_metadata(session, table)
    candidate = bytearray(session.data)
    writes: dict[int, int] = {}
    for cell, raw in pairs:
        item = metadata.get(id(cell))
        if item is None:
            raise ValueError("Import cannot write a static or unavailable axis")
        offsets = tuple(item["file_offsets"])
        little = item["endian"] == "little"
        encoded = bytearray(len(offsets))
        write_int(encoded, 0, raw, item["storage_type"], little)
        for offset, byte in zip(offsets, encoded):
            if offset in writes and writes[offset] != byte:
                return [], f"Conflicting overlapping import writes at file offset 0x{offset:X}", []
            writes[offset] = byte
        write_int_at(candidate, offsets, raw, item["storage_type"], little)
    changed_offsets = {offset for offset, byte in writes.items() if session.data[offset] != byte}
    if not changed_offsets:
        return [], None, []
    shared, errors, warnings = [], [], []
    for owner in sorted(session.storage_aliases(table), key=session.table_key):
        model, endian = session.memory_model_for(owner), session.endian_default_for(owner)
        if not any(
            changed_offsets.intersection(cell_file_offsets(model, address, storage_type))
            for _cell, address, storage_type, _little in iter_storage_cells(owner, endian)
        ):
            continue
        proposed = build_table(owner.definition, candidate, model, endian)
        roles = [
            role for role, before, after in (
                ("data", owner, proposed), ("x", owner.x_axis, proposed.x_axis),
                ("y", owner.y_axis, proposed.y_axis),
            )
            if before is not None and after is not None
            and any(left.raw != right.raw for left, right in zip(before.cells, after.cells))
        ]
        if owner is not table:
            section, name = session.table_key(owner)
            shared.append({"section": section, "name": name, "roles": roles})
        try:
            if owner.definition.locked:
                raise ValueError("the table is locked by its definition")
            if isinstance(proposed, SwitchTable) and proposed.active_state() is None:
                raise ValueError("the import creates an unrecognized switch state")
            if isinstance(proposed, BitwiseSwitchTable):
                known_bits = 0
                for _name, position in owner.definition.bits:
                    known_bits |= 1 << position
                width_mask = (1 << (8 * storage_width(owner.definition.storage_type or "uint8"))) - 1
                changed_bits = (owner.cells[0].raw ^ proposed.cells[0].raw) & width_mask
                if changed_bits & ~known_bits:
                    raise ValueError("the import changes unnamed switch bits")
            if any(not math.isfinite(float(cell.real())) for cell in _all_table_cells(proposed)):
                raise ValueError("shared storage produces a non-finite value")
            if owner is not table and proposed.definition.type in {"1D", "2D", "3D"}:
                sx, sy = proposed.shape()
                values = [[proposed.cell_at(x, y).real() for x in range(sx)] for y in range(sy)]
                axes = _import_axes(proposed)
                axis_only = len(roles) == 1 and roles[0] in {"x", "y"}
                try:
                    _import_validate_grid(
                        proposed, values, axes, roles_to_validate=set(roles) if axis_only else None,
                    )
                except MapValidationError as exc:
                    warnings.append(
                        f"Shared table {owner.name!r}: {exc} "
                        "Review its axes and values after importing."
                    )
                if axis_only:
                    try:
                        _import_validate_grid(
                            proposed, values, axes, roles_to_validate={"x", "y"} - set(roles),
                        )
                    except MapValidationError as exc:
                        warnings.append(
                            f"Shared table {owner.name!r} retains a pre-existing issue outside the changed "
                            f"{roles[0].upper()} axis: {exc} Its other axes and data are unchanged; "
                            "firmware support is not verified."
                        )
        except (ValueError, ArithmeticError, ECUEditorError) as exc:
            errors.append(f"Import would invalidate shared table {owner.name!r}: {exc}")
    return shared, errors[0] if errors else None, warnings


def import_candidates(target: RomImage, table: Table, donor: RomImage) -> list[dict[str, Any]]:
    candidates = []
    for section in donor.sections:
        for name, source in donor.section_tables(section.key).items():
            if source.definition.type not in {"1D", "2D", "3D"}:
                continue
            sx, sy = source.shape()
            reason = _import_compatibility(target, table, donor, source)
            candidates.append({
                "section": section.key, "name": name, "category": source.definition.category,
                "size_x": sx, "size_y": sy,
                "units": source.cells[0].scale.units if source.cells else "",
                "compatible": reason is None, "reason": reason,
            })
    candidates.sort(key=lambda row: (not row["compatible"], row["name"] != table.name, row["name"], row["section"]))
    return candidates


def preview_import(target: RomImage, table: Table, donor: RomImage, source: Table,
                   *, mode: str = "axes") -> ImportPreview:
    """Preview a compatible donor-table import without touching either ROM."""
    from ecueditor.core.mapstudio import (
        CurveData, MapData, MapValidationError, resample_curve, resample_map,
    )
    if mode not in {"axes", "resample"}:
        raise ValueError("Import mode must be axes or resample")
    payload: dict[str, Any] = {
        "mode": mode, "can_apply": False,
        "error": None, "values": [], "axes": {"x": None, "y": None},
        "changed_cells": 0, "changed_axis_cells": 0, "quantized_cells": 0,
        "padded_rows": 0, "padded_columns": 0, "shared_tables": [], "warnings": [],
    }
    pairs: list[tuple[DataCell, int]] = []
    try:
        reason = _import_compatibility(target, table, donor, source)
        if reason:
            raise ValueError(reason)
        sx, sy = table.shape()
        dx, dy = source.shape()
        axes, source_axes = _import_axes(table), _import_axes(source)
        coordinates = _import_coordinates(table, axes)
        donor_coordinates = _import_coordinates(source, source_axes)
        values = np.asarray([cell.real() for cell in source.cells], dtype=float).reshape(dy, dx)
        # Copying representable cells does not require an interpolatable grid.
        if mode == "resample":
            _import_validate_grid(source, values, source_axes)
        if mode == "axes":
            values = np.pad(values, ((0, sy - dy), (0, sx - dx)), mode="edge")
            axes = {
                role: None if source_axes[role] is None else np.pad(source_axes[role], (0, size - donor_size), mode="edge").tolist()
                for role, size, donor_size in (("x", sx, dx), ("y", sy, dy))
            }
            payload["padded_rows"], payload["padded_columns"] = sy - dy, sx - dx
        elif sx > 1 and sy > 1:
            values = resample_map(
                MapData(donor_coordinates["x"], donor_coordinates["y"], values),
                coordinates["x"], coordinates["y"],
                method="bilinear", boundary="hold",
            ).map_data.z
        elif sx * sy > 1:
            role = "x" if sx > 1 else "y"
            # The curve resampler requires distinct targets; expand its result back onto
            # the existing destination padding without changing a single axis byte.
            from ecueditor.core.mapstudio.model import validate_map_axis
            current = validate_map_axis(coordinates[role], "Destination axis")
            unique, inverse = np.unique(current, return_inverse=True)
            values = resample_curve(
                CurveData(donor_coordinates[role], values.reshape(-1)), unique,
                method="linear", boundary="hold",
            ).curve_data.values[inverse].reshape(sy, sx)
        payload["values"], payload["axes"] = values.tolist(), axes
        pairs, shown, rounded = _import_quantize(table.cells, values.reshape(-1), "Table data")
        payload["values"] = np.asarray(shown).reshape(sy, sx).tolist()
        payload["quantized_cells"] = rounded
        if mode == "axes":
            for role in ("x", "y"):
                axis = _axis_table(table, role)
                if axis is None:
                    continue
                if axis.definition.storage_address is None:
                    if not np.array_equal(axes[role], [cell.real() for cell in axis.cells]):
                        raise ValueError(f"{role.upper()} axis is read-only; resample onto the destination axes instead")
                    continue
                axis_pairs, shown, rounded = _import_quantize(axis.cells, axes[role], f"{role.upper()} axis")
                pairs.extend(axis_pairs)
                axes[role] = shown
                payload["quantized_cells"] += rounded
                payload["changed_axis_cells"] += sum(cell.raw != raw for cell, raw in axis_pairs)
        payload["changed_cells"] = sum(cell.raw != raw for cell, raw in pairs)
        try:
            _import_validate_grid(table, payload["values"], axes)
        except MapValidationError as exc:
            payload["warnings"].append(
                f"Imported table {table.name!r}: {exc} Review its axes and values after importing."
            )
        if any(axis is not None and len(set(axis)) != len(axis) for axis in axes.values()):
            payload["warnings"].append(
                "Repeated axis breakpoints may make interpolation ambiguous. "
                "Review affected tables before using the calibration."
            )
        if mode == "resample":
            payload["warnings"].append("Linear/bilinear interpolation uses edge hold outside the donor axis range; destination axes stay unchanged.")
        shared, error, warnings = _import_physical_preview(target, table, pairs)
        payload["shared_tables"] = shared
        payload["warnings"].extend(warnings)
        if shared:
            payload["warnings"].append("Shared physical storage updates the listed destination tables; their other data is not resampled.")
        if error:
            raise ValueError(error)
        payload["can_apply"] = True
    except (ValueError, TypeError, ArithmeticError, ECUEditorError) as exc:
        payload["error"] = str(exc)
    proposal = None
    if payload["can_apply"]:
        raw_by_cell = {id(cell): raw for cell, raw in pairs}
        sx, sy = table.shape()
        is_curve = table.definition.type == "2D" or sx == 1 or sy == 1
        shape = (len(table.cells),) if is_curve else (sy, sx)
        def axis_proposal(role):
            axis = _axis_table(table, role)
            if mode != "axes" or axis is None or axis.definition.storage_address is None:
                return None, None
            return np.asarray(payload["axes"][role], dtype=float), np.asarray([raw_by_cell[id(cell)] for cell in axis.cells], dtype=int)
        x, x_raw = axis_proposal("y" if is_curve and sx == 1 and sy > 1 else "x")
        y, y_raw = (None, None) if is_curve else axis_proposal("y")
        proposal = QuantizedTableProposal(
            np.asarray(payload["values"], dtype=float).reshape(shape),
            np.asarray([raw_by_cell[id(cell)] for cell in table.cells], dtype=int).reshape(shape),
            x, x_raw, y, y_raw,
        )
    return ImportPreview(payload, proposal, bytes(target.data), fingerprint_table(table), target, table)


def validated_proposal(preview: ImportPreview, target: RomImage, table: Table) -> QuantizedTableProposal:
    """Recheck the preview before the UI commits it through its normal undo owner."""
    if (preview.target is not target or preview.table is not table
            or preview.baseline != bytes(target.data) or preview.fingerprint != fingerprint_table(table)):
        raise ValueError("Import preview is stale; generate a new preview")
    _require_editable(table)
    if not preview.report["can_apply"] or preview.proposal is None:
        raise ValueError(preview.report["error"] or "Import preview cannot be applied")
    return preview.proposal


def table_view(table: Table) -> dict[str, Any]:
    """Return decoded rows and coordinates for a read-only import preview."""
    sx, sy = table.shape()
    return {
        "values": np.asarray([cell.real() for cell in table.cells], dtype=float).reshape(sy, sx),
        "axes": _import_coordinates(table, _import_axes(table)),
    }
