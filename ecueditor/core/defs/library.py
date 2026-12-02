from __future__ import annotations
from collections import Counter, defaultdict
from dataclasses import dataclass, replace
import logging
from pathlib import Path
from typing import Sequence
from ecueditor.core.defs.parser import DefinitionDocument
from ecueditor.core.defs.model import RomId, RomDefinition
from ecueditor.core.defs.importers.xdf import XdfDocument
from ecueditor.core.defs.importers.base import DefinitionImporter
from ecueditor.core.memory import image_size_compatible, model_for_match, probe_offset
from ecueditor.core.memory.base import MemoryModel
from ecueditor.core.memory.linear_offset import LinearOffsetMemoryModel
from ecueditor.core.plugins.registry import IMPORTERS
from ecueditor.core.defs.validation import validate_table
from ecueditor.core.errors import DefinitionError, NoMatchingRomError

_log = logging.getLogger(__name__)


@dataclass(frozen=True)
class DocumentStatus:
    path: Path
    ok: bool
    error: str = ""
    rom_count: int = 0
    warnings: tuple[str, ...] = ()


@dataclass(frozen=True)
class ResolvedDefinitionSection:
    key: str
    label: str
    definition: RomDefinition
    memory_model: MemoryModel


@dataclass(frozen=True)
class _LinearFraming:
    partial_size: int
    full_size: int
    offset: int
    partial_memmodel: str | None
    full_memmodel: str | None
    support: int


def _format_image_size(size: int) -> str:
    if size % (1024 * 1024) == 0:
        return f"{size // (1024 * 1024)} MB"
    if size % 1024 == 0:
        return f"{size // 1024} KB"
    return f"{size:,} bytes"


def _preflight_document(doc: DefinitionDocument) -> None:
    seen: set[RomId] = set()
    for rid in doc.rom_ids:
        if not rid.xmlid or rid in seen:
            continue
        seen.add(rid)
        definition = doc.resolve_match(rid)
        if rid.filesize is not None and rid.filesize <= 0:
            raise DefinitionError("ROM image size must be positive")
        for table in definition.tables.values():
            context = f"ROM {rid.xmlid!r} table {table.name!r}"
            validate_table(table, rid.filesize, context)


