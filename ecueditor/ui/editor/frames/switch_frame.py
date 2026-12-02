"""Switch-table frame: styled preset radios + tolerant hex + save resync (spec §5, B6)."""
from __future__ import annotations
from PySide6.QtCore import Signal, Qt
from PySide6.QtGui import QAction, QKeySequence
from PySide6.QtWidgets import QWidget, QVBoxLayout, QRadioButton, QButtonGroup, QLabel
from ecueditor.ui.design.theme_manager import current_theme
from ecueditor.ui.editor.frames.header import FrameHeader


class SwitchFrame(QWidget):
    grid = None                                   # contract: no grid on switch frames
    edited = Signal()                             # dirty-tracking funnel (grid-None frames)

    def __init__(self, table, parent=None, **_ignored) -> None:
        super().__init__(parent)
        self.setObjectName("tableFrame")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self._table = table
        self.header = FrameHeader(table.definition, warning_style=True)
        self._group = QButtonGroup(self)
        self._buttons: dict[str, QRadioButton] = {}
        lay = QVBoxLayout(self); lay.setContentsMargins(0, 0, 0, 0); lay.setSpacing(0)
        lay.addWidget(self.header)
        body = QVBoxLayout(); body.setContentsMargins(14, 8, 14, 12); body.setSpacing(6)
        dim = current_theme().text_disabled
        for name, data in table.definition.states:
            btn = QRadioButton(f"{name}  ({data})")            # radio text stays UI font
            valid = name in table.presets
            btn.setToolTip(f"Raw bytes: {data}" if valid else "Invalid preset bytes in the definition.")
            btn.setEnabled(valid and not table.definition.locked)
            self._group.addButton(btn); body.addWidget(btn)
            self._buttons[name] = btn
            btn.toggled.connect(lambda on, n=name: self._apply(n) if on else None)
        undo = QAction("Undo All", self)
        undo.setShortcut(QKeySequence("Ctrl+Shift+Z"))
        undo.setShortcutContext(Qt.ShortcutContext.WidgetWithChildrenShortcut)
        undo.triggered.connect(self._undo_all)
        self.addAction(undo)
        hint = QLabel("Undo all switch changes with Ctrl+Shift+Z.")
        hint.setStyleSheet(f"color: {dim};")
        body.addWidget(hint)
        host = QWidget(); host.setLayout(body)
        lay.addWidget(host); lay.addStretch(1)
        self.resync_from_table()

    # --- api -----------------------------------------------------------------
    def buttons(self) -> list[QRadioButton]:
        return list(self._buttons.values())

    def check_state(self, name: str) -> None:
        if not self._buttons[name].isEnabled():
            return
        self._buttons[name].setChecked(True)

    def checked_state_name(self) -> str | None:
        for name, btn in self._buttons.items():
            if btn.isChecked():
                return name
        return None

    def active_state_name(self) -> str | None:
        return self._table.active_state()

    def resync_from_table(self) -> None:
        active = self._table.active_state()
        self._group.setExclusive(False)
        for name, btn in self._buttons.items():
            btn.blockSignals(True)
            btn.setChecked(name == active)
            btn.blockSignals(False)
        self._group.setExclusive(True)

    def _undo_all(self) -> None:
        if self._table.is_changed() and not self._table.definition.locked:
            self._table.undo_all()
            self.resync_from_table()
            self.edited.emit()

    def _apply(self, name: str) -> None:
        if self._table.definition.locked:
            return
        self._table.set_state(name)
        self.edited.emit()                        # notify the shell's dirty tracking


class BitwiseSwitchFrame(QWidget):
    grid = None
    edited = Signal()                             # dirty-tracking funnel (grid-None frames)

    def __init__(self, table, parent=None, **_ignored) -> None:
        super().__init__(parent)
        self.setObjectName("tableFrame")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        from PySide6.QtWidgets import QCheckBox
        self._table = table
        self.header = FrameHeader(table.definition, warning_style=True)
        self._boxes: dict[str, "QCheckBox"] = {}
        lay = QVBoxLayout(self); lay.setContentsMargins(0, 0, 0, 0); lay.setSpacing(0)
        lay.addWidget(self.header)
        body = QVBoxLayout(); body.setContentsMargins(14, 8, 14, 12); body.setSpacing(6)
        for name, position in table.definition.bits:
            box = QCheckBox(f"{name}  (bit {position})")
            box.setChecked(table.bit_value(name))
            box.setEnabled(not table.definition.locked)
            box.toggled.connect(lambda on, n=name: self._set_bit(n, on))
            self._boxes[name] = box; body.addWidget(box)
        host = QWidget(); host.setLayout(body)
        lay.addWidget(host); lay.addStretch(1)

    def _set_bit(self, name: str, on: bool) -> None:
        if self._table.definition.locked:
            return
        self._table.set_bit(name, on)
        self.edited.emit()                        # notify the shell's dirty tracking

    def checkbox(self, name: str):
        return self._boxes[name]

    def resync_from_table(self) -> None:
        for name, box in self._boxes.items():
            box.blockSignals(True)
            box.setChecked(self._table.bit_value(name))
            box.blockSignals(False)
