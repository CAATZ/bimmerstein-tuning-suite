"""Shared table-frame title band (spec §5, B1: description rendered at last)."""
from __future__ import annotations
from PySide6.QtWidgets import QWidget, QVBoxLayout, QHBoxLayout, QLabel, QScrollArea, QFrame, QSizePolicy
from PySide6.QtGui import QFont
from PySide6.QtCore import Qt, QSize
from ecueditor.ui.design.theme_manager import current_theme
from ecueditor.ui.design.icons import pixmap
from ecueditor.ui.workspace.status_chips import Chip


class _DescriptionScroll(QScrollArea):
    """Wrap at the viewport width and scroll text that cannot fit vertically."""

    def __init__(self, label: QLabel) -> None:
        super().__init__()
        self._label = label
        self.setFrameShape(QFrame.Shape.NoFrame)
        self.setWidgetResizable(True)
        self.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self.setWidget(label)
        label.setAutoFillBackground(False)
        self.viewport().setAutoFillBackground(False)
        label.setAlignment(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        label.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        self.setMinimumHeight(label.fontMetrics().lineSpacing() + 2)

    def sizeHint(self) -> QSize:
        hint = self._label.sizeHint()
        # Longer descriptions remain readable without displacing the table itself.
        return QSize(hint.width(), min(hint.height(), self._label.fontMetrics().lineSpacing() * 6))

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        self._label.setMinimumHeight(0)
        text_height = self._label.heightForWidth(self.viewport().width())
        self._label.setMinimumHeight(text_height)
        self.setMaximumHeight(min(text_height + 2, self._label.fontMetrics().lineSpacing() * 6))


class FrameHeader(QWidget):
    def __init__(self, tdef, *, warning_style: bool = False, parent=None) -> None:
        super().__init__(parent)
        self.setSizePolicy(QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Maximum)
        t = current_theme()
        self.setObjectName("frameHeader")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        lay = QVBoxLayout(self); lay.setContentsMargins(12, 8, 12, 6); lay.setSpacing(4)
        row = QHBoxLayout(); row.setSpacing(8); lay.addLayout(row)
        self._title = QLabel(tdef.name)
        self._title.setObjectName("frameTitle")
        self._title.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        f = QFont(self.font()); f.setPointSize(15); f.setWeight(QFont.Weight.DemiBold)
        f.setStyleStrategy(
            QFont.StyleStrategy.PreferAntialias
            | QFont.StyleStrategy.NoSubpixelAntialias
        )
        self._title.setFont(f)
        row.addWidget(self._title)
        if tdef.category:
            row.addWidget(Chip(tdef.category.upper(), "neutral"))
        row.addWidget(Chip(tdef.type.upper(), "neutral"))
        address = getattr(tdef, "storage_address", None)
        self._address_text = f"0x{address:04X}" if address is not None else ""
        if self._address_text:
            address_chip = Chip(f"ADDR {self._address_text}", "neutral")
            address_chip.setToolTip("Definition storage address")
            row.addWidget(address_chip)
        level = getattr(tdef, "user_level", 1)
        if level > 1:
            row.addWidget(Chip(f"LVL {level}", "warn" if level >= 4 else "neutral"))
        self._lock = QLabel()
        if getattr(tdef, "locked", False):
            self._lock.setPixmap(pixmap("lock", t.warn, 14))
            self._lock.setToolTip("Locked by the definition — read-only")
            row.addWidget(self._lock)
        row.addStretch(1)
        self._desc = QLabel()
        self._desc.setWordWrap(True)
        text = (tdef.description or "").strip()
        if text and warning_style:
            text = f"⚠ {text}"
            self._desc.setStyleSheet(f"color: {t.warn};")
        else:
            self._desc.setStyleSheet(f"color: {t.text_dim};")
        self._desc.setText(text)
        self._description_scroll = _DescriptionScroll(self._desc)
        lay.addWidget(self._description_scroll)
        self._description_scroll.setVisible(bool(text))

    def title_text(self) -> str: return self._title.text()
    def description_text(self) -> str: return self._desc.text()
    def address_text(self) -> str: return self._address_text
    def has_lock_badge(self) -> bool: return bool(self._lock.pixmap() and not self._lock.pixmap().isNull())
