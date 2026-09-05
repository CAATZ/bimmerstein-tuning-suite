"""MAF destination checks without loading numerical scaling features."""

from __future__ import annotations

from ecueditor.core.rom.table import Table


def is_manual_maf_candidate(table: Table) -> bool:
    """Return whether the current table can safely receive a 256-point curve."""

    table_type = table.definition.type.casefold()
    return (
        len(table.cells) == 256
        and table.definition.storage_address is not None
        and not bool(getattr(table.definition, "locked", False))
        and "switch" not in table_type
    )
