from __future__ import annotations

from pathlib import Path

from PySide6.QtWidgets import (
    QDialog, QDialogButtonBox, QFileDialog, QHBoxLayout, QLabel,
    QLineEdit, QMessageBox, QPushButton, QTabWidget, QTextBrowser, QVBoxLayout, QWidget,
)

from ecueditor.ui.design.inputs import ChoiceBox
from ecueditor.core.errors import ECUEditorError, NoMatchingRomError
from ecueditor.core.rom.image import RomImage
from ecueditor.core.rom.table_import import (
    ImportPreview, import_candidates, preview_import, table_view, validated_proposal,
)
from ecueditor.ui.mapstudio.widgets import ArrayTableWidget, TableZoomControls


class TableImportDialog(QDialog):
    """Review donor/current/result using the same grids and undo owner as Map Studio."""

    def __init__(self, document, services, donor_roms, parent=None) -> None:
        super().__init__(parent)
        self.document = document
        self.services = services
        self.preview: ImportPreview | None = None
        self._candidates: list[dict] = []
        target_name = Path(document.rom.path).name if document.rom.path else document.rom.definition.romid.xmlid
        self.setWindowTitle(f'Import into {document.table.name} — {target_name}')
        self.resize(980, 740)
        layout = QVBoxLayout(self)
        note = QLabel('Import one calibration from a separate BIN. Both images must match their active '
                      'definitions. Apply changes the current draft; saving remains separate.')
        note.setWordWrap(True)
        layout.addWidget(note)
        donor_row = QHBoxLayout()
        donor_row.addWidget(QLabel('Donor BIN'))
        self.donor_combo = ChoiceBox()
        self.donor_combo.setSizeAdjustPolicy(ChoiceBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
        self.donor_combo.setMinimumContentsLength(18)
        donor_row.addWidget(self.donor_combo, 1)
        self.browse_button = QPushButton('Open donor BIN…')
        self.browse_button.clicked.connect(self._browse)
        donor_row.addWidget(self.browse_button)
        layout.addLayout(donor_row)
        calibration_row = QHBoxLayout()
        self.search = QLineEdit()
        self.search.setPlaceholderText('Find donor calibration')
        self.search.textChanged.connect(self._filter_candidates)
        self.table_combo = ChoiceBox()
        self.table_combo.setSizeAdjustPolicy(ChoiceBox.SizeAdjustPolicy.AdjustToMinimumContentsLengthWithIcon)
        self.table_combo.setMinimumContentsLength(22)
        self.table_combo.currentIndexChanged.connect(self.refresh_preview)
        calibration_row.addWidget(self.search, 1)
        calibration_row.addWidget(self.table_combo, 2)
        layout.addLayout(calibration_row)
        mode_row = QHBoxLayout()
        self.mode_combo = ChoiceBox()
        self.mode_combo.addItem('Values + axes', 'axes')
        self.mode_combo.addItem('Keep current axes (resample)', 'resample')
        self.mode_combo.currentIndexChanged.connect(self.refresh_preview)
        mode_row.addWidget(self.mode_combo)
        refresh = QPushButton('Refresh preview')
        refresh.clicked.connect(self.refresh_preview)
        mode_row.addWidget(refresh)
        mode_row.addStretch()
        layout.addLayout(mode_row)
        self.views = QTabWidget()
        self.source_table, self.current_table, self.result_table = (
            self._preview_page(label) for label in ('Donor', 'Current', 'Result')
        )
        layout.addWidget(self.views, 1)
        self.report = QTextBrowser()
        self.report.setMaximumHeight(170)
        self.report.setMinimumHeight(90)
        layout.addWidget(self.report)
        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Apply | QDialogButtonBox.StandardButton.Cancel)
        self.apply_button = buttons.button(QDialogButtonBox.StandardButton.Apply)
        self.apply_button.setText('Apply import')
        self.apply_button.clicked.connect(self._apply)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)
        self.donor_combo.currentIndexChanged.connect(self._donor_changed)
        for rom in donor_roms:
            if rom is not document.rom:
                self.donor_combo.addItem(Path(rom.path).name if rom.path else rom.definition.romid.xmlid, rom)
        self._donor_changed()

    def _preview_page(self, name):
        page = QWidget()
        layout = QVBoxLayout(page)
        table = ArrayTableWidget(colormap=getattr(self.services.settings, 'colormap', 'rainbow'))
        if self.services.settings is not None:
            settings = self.services.settings
            table.configure_display(
                font_size=settings.font_size,
                density=settings.table_density,
                color_cells=settings.color_cells,
            )
        zoom = TableZoomControls(table)
        controls = QHBoxLayout()
        controls.addStretch()
        controls.addWidget(zoom)
        layout.addLayout(controls)
        layout.addWidget(table, 1)
        self.views.addTab(page, name)
        return table

    def _browse(self) -> None:
        path, _ = QFileDialog.getOpenFileName(self, 'Open Donor BIN', '', 'BIN images (*.bin);;All files (*)')
        if not path:
            return
        try:
            try:
                donor = RomImage.open(path, self.services.library, settings=self.services.settings)
            except NoMatchingRomError as exc:
                if not exc.choices:
                    raise
                from ecueditor.ui.dialogs.force_load_dialog import ForceLoadDialog
                chooser = ForceLoadDialog(exc.choices, self, multiple_matches=True)
                if not chooser.exec() or not chooser.selected_xmlid():
                    return
                donor = RomImage.open(path, self.services.library, settings=self.services.settings,
                                      selected_xmlid=chooser.selected_xmlid())
        except (OSError, ValueError, ECUEditorError) as exc:
            QMessageBox.warning(self, 'Donor BIN Unavailable', str(exc))
            return
        self.donor_combo.addItem(Path(path).name, donor)
        self.donor_combo.setCurrentIndex(self.donor_combo.count() - 1)

    def _donor_changed(self, *_args) -> None:
        donor = self.donor_combo.currentData()
        self._candidates = [] if donor is None else import_candidates(self.document.rom, self.document.table, donor)
        self._filter_candidates()

    def _filter_candidates(self, *_args) -> None:
        prior = self.table_combo.currentData()
        self.table_combo.blockSignals(True)
        self.table_combo.clear()
        query = self.search.text().strip().casefold()
        for candidate in self._candidates:
            if query and query not in f"{candidate['name']} {candidate['category']}".casefold():
                continue
            label = f"{candidate['name']} [{candidate['section']}] · {candidate['size_x']}×{candidate['size_y']}"
            if not candidate['compatible']:
                label += ' — incompatible'
            self.table_combo.addItem(label, candidate)
        if prior:
            for index in range(self.table_combo.count()):
                if self.table_combo.itemData(index) == prior:
                    self.table_combo.setCurrentIndex(index)
                    break
        self.table_combo.blockSignals(False)
        self.refresh_preview()

    def refresh_preview(self, *_args) -> None:
        self.preview = None
        self.apply_button.setEnabled(False)
        current = table_view(self.document.table)
        self._show_table(self.current_table, self.document.table, current['values'], current['axes'])
        donor, selected = self.donor_combo.currentData(), self.table_combo.currentData()
        if donor is None or selected is None:
            self.report.setPlainText('Choose a donor BIN and calibration to generate a preview.')
            self.source_table.setRowCount(0)
            self.result_table.setRowCount(0)
            return
        try:
            source = donor.table(selected['name'], section=selected['section'])
            source_view = table_view(source)
            self._show_table(self.source_table, source, source_view['values'], source_view['axes'])
            self.preview = preview_import(self.document.rom, self.document.table, donor, source,
                                          mode=self.mode_combo.currentData())
            report = self.preview.report
            if report['values']:
                self._show_table(self.result_table, self.document.table, report['values'], report['axes'])
            else:
                self.result_table.setRowCount(0)
            lines = [f"{report['changed_cells']} changed cells ({report['changed_axis_cells']} axis cells); "
                     f"{report['quantized_cells']} values rounded to destination storage.",
                     f"Repeated final rows: {report['padded_rows']}; columns: {report['padded_columns']}."]
            if report['error']:
                lines.append(f"Cannot apply: {report['error']}")
            for alias in report['shared_tables']:
                lines.append(f"Shared storage: {alias['name']} [{alias['section']}] — {', '.join(alias['roles'])}")
            lines.extend(report['warnings'])
            self.report.setPlainText('\n\n'.join(lines))
            self.apply_button.setEnabled(report['can_apply'] and report['changed_cells'] > 0)
        except (ValueError, ECUEditorError) as exc:
            self.report.setPlainText(str(exc))

    @staticmethod
    def _show_table(widget, table, values, axes) -> None:
        if any(axis is None for axis in axes.values()):
            coordinates = table_view(table)['axes']
            axes = {role: coordinates[role] if axis is None else axis for role, axis in axes.items()}
        widget.set_axis_formatters(
            table.x_axis.cells[0].scale.format_value if table.x_axis is not None else None,
            table.y_axis.cells[0].scale.format_value if table.y_axis is not None else None,
        )
        widget.set_values(values, **axes, decimals=table.cells[0].scale.decimals())
        for role in ('x', 'y'):
            definition = getattr(table.definition, f'{role}_axis')
            if definition is not None and definition.static_values:
                labels = [str(value) for value in definition.static_values]
                if role == 'x':
                    widget.setHorizontalHeaderLabels(labels)
                else:
                    widget.setVerticalHeaderLabels(labels)

    def _apply(self) -> None:
        if self.preview is None:
            return
        try:
            proposal = validated_proposal(self.preview, self.document.rom, self.document.table)
            if self.preview.report['warnings'] or self.preview.report['shared_tables']:
                answer = QMessageBox.question(
                    self, 'Apply Table Import?', self.report.toPlainText()
                    + '\n\nApply these reviewed values and shared-storage changes as one undoable edit?',
                    QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No,
                    QMessageBox.StandardButton.No,
                )
                if answer != QMessageBox.StandardButton.Yes:
                    return
                proposal = validated_proposal(self.preview, self.document.rom, self.document.table)
            self.document.grid.model().apply_quantized(proposal)
        except (ValueError, ECUEditorError) as exc:
            QMessageBox.warning(self, 'Import Not Applied', str(exc))
            return
        self.accept()
