"""Checksums stored in Siemens MS42 and MS43 full and calibration images."""
from __future__ import annotations

from collections.abc import Callable, Iterable, Iterator
import struct

from ecueditor.core.checksum.base import ChecksumReport, RegionStatus
from ecueditor.core.checksum.crc import crc16
from ecueditor.core.errors import ChecksumError
from ecueditor.core.plugins.registry import register

_FULL = 0x80000
_Image = bytes | bytearray
_Slot = tuple[int, bytes]


def detect_family(data: _Image) -> str | None:
    full = len(data) == _FULL
    matches = []
    for family, size, hw, prefix in (("ms42", 0x8000, 0x50048, b"111011"),
                                     ("ms43", 0x10000, 0x6FFCC, b"111430")):
        at = hw if full else 0x20
        if (full or len(data) == size) and data[at:at + 6] == prefix:
            matches.append(family)
    return matches[0] if len(matches) == 1 else None


def _span(data: _Image, start: int, stop: int) -> memoryview:
    if not 0 <= start <= stop <= len(data):
        raise ChecksumError("Checksum descriptor points outside the image or has a reversed range.")
    return memoryview(data)[start:stop]


def _uint(data: _Image, offset: int, width: int) -> int:
    return int.from_bytes(_span(data, offset, offset + width), "little")


def _covered(data: _Image, start: int, stop: int, store: int, width: int) -> memoryview:
    if start < stop and start < store + width and stop > store:
        raise ChecksumError("Checksum range includes its own stored value.")
    return _span(data, start, stop)


def _crc_slot(data: _Image, store: int, seed: int, ranges: Iterable[tuple[int, int]]) -> _Slot:
    total = 0
    for start, end in ranges:
        if end < start:
            raise ChecksumError("Checksum descriptor has a reversed range.")
        span = _covered(data, start, end + 1, store, 2)
        total += len(span)
        if total > len(data):
            raise ChecksumError("Combined checksum ranges exceed the image size.")
        seed = crc16(span, seed)
    return store, seed.to_bytes(2, "little")


class _MS42MS43Checksum:
    name: str
    cal_base: int
    cal_size: int

    def _address(self, address: int, partial: bool) -> int:
        if self.name == "ms43" and 0x90000 <= address < 0xF0000:
            address -= 0x80000
        if partial:
            if not self.cal_base <= address < self.cal_base + self.cal_size:
                raise ChecksumError("Checksum range points outside the calibration.")
            address -= self.cal_base
        return address

    def _descriptor(self, data: _Image, calibration: bool) -> _Slot:
        partial = len(data) != _FULL
        if partial:
            store, seed_at = (0x3FE0 if self.name == "ms43" else 0x7EE0), 12
        elif self.name == "ms42":
            pointer = 0x502F2 if calibration else 0x502CE
            store = _uint(data, pointer, 4) & 0xFFFFFF
            seed_at = _uint(data, pointer + 4, 4)
        else:
            store = 0x73FE0 if calibration else 0x6FDE0
            seed_at = self._address(_uint(data, 0x6ED5A if calibration else 0x6ED42, 4), False)

        if calibration:
            base = 0 if partial else self.cal_base
            if not base <= store <= base + self.cal_size - 2:
                raise ChecksumError("Calibration checksum storage is outside the calibration.")
        elif self.name == "ms42" and not (0x11000 <= store <= 0x3FFFE or 0x5002C <= store <= 0x7FFFE):
            raise ChecksumError("Program checksum storage is outside the program.")

        count = _uint(data, store + 2, 2)
        if not count:
            raise ChecksumError("Checksum descriptor has no ranges.")
        table = _span(data, store + 4, store + 4 + 8 * count)
        ranges = ((self._address(start, partial), self._address(end, partial))
                  for start, end in struct.iter_unpack("<II", table))
        return _crc_slot(data, store, _uint(data, seed_at, 2), ranges)

    def _group(self, data: _Image, calibration: bool) -> Iterator[tuple[str, Callable[[], _Slot]]]:
        label = "Calibration" if calibration else "Program"
        yield label, lambda: self._descriptor(data, calibration)

    def _slots(self, data: _Image) -> Iterator[tuple[str, Callable[[], _Slot]]]:
        if len(data) == _FULL:
            yield "Boot", lambda: _crc_slot(data, 0x3C24, _uint(data, 0x3FE6, 2),
                                            [(_uint(data, 0x3C28, 4), _uint(data, 0x3C2C, 4))])
            yield from self._group(data, False)
        yield from self._group(data, True)

    def report(self, data: _Image) -> ChecksumReport:
        if detect_family(data) != self.name:
            return ChecksumReport((RegionStatus("Image", "unavailable",
                                  f"Image size or hardware ID does not match {self.name.upper()}."),))
        regions = []
        for name, calculate in self._slots(data):
            try:
                store, expected = calculate()
                stored = data[store:store + len(expected)]
                status = "ok" if stored == expected else "mismatch"
                detail = f"stored {stored[::-1].hex().upper()} / calculated {expected[::-1].hex().upper()}"
            except ChecksumError as exc:
                status, detail = "unavailable", str(exc)
            regions.append(RegionStatus(name, status, detail))
        return ChecksumReport(tuple(regions))

    def validate(self, data: _Image) -> tuple[bool, list[str]]:
        report = self.report(data)
        return report.ok, [f"{r.name}: {r.status} ({r.detail})" for r in report.regions]

    def update(self, data: bytearray) -> list[str]:
        if detect_family(data) != self.name:
            raise ChecksumError(f"Image size or hardware ID does not match {self.name.upper()}.")
        out = bytearray(data)
        changes = []
        for name, calculate in self._slots(out):
            store, expected = calculate()
            if out[store:store + len(expected)] != expected:
                out[store:store + len(expected)] = expected
                changes.append(f"{name} checksum corrected.")
        if changes:
            if not self.report(out).ok:
                raise ChecksumError("Checksum descriptors do not produce a consistent image.")
            data[:] = out
        return changes or ["Checksums are valid."]


