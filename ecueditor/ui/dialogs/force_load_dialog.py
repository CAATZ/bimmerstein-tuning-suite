from __future__ import annotations
from PySide6.QtWidgets import (QDialog, QVBoxLayout, QLabel, QListWidget,
                               QListWidgetItem, QDialogButtonBox)

class ForceLoadDialog(QDialog):
    def __init__(self, xmlids, parent=None, *, multiple_matches=False) -> None:
        super().__init__(parent)
        self.setWindowTitle("Choose definition" if multiple_matches else "No matching definition")
        lay = QVBoxLayout(self)
        prompt = ("Several XDFs match this BIN. Choose the one for your calibration."
                  if multiple_matches else "Choose the ECU definition for this BIN.")
        lay.addWidget(QLabel(prompt))
        self.list = QListWidget(); lay.addWidget(self.list)
        for xmlid in xmlids:
            self.list.addItem(QListWidgetItem(xmlid))
        bb = QDialogButtonBox(
            QDialogButtonBox.StandardButton.Ok | QDialogButtonBox.StandardButton.Cancel
        )
        confirm = bb.button(QDialogButtonBox.StandardButton.Ok)
        confirm.setText("Load as selected definition")
        confirm.setEnabled(False)
        self.list.itemSelectionChanged.connect(lambda: confirm.setEnabled(bool(self.list.selectedItems())))
        bb.accepted.connect(self.accept); bb.rejected.connect(self.reject)
        lay.addWidget(bb)

    def selected_xmlid(self) -> str | None:
        selected = self.list.selectedItems()
        return selected[0].text() if selected else None
