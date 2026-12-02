# SPDX-License-Identifier: GPL-2.0-or-later
# Includes code adapted from MS41 Projects/Flasher under the MIT License.
# Copyright (c) 2026 CAATZ
# Modified for BimmerStein Tuning Suite on 2026-12-01; see THIRD_PARTY_NOTICES.md.

from __future__ import annotations
from ecueditor.core.plugins.registry import register
from ecueditor.core.checksum.base import ChecksumReport, RegionStatus
from ecueditor.core.checksum.crc import crc16 as _crc
from ecueditor.core.errors import ChecksumError

# ─────────────────────────────────────────────────────────────────────────────
# There are THREE checksum systems in a 256 KB MS41 image, all CRC-16 (poly 0xA001,
# reflected, table-driven), all computed directly on FILE offsets (no whole-image
# swap), and all stored little-endian:
#
#   1. Boot-sector checksum
#        region  : file[0x4000 : 0x5C14]
#        initial : 0x4711 (constant)
#        stored  : file[0x5C80] (uint16 LE)
#
#   2. Program checksum  (3 regions, CRC chained through them)
#        initial : big-endian uint16 at file[0x6066]
#        starts  : logical 0x2100, 0x4000, 0x20000
#        ends    : three exclusive logical endpoints stored as uint32 LE at file
#                  0x634E. Adjacent 0x4000-byte banks are swapped in a full read.
#        stored  : file[0x6050] (uint16 LE)
#
#   3. Calibration checksum table  (the "4E 00 FF FF" block at the cal section)
#        A linked list: at the block start a table of uint16 offsets (SS) each
#        points to where a 2-byte checksum is stored; the checksummed region runs
#        from the previous slot to that slot.  initial = big-endian uint16 at
#        (block_start + 0x0E).  Each checksum stored uint16 LE.  ~16 entries.
#
# The three systems cover disjoint regions and none include their own stored bytes,
# so they can be corrected independently and in any order.
#
# Separately, a checksum-ENABLE switch byte exists at file 0x605C
# (0x30 = ECU verifies at boot / stock, 0xFF = verification disabled).
#
# The same boot, program and calibration correction policy applies to every
# supported MS41 variant. The verification switch remains independent image state.
# ─────────────────────────────────────────────────────────────────────────────

import struct
from typing import List, Tuple

FULL_ROM_SIZE = 256 * 1024     # 262144
TUNE_SIZE     = 24  * 1024     # 24576

CHECKSUM_SWITCH_ADDR = 0x605C
CK_ENABLED  = 0x30
CK_DISABLED = 0xFF

_BOOT_REGION = (0x4000, 0x5C14)
_BOOT_INIT   = 0x4711
_BOOT_STORE  = 0x5C80

_PROG_INIT_AT = 0x6066         # big-endian uint16
_PROG_STORE   = 0x6050
_CAL_MAGIC    = b"\x4E\x00\xFF\xFF"


def _u16le(d, a): return d[a] | (d[a + 1] << 8)
def _be16(d, a):  return (d[a] << 8) | d[a + 1]

# ─────────────────────────── Individual checksums ─────────────────────────────

def _boot_calc(d) -> int:
    return _crc(d[_BOOT_REGION[0]:_BOOT_REGION[1]], _BOOT_INIT)

def _prog_calc(d) -> int:
    end_a, end_b, end_c = struct.unpack_from("<III", d, 0x634E)
    if not (0x2100 < end_a <= 0x4000 and 0x4000 < end_b <= 0x8000
            and 0x20000 < end_c <= FULL_ROM_SIZE):
        raise ChecksumError("Invalid MS41 program checksum bounds in the ROM header.")
    image = memoryview(d)
    crc = _crc(image[0x6100:0x4000 + end_a], _be16(d, _PROG_INIT_AT))
    crc = _crc(image[:end_b - 0x4000], crc)
    for bank in range(0x20000, end_c, 0x4000):
        offset = bank ^ 0x4000
        length = min(0x4000, end_c - bank)
        crc = _crc(image[offset:offset + length], crc)
    return crc


