from __future__ import annotations
from ecueditor.core.errors import TableError

_WIDTH = {"uint8": 1, "int8": 1, "uint16": 2, "int16": 2, "uint32": 4, "int32": 4,
          "float": 4, "movi20": 4, "movi20s": 4}


def _require_integer_storage(storage_type: str) -> None:
    if storage_type == "float":
        raise TableError(
            "floating-point storage is not supported by integer-backed ROM table cells"
        )


def _check_range(data, offset: int, width: int) -> None:
    if offset < 0 or offset + width > len(data):
        raise TableError(
            f"storage range 0x{offset:X}..0x{offset + width:X} is outside ROM image "
            f"(size 0x{len(data):X})"
        )

def storage_width(storage_type: str) -> int:
    try:
        return _WIDTH[storage_type]
    except KeyError as exc:
        raise TableError(f"unknown storage type {storage_type!r}") from exc

def is_signed(storage_type: str) -> bool:
    return storage_type.startswith("int") or storage_type.startswith("movi20")

def storage_bounds(storage_type: str) -> tuple[int, int]:
    w = storage_width(storage_type)
    _require_integer_storage(storage_type)
    bits = w * 8
    if is_signed(storage_type):
        return (-(1 << (bits - 1)), (1 << (bits - 1)) - 1)
    return (0, (1 << bits) - 1)

def read_int(data, offset: int, storage_type: str, little_endian: bool) -> int:
    w = storage_width(storage_type)
    _require_integer_storage(storage_type)
    _check_range(data, offset, w)
    chunk = bytes(data[offset:offset + w])
    v = int.from_bytes(chunk, "little" if little_endian else "big", signed=False)
    if is_signed(storage_type) and v >= (1 << (w * 8 - 1)):
        v -= (1 << (w * 8))
    return v


def _validate_offsets(data, offsets: tuple[int, ...], storage_type: str) -> int:
    width = storage_width(storage_type)
    if len(offsets) != width:
        raise TableError(f"{storage_type} requires {width} byte offsets")
    if len(set(offsets)) != width:
        raise TableError("mapped byte offsets must be distinct")
    for offset in offsets:
        _check_range(data, offset, 1)
    return width


def read_int_at(
    data,
    offsets: tuple[int, ...],
    storage_type: str,
    little_endian: bool,
) -> int:
    """Read one logical value whose bytes may not be physically contiguous."""
    width = _validate_offsets(data, offsets, storage_type)
    if offsets == tuple(range(offsets[0], offsets[0] + width)):
        return read_int(data, offsets[0], storage_type, little_endian)
    chunk = bytes(read_int(data, offset, "uint8", False) for offset in offsets)
    return read_int(chunk, 0, storage_type, little_endian)


def write_int(data: bytearray, offset: int, value: int, storage_type: str, little_endian: bool) -> None:
    w = storage_width(storage_type)
    _require_integer_storage(storage_type)
    _check_range(data, offset, w)
    lo, hi = storage_bounds(storage_type)
    if not (lo <= value <= hi):
        raise TableError(f"value {value} out of range for {storage_type}")
    data[offset:offset + w] = int(value).to_bytes(w, "little" if little_endian else "big",
                                                   signed=is_signed(storage_type))


def write_int_at(
    data: bytearray,
    offsets: tuple[int, ...],
    value: int,
    storage_type: str,
    little_endian: bool,
) -> None:
    """Write one logical value whose bytes may not be physically contiguous."""
    width = _validate_offsets(data, offsets, storage_type)
    if offsets == tuple(range(offsets[0], offsets[0] + width)):
        write_int(data, offsets[0], value, storage_type, little_endian)
        return
    encoded = bytearray(width)
    write_int(encoded, 0, value, storage_type, little_endian)
    for offset, byte in zip(offsets, encoded):
        write_int(data, offset, byte, "uint8", False)
