from __future__ import annotations
from dataclasses import dataclass, replace
from functools import lru_cache
from typing import Literal
from ecueditor.core.scaling.expression import compile_expression
from ecueditor.core.scaling.scale import affine_coefficients
from ecueditor.core.errors import ScalingError

AddressClass = Literal["ADC-CHANNEL", "DA-BUFFER", "EXT-BUS", "SFR", "WORKING-RAM", "OTHER"]

_WIDTH = {"uint8": 1, "int8": 1, "uint16": 2, "int16": 2, "uint32": 4, "int32": 4, "float": 4}

def address_class(addr: int | None) -> AddressClass:
    # Class boundaries and ORDER copied from ms41log.addr_class (DA-BUFFER before EXT-BUS,
    # since 0xDA2A-0xDAA5 sits inside the 0xC000-0xDFFF external-bus window).
    if addr is None:
        return "OTHER"
    if addr < 0x20:
        return "ADC-CHANNEL"
    if 0xDA2A <= addr <= 0xDAA5:
        return "DA-BUFFER"
    if 0xC000 <= addr <= 0xDFFF:
        return "EXT-BUS"
    if 0xFE00 <= addr <= 0xFFFF:
        return "SFR"
    if 0xE000 <= addr <= 0xFDFF:
        return "WORKING-RAM"
    return "OTHER"

@dataclass(frozen=True)
class Conversion:
    units: str
    expr: str
    format: str
    storage_type: str = "uint8"
    endian: str | None = None                 # None => BIG default for logger definitions
    gauge_min: float | None = None
    gauge_max: float | None = None
    gauge_step: float | None = None

    def decode(self, value: int) -> float:
        """value = assembled UNSIGNED register value. Two's-complement for intN, then expr."""
        st = self.storage_type or "uint8"
        x = value
        if st.startswith("int"):
            bits = _WIDTH.get(st, 1) * 8
            if x >= (1 << (bits - 1)):
                x -= (1 << bits)
        return compile_expression(self.expr or "x").evaluate(x)

@lru_cache(maxsize=256)
def conversion_transform(
    source: Conversion | None, target: Conversion | None,
) -> tuple[float, float]:
    """Return factor/offset between engineering values from the same raw channel."""
    if source == target:
        return 1.0, 0.0
    old = source or Conversion("", "x", "0")
    new = target or Conversion("", "x", "0")
    if (old.storage_type, old.endian or "big") != (new.storage_type, new.endian or "big"):
        raise ScalingError("unit conversions use different raw storage formats")
    if old.expr == new.expr:
        return 1.0, 0.0
    # ponytail: affine definition pairs only; non-affine pairs need explicit inverse metadata.
    try:
        old_slope, old_offset = affine_coefficients(old.expr or "x")
        new_slope, new_offset = affine_coefficients(new.expr or "x")
    except ScalingError as exc:
        raise ScalingError("these unit definitions cannot preserve existing data") from exc
    if old_slope == new_slope == 0:
        if old_offset and new_offset:
            return new_offset / old_offset, 0.0
        return 1.0, new_offset - old_offset
    if old_slope == 0 or new_slope == 0:
        raise ScalingError("constant and variable conversions cannot preserve recorded values")
    factor = new_slope / old_slope
    return factor, new_offset - old_offset * factor


@dataclass(frozen=True)
class ChannelAddress:
    address: int | None
    length: int = 1
    bit: int | None = None

@dataclass(frozen=True)
class LoggerChannel:
    id: str
    name: str
    desc: str | None
    group: str | None
    subgroup: str | None
    groupsize: int | None
    ecus: tuple[tuple[tuple[str, ...], tuple[ChannelAddress, ...]], ...]
    conversion: Conversion | None
    conversions: tuple[Conversion, ...] = ()

    def __post_init__(self) -> None:
        if not self.conversions and self.conversion is not None:
            object.__setattr__(self, "conversions", (self.conversion,))

    def resolve(self, ecu_id: str) -> tuple[ChannelAddress, ...] | None:
        for ids, addrs in self.ecus:
            if ecu_id in ids:
                return addrs
        return None

    def with_units(self, units: str | None) -> LoggerChannel:
        """Return this channel with the matching conversion active.

        Logger definitions may offer several engineering-unit conversions for one raw value.
        Unknown/empty unit requests intentionally leave the current conversion unchanged.
        """
        if not units:
            return self
        for conversion in self.conversions:
            if conversion.units == units:
                if conversion is self.conversion:
                    return self
                return replace(self, conversion=conversion)
        return self

    @property
    def is_switch(self) -> bool:
        return self.id.startswith("S")             # MS41 switch-channel convention (S-prefixed ids)

    @property
    def bit(self) -> int | None:
        """Definition bit selector (the MS41 file uses one stable bit per channel)."""
        bits = {address.bit for _ids, addresses in self.ecus for address in addresses
                if address.bit is not None}
        return next(iter(bits)) if len(bits) == 1 else None

    def decode(self, raw_bytes: bytes) -> float:
        conv = self.conversion
        st = (conv.storage_type if conv else "uint8") or "uint8"
        width = _WIDTH.get(st, 1)
        chunk = bytes(raw_bytes[:width]) if len(raw_bytes) >= width else bytes(raw_bytes)
        endian = conv.endian if conv else None
        value = int.from_bytes(chunk, "little" if endian == "little" else "big")
        if self.bit is not None:
            # Return the selected bit directly without evaluating the conversion expression
            # for <address bit="N"> channels.
            return float(1 if value & (1 << self.bit) else 0)
        if conv is None:
            return float(value)
        return conv.decode(value)