def _program_region(d) -> RegionStatus:
    try:
        calculated = _prog_calc(d)
    except ChecksumError as exc:
        return RegionStatus("Program", "unavailable", str(exc))
    stored = _u16le(d, _PROG_STORE)
    return RegionStatus("Program", "ok" if stored == calculated else "mismatch",
                        f"stored 0x{stored:04X} / calc 0x{calculated:04X}")

def _cal_entries(d) -> list[tuple[int, int]]:
    """Return checksum slots only after reaching the table's terminator."""
    start = d.find(_CAL_MAGIC)
    if start < 0 or start + 0x10 > len(d):
        return []
    init = _be16(d, start + 0x0E)
    pos = start
    entries: list[tuple[int, int]] = []
    while pos + 2 <= len(d):
        ss = _u16le(d, pos)
        if ss == 0xFFFF:
            return entries
        store = start + ss
        if len(entries) == 20 or store < pos + 2 or store + 2 > len(d):
            break
        entries.append((store, _crc(d[pos:store], init)))
        pos = store + 2
    return []


# ─────────────────────────── Public verify / correct ─────────────────────────

def _cal_verify(d) -> Tuple[bool, int, int]:
    """Return (all_ok, n_ok, n_total) for the calibration checksum table."""
    cal = _cal_entries(d)
    n_ok = sum(1 for a, c in cal if _u16le(d, a) == c)
    return (n_ok == len(cal) and len(cal) > 0), n_ok, len(cal)


def verify_checksum(data: bytearray) -> Tuple[bool, List[str]]:
    """
    Verify MS41 checksums. Returns (all_ok, details).
      * 256 KB full ROM : boot-sector + program + calibration table + switch state.
      * 24 KB partial   : calibration checksum table (the only checksums present in
        the partial; boot/program live outside it and are unaffected by cal edits).
    """
    size = len(data)
    d = bytearray(data)

    if size == FULL_ROM_SIZE:
        details = []
        ok = True
        bc, bs = _boot_calc(d), _u16le(d, _BOOT_STORE)
        details.append(f"Boot-sector  : stored 0x{bs:04X} / calc 0x{bc:04X}  "
                       f"{'OK' if bc == bs else 'MISMATCH'}")
        ok &= (bc == bs)
        program = _program_region(d)
        details.append(f"Program      : {program.detail}  {program.status.upper()}")
        ok &= (program.status == "ok")
        cal_ok, n_ok, n_tot = _cal_verify(d)
        details.append(f"Calibration  : {n_ok}/{n_tot} checksums OK")
        ok &= cal_ok
        details.append(f"Verify switch: {checksum_state(d).upper()} "
                       f"[0x{CHECKSUM_SWITCH_ADDR:05X}=0x{d[CHECKSUM_SWITCH_ADDR]:02X}]")
        return ok, details

    if size == TUNE_SIZE:
        cal_ok, n_ok, n_tot = _cal_verify(d)
        if n_tot == 0:
            return False, ["24 KB partial: no calibration checksum table could be read."]
        return cal_ok, [
            f"24 KB partial — calibration checksum table: {n_ok}/{n_tot} OK.",
            "Boot/program checksums are outside the partial and unaffected by "
            "calibration edits, so the cal table is what a partial write must fix.",
        ]

    return False, [f"File size {size:,} bytes is not a recognised MS41 image "
                   f"(expected 262,144 or 24,576 bytes)."]


