# SPDX-License-Identifier: GPL-2.0-or-later
# Copyright (c) 2026 CAATZ. Adapted from the MIT-licensed MS41 Flasher; see THIRD_PARTY_NOTICES.md.


def _table_entry(value: int) -> int:
    for _ in range(8):
        value = (value >> 1) ^ (0xA001 if value & 1 else 0)
    return value


_TABLE = tuple(_table_entry(i) for i in range(256))


def crc16(data: bytes | bytearray | memoryview, seed: int) -> int:
    """Reflected CRC-16 with the Siemens image's initial value."""
    for byte in data:
        seed = (seed >> 8) ^ _TABLE[(seed ^ byte) & 0xFF]
    return seed