@register("checksums", "ms42")
class MS42Checksum(_MS42MS43Checksum):
    name = "ms42"
    cal_base = 0x48000
    cal_size = 0x8000


@register("checksums", "ms43")
class MS43Checksum(_MS42MS43Checksum):
    name = "ms43"
    cal_base = 0x70000
    cal_size = 0x10000

    def __init__(self) -> None:
        self._reference: bytes | None = None

    def _reference_for(self, data: _Image, full: bytes | None) -> bytes:
        if full is None:
            raise ChecksumError("Select a matching MS43 full BIN for the calibration monitor checksum.")
        if len(full) != _FULL or detect_family(full) != self.name:
            raise ChecksumError("The calibration monitor requires a 512 KiB MS43 full BIN.")
        software = data[8:14]
        if not all(0x21 <= c <= 0x7E for c in software) or full[0x6FFBA:0x6FFC0] != software:
            raise ChecksumError("The full BIN software ID does not match this calibration.")
        return full

    def needs_reference(self, data: _Image) -> bool:
        if len(data) != self.cal_size or detect_family(data) != self.name:
            return False
        try:
            self._reference_for(data, self._reference)
        except ChecksumError:
            return True
        return False

    def set_reference(self, data: _Image, full: bytes) -> None:
        if len(data) != self.cal_size or detect_family(data) != self.name:
            raise ChecksumError("A monitor reference applies only to a 64 KiB MS43 calibration.")
        self._monitor(data, calibration=True, reference=full)
        self._reference = bytes(full)

    def _monitor(self, data: _Image, calibration: bool, reference: bytes | None) -> _Slot:
        partial = len(data) != _FULL
        program = self._reference_for(data, reference) if partial else data
        if calibration:
            store, seed_at, ranges_at = (0x2FFC if partial else 0x72FFC), 0x6FDB8, 0x6FDCE
        else:
            store, seed_at, ranges_at = 0x6FDAE, 0x6FDB2, 0x6FDBE
        value = _uint(program, seed_at, 4)
        for start, stop in struct.iter_unpack("<II", _span(program, ranges_at, ranges_at + 16)):
            if (start | stop) & 1 or stop < start:
                raise ChecksumError("Monitor checksum descriptor has an invalid word range.")
            first = self._address(start, partial)
            last = first if stop == start else self._address(stop - 1, partial) + 1
            words = _covered(data, first, last, store, 4)
            value += sum(word for (word,) in struct.iter_unpack("<H", words))
        return store, (value & 0xFFFFFFFF).to_bytes(4, "little")

    def _group(self, data: _Image, calibration: bool) -> Iterator[tuple[str, Callable[[], _Slot]]]:
        # Each CRC may cover its corresponding monitor's stored value.
        label = "Calibration monitor" if calibration else "Program monitor"
        yield label, lambda: self._monitor(data, calibration, self._reference)
        yield from super()._group(data, calibration)