def correct_checksums(data: bytearray, correct_program: bool = True
                      ) -> Tuple[bytearray, List[str]]:
    """
    Recompute and write MS41 checksums.  256 KB ROM: boot + calibration + program.
    24 KB partial: calibration table only (the only checksums in the partial).

    Full images use the same boot, program and calibration correction policy for
    MS41.0/.1/.2/.3. Pass correct_program=False only to explicitly leave the program
    checksum untouched. Correction never changes the verification switch.

    Returns (corrected_copy, details).  Only checksum storage bytes are written.
    """
    out = bytearray(data)
    size = len(out)
    if size not in (FULL_ROM_SIZE, TUNE_SIZE):
        return out, [f"Checksum correction needs a 256 KB ROM or 24 KB partial "
                     f"(got {size:,} bytes)."]
    details = []
    fixed = 0

    if size == FULL_ROM_SIZE:
        bc = _boot_calc(out); bs = _u16le(out, _BOOT_STORE)
        if bc != bs:
            struct.pack_into("<H", out, _BOOT_STORE, bc); fixed += 1
            details.append(f"Boot-sector corrected: 0x{bs:04X} → 0x{bc:04X}")

    # Calibration table — present in both full ROM and 24 KB partial (magic auto-located).
    cal_entries = _cal_entries(out)
    for store, calc in cal_entries:
        if _u16le(out, store) != calc:
            struct.pack_into("<H", out, store, calc); fixed += 1
            details.append(f"Cal checksum @0x{store:05X} corrected → 0x{calc:04X}")

    if size == FULL_ROM_SIZE and correct_program:
        pc = _prog_calc(out); ps = _u16le(out, _PROG_STORE)
        if pc != ps:
            struct.pack_into("<H", out, _PROG_STORE, pc); fixed += 1
            details.append(f"Program corrected: 0x{ps:04X} → 0x{pc:04X}")

    if not cal_entries:
        details.append("No calibration checksum table could be read.")
    if fixed:
        details.append(f"{fixed} checksum(s) corrected.")
    elif cal_entries:
        details.append("No checksum corrections needed.")
    return out, details


# ─────────────────────────── Enable switch ───────────────────────────────────

def checksum_state(data: bytearray) -> str:
    if len(data) != FULL_ROM_SIZE:
        return "n/a"
    b = data[CHECKSUM_SWITCH_ADDR]
    if b == CK_ENABLED:  return "enabled"
    if b == CK_DISABLED: return "disabled"
    return "unknown"


@register("checksums", "ms41")
class MS41Checksum:
    name = "ms41"
    def __init__(self, *, correct_program: bool = True) -> None:
        self._correct_program = correct_program
    def validate(self, data: bytes) -> tuple[bool, list[str]]:
        return verify_checksum(bytearray(data))
    def update(self, data: bytearray) -> list[str]:
        if len(data) not in (FULL_ROM_SIZE, TUNE_SIZE):
            raise ChecksumError(
                "MS41 checksum correction requires a 24 KB partial or 256 KB full read "
                f"(got {len(data):,} bytes)"
            )
        corrected, details = correct_checksums(data, correct_program=self._correct_program)
        data[:] = corrected          # write in place
        return details

    def report(self, data: bytes) -> ChecksumReport:
        d = bytearray(data)
        if len(d) != FULL_ROM_SIZE:
            # 24 KB cal-only framing: boot/program/verify-switch regions are absent.
            cal_ok, n_ok, n_tot = _cal_verify(d)
            return ChecksumReport(regions=(
                RegionStatus("Boot", "n/a", "not present in 24 KB read"),
                RegionStatus("Program", "n/a", "not present in 24 KB read"),
                RegionStatus("Calibration", "ok" if cal_ok else "mismatch", f"{n_ok}/{n_tot}"),
                RegionStatus("Verify switch", "n/a", "not present in 24 KB read"),
            ))
        bc, bs = _boot_calc(d), _u16le(d, _BOOT_STORE)
        boot = RegionStatus("Boot", "ok" if bc == bs else "mismatch",
                            f"stored 0x{bs:04X} / calc 0x{bc:04X}")
        if not self._correct_program:
            prog = RegionStatus("Program", "n/a", "program correction disabled")
        else:
            prog = _program_region(d)
        cal_ok, n_ok, n_tot = _cal_verify(d)
        cal = RegionStatus("Calibration", "ok" if cal_ok else "mismatch", f"{n_ok}/{n_tot}")
        state = checksum_state(d)                  # "enabled" | "disabled" | "unknown" | "n/a"
        verify = RegionStatus("Verify switch",
                              {"enabled": "on", "disabled": "off"}.get(state, state), "")
        return ChecksumReport(regions=(boot, prog, cal, verify))
