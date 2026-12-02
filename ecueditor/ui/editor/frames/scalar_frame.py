"""Dedicated 1D-scalar frame (spec §5, B5): big value + steppers over hidden-grid plumbing."""
from __future__ import annotations
from PySide6.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QLabel, QPushButton,
                               QLineEdit, QBoxLayout, QGridLayout, QScrollArea, QFrame,
                               QSizePolicy)
from PySide6.QtCore import Qt, QEvent, QSize
from ecueditor.ui.design.fonts import numeric_font
from ecueditor.ui.design.theme_manager import current_theme
from ecueditor.ui.editor import edit_ops
from ecueditor.ui.editor.table_model import TableGridModel
from ecueditor.ui.editor.table_grid import TableGridWidget
from ecueditor.ui.editor.table_menubar import TableMenuBar
from ecueditor.ui.editor.frames.header import FrameHeader


class _ScalarScroll(QScrollArea):
    def sizeHint(self) -> QSize:
        widget = self.widget()
        return widget.sizeHint() if widget is not None else super().sizeHint()


class ScalarFrame(QWidget):
    def __init__(self, table, parent=None, roms_provider=None) -> None:
        super().__init__(parent)
        self.setObjectName("tableFrame")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self._table = table
        self.header = FrameHeader(table.definition)
        model = TableGridModel(table)
        self.grid = TableGridWidget(model)
        self.grid.setVisible(False)                       # plumbing only
        self.grid.selectionModel().setCurrentIndex(
            model.index(0, 0), self.grid.selectionModel().SelectionFlag.SelectCurrent)
        self.menubar = TableMenuBar(self.grid, parent=self, roms_provider=roms_provider)
        self.menubar.hide()

        self._value = QLabel(); self._value.setFont(numeric_font(26))
        self._unit = QLabel(table.cells[0].scale.units)
        self._unit.setStyleSheet(f"color: {current_theme().text_dim};")
        self._edit = QLineEdit(); self._edit.setFont(numeric_font(26))
        self._edit.setVisible(False)
        self._edit.setEnabled(not table.definition.locked)
        self._edit.editingFinished.connect(self.commit_pending_edit)
        self._edit.installEventFilter(self)
        self._value.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self._value.setAccessibleName("Edit scalar value")

        scale = table.cells[0].scale
        fine, coarse_inc = scale.fine_increment, scale.coarse_increment
        row = QHBoxLayout(); row.setContentsMargins(0, 0, 0, 0); row.setSpacing(8)
        row.addWidget(self._value); row.addWidget(self._edit)
        row.addWidget(self._unit, 0, Qt.AlignmentFlag.AlignBottom)
        row.addStretch(1)
        self._value_host = QWidget(); self._value_host.setLayout(row)
        self._buttons_host = QWidget()
        self._buttons_layout = QGridLayout(self._buttons_host)
        self._buttons_layout.setContentsMargins(0, 0, 0, 0)
        self._buttons_layout.setSpacing(8)
        self._buttons: list[QPushButton] = []
        # spec §5: the actual fine/coarse step VALUES are displayed on the steppers
        for label, coarse, sign in ((f"− {coarse_inc:g}", True, -1), (f"− {fine:g}", False, -1),
                                    (f"+ {fine:g}", False, +1), (f"+ {coarse_inc:g}", True, +1)):
            btn = QPushButton(label)
            btn.setEnabled(not table.definition.locked)
            btn.clicked.connect(lambda _c=False, c=coarse, s=sign: self.bump(coarse=c, sign=s))
            self._buttons_layout.addWidget(btn, 0, len(self._buttons))
            self._buttons.append(btn)

        self._body_layout = QBoxLayout(QBoxLayout.Direction.LeftToRight)
        self._body_layout.setContentsMargins(14, 10, 14, 12)
        self._body_layout.setSpacing(8)
        self._body_layout.addWidget(self._value_host)
        self._body_layout.addWidget(self._buttons_host)
        self._body_layout.setAlignment(Qt.AlignmentFlag.AlignTop)
        host = QWidget(); host.setLayout(self._body_layout)
        self._scroll = _ScalarScroll()
        self._scroll.setFrameShape(QFrame.Shape.NoFrame)
        self._scroll.setWidgetResizable(True)
        self._scroll.setWidget(host)
        host.setAutoFillBackground(False)
        self._scroll.viewport().setAutoFillBackground(False)
        self._scroll.setMinimumHeight(48)
        self._scroll.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Minimum)

        lay = QVBoxLayout(self); lay.setContentsMargins(0, 0, 0, 0); lay.setSpacing(0)
        lay.addWidget(self.header)
        lay.addWidget(self._scroll)
        lay.addWidget(self.grid)                          # hidden, but must be parented
        lay.addStretch(1)

        model.dataChanged.connect(lambda *_a: self._sync())
        model.modelReset.connect(self._sync)
        self._value.installEventFilter(self)
        self._sync()

    # --- behavior ---------------------------------------------------------------
    def sizeHint(self) -> QSize:
        # Report the natural one-row size, not the current responsive arrangement:
        # workspace content fitting must not undo a user's narrow-window resize.
        header = self.header.natural_size_hint()
        value = self._value_host.sizeHint()
        buttons = [button.sizeHint() for button in self._buttons]
        return QSize(
            max(header.width(), value.width() + sum(size.width() for size in buttons) + 60),
            header.height() + max(value.height(), max(size.height() for size in buttons)) + 22,
        )

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        self._reflow_controls()

    def _reflow_controls(self) -> None:
        available = self.width() - 28
        buttons_width = sum(button.sizeHint().width() for button in self._buttons) + 24
        stacked = available < self._value_host.minimumSizeHint().width() + buttons_width + 8
        self._body_layout.setDirection(
            QBoxLayout.Direction.TopToBottom if stacked else QBoxLayout.Direction.LeftToRight
        )
        columns = 2 if available < buttons_width else 4
        for index, button in enumerate(self._buttons):
            self._buttons_layout.addWidget(button, index // columns, index % columns)
        self._scroll.setMinimumHeight(min(
            self._scroll.sizeHint().height(),
            max(48, self.height() - self.header.minimumSizeHint().height()),
        ))

    def bump(self, *, coarse: bool, sign: int) -> None:
        model = self.grid.model()
        idx = [model.index(0, 0)]
        fn = {(False, +1): edit_ops.increment_fine, (False, -1): edit_ops.decrement_fine,
              (True, +1): edit_ops.increment_coarse, (True, -1): edit_ops.decrement_coarse}[
                  (coarse, sign)]
        fn(model, idx)

    def eventFilter(self, obj, event):
        if event.type() == QEvent.Type.KeyPress:
            if obj is self._edit and event.key() == Qt.Key.Key_Escape:
                self._edit.setText(self._value.text())
                self._finish_edit()
                self._value.setFocus()
                return True
            if obj is self._value and event.key() in (Qt.Key.Key_F2, Qt.Key.Key_Return, Qt.Key.Key_Space):
                self._begin_edit()
                return True
        if obj is self._value and event.type() == QEvent.Type.MouseButtonDblClick:
            self._begin_edit()
            return True
        return super().eventFilter(obj, event)

    def _begin_edit(self) -> None:
        if self._table.definition.locked:
            return
        self._edit.setText(self._value.text())
        self._value.setVisible(False); self._edit.setVisible(True)
        self._edit.setFocus(); self._edit.selectAll()

    def _finish_edit(self) -> None:
        self._edit.hide()
        self._value.show()

    def commit_pending_edit(self) -> bool:
        if self._edit.isHidden():
            return True
        model = self.grid.model()
        if not model.setData(model.index(0, 0), self._edit.text(), Qt.ItemDataRole.EditRole):
            from PySide6.QtWidgets import QToolTip
            QToolTip.showText(self._edit.mapToGlobal(self._edit.rect().bottomLeft()),
                              "Enter a valid value or press Escape to cancel.", self._edit)
            return False
        self._finish_edit()
        return True

    def _sync(self) -> None:
        model = self.grid.model()
        self._value.setText(model.data(model.index(0, 0)))
        self._unit.setText(model.current_scale.units)
        self._value.setMinimumWidth(self._value.sizeHint().width())
        self._edit.setMinimumWidth(self._value.sizeHint().width() + 16)
        self._reflow_controls()

    def value_text(self) -> str: return self._value.text()
    def unit_text(self) -> str: return self._unit.text()
