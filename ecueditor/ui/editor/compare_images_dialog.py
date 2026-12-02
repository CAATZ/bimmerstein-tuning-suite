from __future__ import annotations
from pathlib import Path
from PySide6.QtWidgets import (QDialog, QVBoxLayout, QHBoxLayout, QPushButton,
                               QListWidget, QListWidgetItem, QLabel)
from PySide6.QtCore import Qt
from PySide6.QtGui import QColor
from ecueditor.ui.design.inputs import ChoiceBox
from ecueditor.ui.design.theme_manager import current_theme
from ecueditor.core.rom.compare import compare_images


class CompareImagesDialog(QDialog):
    def __init__(self, roms, parent=None) -> None:
        super().__init__(parent)
        self.setWindowTitle("Compare Images")
        self._roms = list(roms)
        lay = QVBoxLayout(self)
        row = QHBoxLayout()
        self.combo_left = ChoiceBox(); self.combo_right = ChoiceBox()
        names = [Path(r.path).name if r.path else r.definition.romid.xmlid for r in self._roms]
        for rom in self._roms:
            label = Path(rom.path).name if rom.path else rom.definition.romid.xmlid
            for combo in (self.combo_left, self.combo_right):
                combo.addItem(str(rom.path) if rom.path and names.count(label) > 1 else label)
                combo.setItemData(combo.count() - 1, str(rom.path or label), Qt.ItemDataRole.ToolTipRole)
                combo.setSizeAdjustPolicy(ChoiceBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
                combo.setMinimumContentsLength(14)
        if len(self._roms) > 1:
            self.combo_right.setCurrentIndex(1)
        row.addWidget(self.combo_left); row.addWidget(QLabel("vs")); row.addWidget(self.combo_right)
        self.btn_compare = QPushButton("Compare"); row.addWidget(self.btn_compare)
        lay.addLayout(row)
        self.result_list = QListWidget(); lay.addWidget(self.result_list)
        self.summary_label = QLabel(""); lay.addWidget(self.summary_label)
        self.btn_compare.clicked.connect(self.run_compare)
        for combo in (self.combo_left, self.combo_right):
            combo.currentIndexChanged.connect(self._clear_result)

    def _clear_result(self) -> None:
        self.result_list.clear()
        self.summary_label.clear()

    def run_compare(self) -> None:
        self.result_list.clear()
        a = self._roms[self.combo_left.currentIndex()]
        b = self._roms[self.combo_right.currentIndex()]
        cmp = compare_images(a, b)
        for name in cmp.equal:
            self._add(f"= {name}", QColor(current_theme().ok))
        for name in cmp.different:
            self._add(f"≠ {name}", QColor(current_theme().danger))
        for name in cmp.missing:
            self._add(f"? {name} (missing in right)", QColor(current_theme().text))
        self.summary_label.setText(
            f"{len(cmp.equal)} equal, {len(cmp.different)} different, {len(cmp.missing)} missing")

    def _add(self, text: str, color: QColor) -> None:
        item = QListWidgetItem(text); item.setForeground(color); self.result_list.addItem(item)
