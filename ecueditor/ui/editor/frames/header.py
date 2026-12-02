"""Shared table-frame title band (spec §5, B1: description rendered at last)."""
from __future__ import annotations
from PySide6.QtWidgets import QWidget, QBoxLayout, QVBoxLayout, QHBoxLayout, QLabel, QScrollArea, QFrame, QSizePolicy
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
        self.setSizePolicy(QSizePolicy.Policy.Ignored, QSizePolicy.Policy.Maximum)
        t = current_theme()
        self.setObjectName("frameHeader")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        lay = QVBoxLayout(self); lay.setContentsMargins(12, 8, 12, 6); lay.setSpacing(4)
        self._heading = QBoxLayout(QBoxLayout.Direction.LeftToRight)
        self._heading.setSpacing(8)
        lay.addLayout(self._heading)
        self._title = QLabel(tdef.name)
        self._title.setToolTip(tdef.name)
        self._title.setObjectName("frameTitle")
        self._title.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        f = QFont(self.font()); f.setPointSize(15); f.setWeight(QFont.Weight.DemiBold)
        f.setStyleStrategy(
            QFont.StyleStrategy.PreferAntialias
            | QFont.StyleStrategy.NoSubpixelAntialias
        )
        self._title.setFont(f)
        self._heading.addWidget(self._title)
        self._badge_line = QBoxLayout(QBoxLayout.Direction.LeftToRight)
        self._badge_line.setSpacing(8)
        self._heading.addLayout(self._badge_line)
        self._category = Chip(tdef.category.upper(), "neutral") if tdef.category else None
        if self._category is not None:
            self._category.setToolTip(self._category.text())
            self._badge_line.addWidget(self._category, 0, Qt.AlignmentFlag.AlignLeft)
        row = QHBoxLayout()
        self._badges = row
        row.setSpacing(8)
        self._badge_line.addLayout(row)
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

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        available = max(0, self.contentsRect().width() - 24)
        title = self._title.toolTip()
        metrics = self._title.fontMetrics()
        badge_width = self._natural_badge_width()
        stacked = metrics.horizontalAdvance(title) + 8 + badge_width > available
        self._heading.setDirection(
            QBoxLayout.Direction.TopToBottom if stacked else QBoxLayout.Direction.LeftToRight
        )
        self._badge_line.setDirection(
            QBoxLayout.Direction.TopToBottom if badge_width > available else QBoxLayout.Direction.LeftToRight
        )
        self._title.setText(metrics.elidedText(title, Qt.TextElideMode.ElideRight, available))

    def _natural_badge_width(self) -> int:
        category = self._category.sizeHint().width() + 8 if self._category is not None else 0
        return category + self._badges.sizeHint().width()

    def natural_size_hint(self) -> QSize:
        """Measure the wide header independently of its current window width."""
        title = self._title.fontMetrics()
        badges = self._badges.sizeHint()
        width = title.horizontalAdvance(self._title.toolTip()) + 8 + self._natural_badge_width()
        height = max(title.height(), badges.height())
        if not self._description_scroll.isHidden():
            description = self._description_scroll.sizeHint()
            width = max(width, description.width())
            height += 4 + description.height()
        return QSize(width + 24, height + 14)

    def title_text(self) -> str: return self._title.toolTip()
    def description_text(self) -> str: return self._desc.text()
    def address_text(self) -> str: return self._address_text
    def has_lock_badge(self) -> bool: return bool(self._lock.pixmap() and not self._lock.pixmap().isNull())
