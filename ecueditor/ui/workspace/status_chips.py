"""Status-bar chips."""
from __future__ import annotations
import re

from PySide6.QtCore import QSize, Qt
from PySide6.QtWidgets import QLabel, QWidget, QHBoxLayout


class Chip(QLabel):
    def __init__(self, text: str = "", kind: str = "neutral", parent=None) -> None:
        super().__init__(text, parent)
        self.setProperty("chipKind", kind)

    def set_kind(self, kind: str) -> None:
        self.setProperty("chipKind", kind)
        style = self.style()
        style.unpolish(self); style.polish(self)          # re-evaluate the attribute selector


class DefinitionChip(Chip):
    """Give checksum results priority while keeping the complete definition name accessible."""

    def set_definition(self, name: str) -> None:
        self.setToolTip(name)
        self.setAccessibleName(name)
        self._fit_text()
        self.updateGeometry()

    def sizeHint(self) -> QSize:
        hint = super().sizeHint()
        margins = self.contentsMargins()
        hint.setWidth(margins.left() + margins.right() + self.fontMetrics().horizontalAdvance(self.toolTip()) + 1)
        return hint

    def minimumSizeHint(self) -> QSize:
        hint = self.sizeHint()
        hint.setWidth(self.contentsMargins().left() + self.contentsMargins().right()
                      + self.fontMetrics().horizontalAdvance("…"))
        return hint

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        self._fit_text()

    def _fit_text(self) -> None:
        width = self.contentsRect().width()
        name = self.toolTip()
        metrics = self.fontMetrics()
        self.setText(name if metrics.horizontalAdvance(name) <= width else
                     metrics.elidedText(name, Qt.TextElideMode.ElideMiddle, width))


def _chip_for_region(r) -> Chip:
    name = {"Calibration": "Cal", "Calibration monitor": "Cal monitor"}.get(r.name, r.name)
    if r.name == "Calibration" and re.fullmatch(r"[0-9]+/[0-9]+", r.detail):
        name = f"{name} {r.detail}"
    if r.name == "Verify switch":
        text = {"on": "Verify ON", "off": "Verify OFF"}.get(r.status, "Verify unknown")
        kind = {"on": "ok", "off": "warn"}.get(r.status, "neutral")
    elif r.status == "ok":
        text = f"{name} ✓"
        kind = "ok"
    elif r.status == "mismatch":
        text = f"{name} ✗"
        kind = "danger"
    elif r.status == "unavailable":
        text = f"{name} unavailable"
        kind = "warn"
    else:  # n/a
        text = f"{name} n/a"
        kind = "neutral"
    chip = Chip(text, kind)
    chip.setToolTip(r.detail)
    return chip


class ChecksumChips(QWidget):
    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self._lay = QHBoxLayout(self)
        self._lay.setContentsMargins(0, 0, 0, 0); self._lay.setSpacing(4)

    def set_report(self, report, *, empty_text: str = "No ROM") -> None:
        while self._lay.count():
            item = self._lay.takeAt(0)
            w = item.widget() if item is not None else None
            if w is not None:
                w.deleteLater()
        if report is None:
            self._lay.addWidget(Chip(empty_text, "neutral"))
            return
        for region in report.regions:
            self._lay.addWidget(_chip_for_region(region))

    def chip_texts(self) -> list[str]:
        out: list[str] = []
        for i in range(self._lay.count()):
            item = self._lay.itemAt(i)
            w = item.widget() if item is not None else None
            if isinstance(w, QLabel):          # all chips are QLabel (Chip); narrows for .text()
                out.append(w.text())
        return out