class DefinitionLibrary:
    def __init__(self, paths: Sequence[str | Path], *, strict: bool = False) -> None:
        self._paths = [Path(p) for p in paths]
        self._docs: list[DefinitionDocument] = []
        self._statuses: list[DocumentStatus] = []
        self._linear_framing_cache: dict[DefinitionDocument, tuple[_LinearFraming, ...]] = {}
        for p in self._paths:
            try:
                doc = self._importer_for(p).import_document(p)
                if not isinstance(doc, DefinitionDocument):
                    raise TypeError(
                        "definition importer must return a DefinitionDocument, "
                        f"not {type(doc).__name__}"
                    )
                if not isinstance(doc, XdfDocument):  # XDF preflights each item before accepting it.
                    _preflight_document(doc)
                rom_count = len(doc.rom_ids)
            except (Exception, SystemExit) as exc:  # any plugin import failure is a per-path fact
                if strict:
                    raise DefinitionError(str(exc)) from exc
                self._statuses.append(DocumentStatus(path=p, ok=False, error=str(exc)))
                continue
            self._docs.append(doc)
            self._statuses.append(DocumentStatus(path=p, ok=True, rom_count=rom_count, warnings=doc.warnings))

        xdf_paths: dict[str, set[Path]] = defaultdict(set)
        for doc in self._docs:
            if isinstance(doc, XdfDocument):
                xdf_paths[doc.path.name.casefold()].add(doc.path.resolve())
        for doc in self._docs:
            if isinstance(doc, XdfDocument) and len(xdf_paths[doc.path.name.casefold()]) > 1:
                rid = replace(doc.definition.romid, xmlid=str(doc.path.resolve()))
                doc.definition = replace(doc.definition, romid=rid)

    def document_statuses(self) -> list[DocumentStatus]:
        return list(self._statuses)

    def rom_ids(self) -> list[RomId]:
        return [rid for doc in self._docs for rid in doc.rom_ids]

    def xmlids(self) -> list[str]:
        return sorted({rid.xmlid for rid in self.rom_ids() if rid.xmlid})

    def _importer_for(self, path: Path) -> DefinitionImporter:
        for key in IMPORTERS.keys():
            try:
                imp = IMPORTERS.get(key)()
                if imp.can_import(path):
                    return imp
            except (Exception, SystemExit) as exc:
                _log.warning(
                    "definition importer %r failed to probe %s: %s",
                    key,
                    path,
                    exc,
                    exc_info=exc,
                )
        raise DefinitionError(f"no importer can load {path}")

    def match(self, image: bytes) -> tuple[DefinitionDocument, RomId, MemoryModel] | None:
        matches = self.matches(image)
        self._check_xdf_choice(matches)
        return matches[0] if matches else None

    @staticmethod
    def _check_xdf_choice(matches: list[tuple[DefinitionDocument, RomId, MemoryModel]]) -> None:
        if matches and isinstance(matches[0][0], XdfDocument):
            choices = tuple(dict.fromkeys(rid.xmlid for doc, rid, _ in matches if isinstance(doc, XdfDocument)))
            if len(choices) > 1:
                raise NoMatchingRomError("Several XDFs match this BIN. Choose the definition for your calibration.", choices)

    def matches(self, image: bytes) -> list[tuple[DefinitionDocument, RomId, MemoryModel]]:
        out: list[tuple[DefinitionDocument, RomId, MemoryModel]] = []
        for doc in self._docs:                       # priority = list order
            out.extend((doc, rid, model) for rid, model in doc.find_matches(image))
        return out

    def _linear_framings(self, doc: DefinitionDocument) -> tuple[_LinearFraming, ...]:
        """Infer only strongly corroborated linear partial-to-full address mappings.

        Duplicate XML IDs at two declared sizes establish candidate framings. Same-name,
        concrete tables then have to overwhelmingly prove one in-bounds address delta. Evidence
        is pooled by size/memory-model pair so a well-described ROM can prove the framing used by
        a sparse sibling ROM from the same definition document.
        """
        cached = self._linear_framing_cache.get(doc)
        if cached is not None:
            return cached

        grouped: dict[str, list[RomId]] = defaultdict(list)
        for rid in doc.rom_ids:
            if rid.xmlid and rid.filesize is not None and rid.internal_id_string:
                grouped[rid.xmlid.casefold()].append(rid)

        evidence: dict[
            tuple[int, int, str | None, str | None], Counter[int]
        ] = defaultdict(Counter)
        for variants in grouped.values():
            for partial in variants:
                for full in variants:
                    if partial.filesize is None or full.filesize is None:
                        continue
                    if partial.filesize >= full.filesize:
                        continue
                    if partial.internal_id_string != full.internal_id_string:
                        continue
                    partial_def = doc.resolve_match(partial)
                    full_def = doc.resolve_match(full)
                    key = (
                        partial.filesize,
                        full.filesize,
                        partial.memmodel,
                        full.memmodel,
                    )
                    for name in partial_def.tables.keys() & full_def.tables.keys():
                        partial_address = partial_def.tables[name].storage_address
                        full_address = full_def.tables[name].storage_address
                        if partial_address is None or full_address is None:
                            continue
                        delta = full_address - partial_address
                        if delta <= 0 or delta + partial.filesize > full.filesize:
                            continue
                        evidence[key][delta] += 1

        relationships: list[_LinearFraming] = []
        for key, counts in evidence.items():
            ranked = counts.most_common(2)
            if not ranked:
                continue
            offset, support = ranked[0]
            total = sum(counts.values())
            # Sparse/conflicting documents stay in the safe single-section path.
            if support < 3 or support * 5 < total * 4:
                continue
            if len(ranked) > 1 and ranked[1][1] == support:
                continue
            partial_size, full_size, partial_memmodel, full_memmodel = key
            relationships.append(_LinearFraming(
                partial_size=partial_size,
                full_size=full_size,
                offset=offset,
                partial_memmodel=partial_memmodel,
                full_memmodel=full_memmodel,
                support=support,
            ))

        result = tuple(sorted(
            relationships,
            key=lambda item: (-item.support, item.partial_size, item.full_size, item.offset),
        ))
        self._linear_framing_cache[doc] = result
        return result

    def _linear_framing_for(
        self, doc: DefinitionDocument, rid: RomId,
    ) -> _LinearFraming | None:
        for framing in self._linear_framings(doc):
            if (
                rid.filesize == framing.partial_size
                and rid.memmodel == framing.partial_memmodel
            ) or (
                rid.filesize == framing.full_size
                and rid.memmodel == framing.full_memmodel
            ):
                return framing
        return None

    @staticmethod
    def _paired_variant(
        doc: DefinitionDocument,
        rid: RomId,
        *,
        filesize: int,
        memmodel: str | None,
    ) -> RomId | None:
        return next((
            candidate
            for candidate in doc.rom_ids
            if candidate.xmlid.casefold() == rid.xmlid.casefold()
            and candidate.internal_id_string == rid.internal_id_string
            and candidate.filesize == filesize
            and candidate.memmodel == memmodel
        ), None)

    def resolve_sections(self, image: bytes, *, selected_xmlid: str | None = None) -> list[ResolvedDefinitionSection]:
        """Resolve the best match for each address framing present in one image."""
        matches = self.matches(image)
        if selected_xmlid is not None:
            matches = [match for match in matches if match[1].xmlid == selected_xmlid]
        self._check_xdf_choice(matches)
        if not matches:
            return []

        def section_key(rid: RomId) -> str:
            if not rid.is_ms41:
                return "rom"
            if rid.filesize == 0x6000:
                return "partial"
            if rid.filesize == 0x40000 and len(image) == 0x40000:
                return "full"
            return "rom"

        first_doc, first_rid, first_model = matches[0]
        first_key = section_key(first_rid)
        chosen: list[tuple[DefinitionDocument, RomId, MemoryModel, str]]
        if first_key in {"partial", "full"}:
            selected: dict[str, tuple[DefinitionDocument, RomId, MemoryModel]] = {}
            for match in matches:
                key = section_key(match[1])
                if key in {"partial", "full"}:
                    selected.setdefault(key, match)
            chosen = [
                (*selected[key], key)
                for key in ("partial", "full")
                if key in selected
            ]
        else:
            framing = self._linear_framing_for(first_doc, first_rid)
            if framing is None:
                chosen = [(first_doc, first_rid, first_model, "rom")]
            elif first_rid.filesize == framing.partial_size:
                chosen = [(first_doc, first_rid, first_model, "partial")]
            else:
                partial = self._paired_variant(
                    first_doc,
                    first_rid,
                    filesize=framing.partial_size,
                    memmodel=framing.partial_memmodel,
                )
                chosen = []
                if partial is not None:
                    partial_model: MemoryModel = LinearOffsetMemoryModel(framing.offset)
                    chosen.append((
                        first_doc,
                        partial,
                        partial_model,
                        "partial",
                    ))
                chosen.append((first_doc, first_rid, first_model, "full"))

        return [
            ResolvedDefinitionSection(
                key=key,
                label=(
                    "ROM tables"
                    if key == "rom"
                    else f"{key.title()} BIN ({_format_image_size(rid.filesize or len(image))})"
                ),
                definition=doc.resolve_match(rid),
                memory_model=model,
            )
            for doc, rid, model, key in chosen
        ]

    def resolve_for(self, image: bytes) -> RomDefinition | None:
        m = self.match(image)
        if m is None:
            return None
        doc, rid, _ = m
        return doc.resolve_match(rid)

    def force_load(self, image: bytes, xmlid: str) -> tuple[RomDefinition, MemoryModel]:
        size = len(image)
        key = xmlid.casefold()
        found = False
        for doc in self._docs:
            variants = [rid for rid in doc.rom_ids if rid.xmlid.casefold() == key]
            for rid in sorted(variants, key=lambda rid: rid.filesize != size):
                found = True
                if image_size_compatible(rid, size):
                    if rid.requires_identity_on_force and not rid.matches(image, probe=probe_offset(rid, size)):
                        raise DefinitionError(f"BIN hardware or software identity does not match {xmlid!r}")
                    definition = doc.resolve_match(rid)
                    if isinstance(doc, XdfDocument) and rid.filesize is None:
                        for table in definition.tables.values():
                            validate_table(table, size, table.name)
                    return definition, model_for_match(rid, size)
        if found:
            raise DefinitionError(f"incompatible ROM image size {size:,} bytes for definition {xmlid!r}")
        raise DefinitionError(f"no definition with xmlid {xmlid!r} in library")
