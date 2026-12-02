"""Bridge MAF scaling results to definition-backed ECU tables."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np

from ecueditor.core.maf_eligibility import is_manual_maf_candidate
from ecueditor.core.mapstudio import QuantizedTableProposal, quantize_table_proposal
from ecueditor.core.rom.table import Table

from .grids import CANONICAL_GRID_ID, CANONICAL_VOLTAGES_V
from .models import DiameterMetadata, MafRecord, ScalingRequest, ScalingResult
from .scaling import scale_maf

KNOWN_MAF_TABLE_NAMES = frozenset(
    {
        "MAF",
        "MAF (1024 kg/hr Mode) (256x1)",
        "MAF (2048 kg/hr Mode) (EDIT)",
    }
)


@dataclass(frozen=True, slots=True)
class MafPreview:
    result: ScalingResult
    proposal: QuantizedTableProposal
    changes: np.ndarray
    floored_count: int
    destination_min: float
    destination_max: float


def is_known_maf_destination(table: Table) -> bool:
    return table.name.strip() in KNOWN_MAF_TABLE_NAMES and is_manual_maf_candidate(table)


def shape_maf_values(table: Table, values: Sequence[float]) -> np.ndarray:
    """Return a 256-point MAF curve in the destination definition's display shape."""

    shaped = np.asarray(tuple(values), dtype=float)
    if shaped.size != len(table.cells):
        raise ValueError(
            f"MAF source contains {shaped.size} values; destination requires {len(table.cells)}."
        )
    sx, sy = table.shape()
    if table.definition.type == "2D" or sx == 1 or sy == 1:
        return shaped
    return shaped.reshape(sy, sx)


def _defined_grid(table: Table) -> tuple[float, ...] | None:
    for axis, stored in ((table.definition.x_axis, table.x_axis),
                         (table.definition.y_axis, table.y_axis)):
        if axis is None or axis.scale is None or axis.scale.units.lower() not in {"v", "volt", "volts"}:
            continue
        values = axis.static_values
        if values is None and stored is not None:
            values = tuple(cell.real() for cell in stored.cells)
        if values is not None and len(values) == 256:
            grid = tuple(float(v) for v in values)
            if not np.all(np.isfinite(grid)) or not np.all(np.diff(grid) > 0):
                raise ValueError("MAF voltage breakpoints must increase across the table.")
            return grid
    return None


def maf_axis_source(rom, table: Table) -> Table:
    if _defined_grid(table) is not None:
        return table
    layout = rom.cell_byte_layout(table)
    candidates = [other for other in rom.storage_aliases(table)
                  if other is not table and len(other.cells) == len(table.cells)
                  and rom.cell_byte_layout(other) == layout and _defined_grid(other) is not None]
    if len({_defined_grid(other) for other in candidates}) > 1:
        raise ValueError("Overlapping MAF curves have different voltage axes. Open the intended curve.")
    return candidates[0] if candidates else table


def _voltage_grid(table: Table) -> tuple[float, ...]:
    return _defined_grid(table) or CANONICAL_VOLTAGES_V


def maf_voltage_axes(
    table: Table, *, catalog: bool = False, axis_source: Table | None = None,
) -> tuple[tuple[float, ...], tuple[float, ...] | None]:
    """Return canonical voltage headers in the destination's display shape."""

    sx, sy = table.shape()
    if sx * sy != len(CANONICAL_VOLTAGES_V):
        raise ValueError("MAF voltage axes require a 256-cell destination.")
    grid = CANONICAL_VOLTAGES_V if catalog else _voltage_grid(axis_source or table)
    if table.definition.type == "2D" or sx == 1 or sy == 1:
        return grid, None
    return grid[:sx], grid[::sx]


def _destination_values(table: Table) -> np.ndarray:
    return shape_maf_values(table, [cell.real() for cell in table.cells])


def table_maf_record(table: Table, *, axis_source: Table | None = None) -> MafRecord:
    """Snapshot a compatible table as a 256-point MAF source curve."""

    if not is_manual_maf_candidate(table):
        raise ValueError("A table MAF source must be editable and contain exactly 256 cells.")
    grid = _voltage_grid(axis_source or table)
    return MafRecord(
        id="current-table",
        display_name=f"{table.name} (current values)",
        manufacturer=None,
        part_number=None,
        variant=None,
        source_header=table.name,
        voltage_unit="V",
        flow_unit="kg/hr",
        voltage_grid_id=CANONICAL_GRID_ID if grid == CANONICAL_VOLTAGES_V else "definition",
        voltage_values_v=grid,
        flow_values_kg_per_hr=tuple(
            float(value) for value in _destination_values(table).reshape(-1)
        ),
        source_tube_diameter=DiameterMetadata(None, None, "unknown", None),
        default_tube_diameter_in=3.0,
        source_workbook_filename="",
        source_sheet="",
        source_cell_range="",
        source_workbook_sha256="",
        data_sha256="",
        notes=("Snapshot of the current definition-scaled table values.",),
        uncertainty=("Source inside diameter must be supplied by the user.",),
    )


def _destination_range(table: Table) -> tuple[float, float]:
    bounds = [
        value
        for cell in table.cells
        for value in (
            cell.scale.to_real(cell.storage_min),
            cell.scale.to_real(cell.storage_max),
        )
    ]
    return float(min(bounds)), float(max(bounds))


def build_maf_preview(
    table: Table,
    request: ScalingRequest,
    *,
    floor_negative: bool = False,
    axis_source: Table | None = None,
) -> MafPreview:
    if not is_manual_maf_candidate(table):
        raise ValueError("MAF Scaling requires an editable numeric table with exactly 256 cells.")

    result = scale_maf(request, destination_voltages=_voltage_grid(axis_source or table))
    flat = np.asarray(result.flow_values_kg_per_hr, dtype=float)
    floored_count = int(np.count_nonzero(flat < 0)) if floor_negative else 0
    if floor_negative:
        flat = np.maximum(flat, 0.0)

    values = shape_maf_values(table, flat)
    proposal = quantize_table_proposal(table, values)
    current = _destination_values(table)
    destination_min, destination_max = _destination_range(table)
    return MafPreview(
        result=result,
        proposal=proposal,
        changes=proposal.values - current,
        floored_count=floored_count,
        destination_min=destination_min,
        destination_max=destination_max,
    )
