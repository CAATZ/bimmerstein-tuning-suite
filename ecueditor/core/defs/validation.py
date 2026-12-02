from __future__ import annotations

from ecueditor.core.defs.model import AxisDef, ScaleDef, TableDef
from ecueditor.core.errors import DefinitionError, TableError
from ecueditor.core.rom import storage
from ecueditor.core.rom.table import definition_data_cell_count
from ecueditor.core.scaling.expression import compile_expression
from ecueditor.core.scaling.scale import Scale


def _preflight_scale(
    scale: ScaleDef | None,
    context: str,
    *,
    require_inverse: bool,
) -> None:
    if scale is None:
        return
    try:
        compile_expression(scale.expression)
        if scale.to_byte.strip():
            compile_expression(scale.to_byte)
        elif require_inverse:
            Scale(expression=scale.expression, affine=scale.affine).to_raw(0.0)
    except Exception as exc:
        raise DefinitionError(f"{context}: {exc}") from exc


def _axis_cell_count(axis: AxisDef, table: TableDef) -> int:
    dimension = table.size_x if axis.role == "X" else table.size_y
    return axis.size if axis.size is not None else (dimension or 1)


def _preflight_storage(address: int | None, count: int, storage_type: str | None,
                       image_size: int | None, context: str) -> None:
    kind = storage_type or "uint8"
    try:
        width = storage.storage_width(kind)
        if address is None:
            return
        storage.storage_bounds(kind)
    except TableError as exc:
        raise DefinitionError(f"{context}: {exc}") from exc
    # Preflight uses the definition's own declared framing, where offsets are direct.
    if address < 0 or (image_size is not None and address + count * width > image_size):
        raise DefinitionError(f"{context}: storage extends outside the declared image")


def _validate_axis(
    axis: AxisDef | None,
    table: TableDef,
    image_size: int | None,
    context: str,
) -> None:
    if axis is None:
        return
    axis_context = f"{context} {axis.role} axis"
    _preflight_scale(axis.scale, axis_context, require_inverse=not table.locked)
    count = _axis_cell_count(axis, table)
    if count <= 0:
        raise DefinitionError(f"{axis_context}: invalid cell count {count}")
    expected = (
        definition_data_cell_count(table)
        if table.type == "2D"
        else (table.size_x or 1) if axis.role == "X" else (table.size_y or 1)
    )
    if table.type in {"2D", "3D"} and count != expected:
        raise DefinitionError(
            f"{axis_context}: {count} cells do not match table dimension {expected}"
        )
    if (
        axis.static_values is not None
        and all(isinstance(value, float) for value in axis.static_values)
        and len(axis.static_values) != expected
    ):
        raise DefinitionError(
            f"{axis_context}: {len(axis.static_values)} static values "
            f"do not match table dimension {expected}"
        )
    if axis.storage_address is None:
        return
    _preflight_storage(axis.storage_address, count, axis.storage_type, image_size, axis_context)


def validate_table(table: TableDef, image_size: int | None, context: str) -> None:
    if table.storage_address is not None and table.type == "3D" and (
        table.size_x is None or table.size_y is None
    ):
        raise DefinitionError(f"{context}: missing sizex/sizey")
    for dimension in (table.size_x, table.size_y):
        if dimension is not None and dimension <= 0:
            raise DefinitionError(
                f"{context}: invalid table dimension {dimension}"
            )
    _preflight_scale(
        table.scale,
        context,
        require_inverse=not table.locked,
    )
    _preflight_storage(
        table.storage_address, definition_data_cell_count(table),
        table.storage_type, image_size, context,
    )
    if table.type == "BitwiseSwitch" and table.storage_address is not None:
        bits = 8 * storage.storage_width(table.storage_type or "uint8")
        for name, position in table.bits:
            if not isinstance(position, int) or not 0 <= position < bits:
                raise DefinitionError(f"{context}: invalid bit position {position!r} for {name!r}")
    _validate_axis(table.x_axis, table, image_size, context)
    _validate_axis(table.y_axis, table, image_size, context)
