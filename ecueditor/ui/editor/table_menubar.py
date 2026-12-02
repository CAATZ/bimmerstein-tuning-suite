from __future__ import annotations
from typing import Callable
from PySide6.QtWidgets import (
    QWidget,
    QHBoxLayout,
    QToolButton,
    QLabel,
    QMenu,
    QMessageBox,
)
from PySide6.QtGui import QAction, QActionGroup, QKeySequence
from PySide6.QtCore import QEvent, QSize, Qt, Signal, QTimer, QSignalBlocker
from ecueditor.core.errors import ScalingError
from ecueditor.ui.editor import edit_ops, clipboard
from ecueditor.ui.editor.table_grid import TableGridWidget
from ecueditor.ui.design.icons import icon


class TableMenuBar(QWidget):
    """The frame's verb band: a horizontal toolbar of labeled chip buttons (mockup .tf-verbs),
    not a QMenuBar dropdown. Builds the same QActions/wiring/shortcut-scoping as before --
    only the presentation (chips instead of Edit/Compare menus) changed."""

    mapStudioRequested = Signal()
    mafScalingRequested = Signal()
    importTableRequested = Signal()

    def __init__(self, grid: TableGridWidget, parent=None,
                 roms_provider: Callable[[], list] | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("frameVerbs")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self._grid = grid
        self._roms_provider = roms_provider
        # --- actions: same names/shortcuts/wiring as the old QMenuBar build --------------
        self.action_undo_sel = QAction("Undo", self, shortcut=QKeySequence("Ctrl+Z"))
        self.action_redo = QAction("Redo", self, shortcut=QKeySequence("Ctrl+Y"))
        self.action_undo_all = QAction("Undo All", self, shortcut=QKeySequence("Ctrl+Shift+Z"))
        self.action_revert = QAction("Set Revert Point", self)
        self.action_copy_sel = QAction("Copy Sel", self, shortcut=QKeySequence("Ctrl+C"))
        self.action_copy_table = QAction("Copy Table", self, shortcut=QKeySequence("Ctrl+Shift+C"))
        self.action_paste = QAction("Paste", self, shortcut=QKeySequence("Ctrl+V"))
        self.action_interpolate = QAction(
            "Interpolate", self, shortcut=QKeySequence("Shift+I")
        )
        self.action_map_studio = QAction(
            "Map Studio", self, shortcut=QKeySequence("Ctrl+Shift+M")
        )
        self.action_maf_scaling = QAction("MAF Scale", self)
        self.action_import_table = QAction("Import Table…", self)
        self.action_import_table.setToolTip("Preview and import values or axes from a donor BIN")
        self.action_import_table.setIcon(icon("paste"))
        self.action_undo_sel.setToolTip("Undo Last Change (Ctrl+Z)")
        self.action_redo.setToolTip("Redo Last Change (Ctrl+Y)")
        self.action_undo_all.setToolTip("Undo All Changes (Ctrl+Shift+Z)")
        self.action_revert.setToolTip("Set Revert Point")
        self.action_copy_sel.setToolTip("Copy Selection (Ctrl+C)")
        self.action_copy_table.setToolTip("Copy Table (Ctrl+Shift+C)")
        self.action_paste.setToolTip("Paste (Ctrl+V)")
        self.action_interpolate.setToolTip("Interpolate Selection (Shift+I)")
        self.action_map_studio.setToolTip("Open Map Studio (Ctrl+Shift+M)")
        self.action_maf_scaling.setToolTip(
            "Scale a catalog MAF curve into this 256-cell table"
        )
        self.action_undo_sel.setIcon(icon("undo"))
        self.action_redo.setIcon(icon("refresh"))
        self.action_undo_all.setIcon(icon("undo-all"))
        self.action_revert.setIcon(icon("revert-flag"))
        self.action_copy_sel.setIcon(icon("copy"))
        self.action_copy_table.setIcon(icon("table-3d"))
        self.action_paste.setIcon(icon("paste"))
        self.action_interpolate.setIcon(icon("interpolate"))
        self.action_map_studio.setIcon(icon("cube"))
        self.action_maf_scaling.setIcon(icon("logger"))
        table = grid.model().table
        self.action_import_table.setEnabled(
            not table.definition.locked and table.definition.type in {"1D", "2D", "3D"}
        )
        self.action_map_studio.setEnabled(
            len(table.cells) > 1 and table.definition.type not in {"Switch", "Bitwise"}
        )
        from ecueditor.core.maf_eligibility import is_manual_maf_candidate

        self.action_maf_scaling.setEnabled(is_manual_maf_candidate(table))

        self.action_undo_sel.triggered.connect(self._undo_last)
        self.action_redo.triggered.connect(self._redo_last)
        self.action_undo_all.triggered.connect(self._undo_all)
        self.action_revert.triggered.connect(self._set_revert_point)
        self.action_copy_sel.triggered.connect(lambda: clipboard.copy_selection(self._grid.model(), self._sel()))
        self.action_copy_table.triggered.connect(lambda: clipboard.copy_table(self._grid.model()))
        self.action_paste.triggered.connect(self._paste)
        self.action_interpolate.triggered.connect(self._interpolate_selection)
        self.action_map_studio.triggered.connect(self.mapStudioRequested)
        self.action_maf_scaling.triggered.connect(self.mafScalingRequested)
        self.action_import_table.triggered.connect(self.importTableRequested)
        grid.model().historyChanged.connect(self._sync_history_actions)
        self._sync_history_actions(grid.model().can_undo(), grid.model().can_redo())
        for action in (self.action_undo_all, self.action_revert,
                       self.action_paste, self.action_interpolate):
            action.setEnabled(not table.definition.locked)

        self.action_show_changes = QAction("Show Changes", self, checkable=True)
        self.action_compare_to = QAction("Compare To Table…", self)
        self.action_compare_to.setIcon(icon("compare"))
        self.action_percent = QAction("Percent", self, checkable=True)
        self.action_absolute = QAction("Absolute", self, checkable=True)
        self.action_compare_off = QAction("Compare Off", self)
        self._compare_mode_group = QActionGroup(self)
        self._compare_mode_group.setExclusive(True)
        self._compare_mode_group.addAction(self.action_percent)
        self._compare_mode_group.addAction(self.action_absolute)
        self.action_absolute.setChecked(True)     # matches TableGridModel's default compare_mode
        self.action_show_changes.toggled.connect(self._on_show_changes_toggled)
        self.action_compare_to.triggered.connect(self._on_compare_to)
        self.action_percent.triggered.connect(lambda: self._grid.model().set_compare_mode("percent"))
        self.action_absolute.triggered.connect(lambda: self._grid.model().set_compare_mode("absolute"))
        self.action_compare_off.triggered.connect(self._on_compare_off)

        for a in self.actions_list():
            self._grid.addAction(a)          # make shortcuts fire when the grid has focus
            # per-frame duplicate sequences are ambiguous under the default WindowShortcut when 2+ frames are open -- scope each to its focused frame
            a.setShortcutContext(Qt.ShortcutContext.WidgetWithChildrenShortcut)

        # --- render: a horizontal band of labeled chip buttons (mockup .tf-verbs) --------
        lay = QHBoxLayout(self)
        lay.setContentsMargins(10, 6, 10, 6)
        lay.setSpacing(4)
        self._verb_buttons: list[QToolButton] = []
        self._separators: list[QWidget] = []

        def chip(action: QAction, *, text_only: bool = False) -> QToolButton:
            btn = QToolButton(self)
            btn.setDefaultAction(action)
            btn.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly if text_only
                                    else Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
            lay.addWidget(btn)
            if not text_only:
                self._verb_buttons.append(btn)
            return btn

        def sep() -> None:
            s = QWidget(self)
            s.setObjectName("tfSep")
            s.setFixedSize(1, 16)
            lay.addWidget(s, 0, Qt.AlignmentFlag.AlignVCenter)
            self._separators.append(s)

        chip(self.action_undo_sel)
        chip(self.action_redo)
        chip(self.action_undo_all)
        self._revert_button = chip(self.action_revert)
        sep()
        chip(self.action_copy_sel)
        chip(self.action_copy_table)
        chip(self.action_paste)
        sep()
        chip(self.action_interpolate)
        chip(self.action_map_studio)
        chip(self.action_maf_scaling)
        chip(self.action_import_table)
        sep()

        self._edit_btn = QToolButton(self)
        self._edit_btn.setText("Edit ▾")
        self._edit_btn.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        edit_menu = QMenu(self._edit_btn)
        for button in self._verb_buttons:
            edit_menu.addAction(button.defaultAction())
        self._edit_btn.setMenu(edit_menu)
        lay.addWidget(self._edit_btn)

        self._compare_btn = QToolButton(self)
        self._compare_btn.setText("Compare ▾")
        self._compare_btn.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextOnly)
        self._compare_btn.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        compare_menu = QMenu(self._compare_btn)
        for a in (self.action_show_changes, self.action_compare_to, self.action_percent,
                  self.action_absolute, self.action_compare_off):
            compare_menu.addAction(a)
        self._compare_btn.setMenu(compare_menu)
        lay.addWidget(self._compare_btn)

        lay.addStretch(1)
        self._step_label = QLabel(self._step_caption(), self)
        lay.addWidget(self._step_label)
        self._presentation_metrics_timer = QTimer(self)
        self._presentation_metrics_timer.setSingleShot(True)
        self._presentation_metrics_timer.setInterval(0)
        self._presentation_metrics_timer.timeout.connect(self._remeasure_presentation)
        self._remeasure_presentation()

    def _remeasure_presentation(self) -> None:
        lay = self.layout()
        if lay is None:
            return
        initializing = not hasattr(self, "_stable_size_hint")
        self._set_compact_presentation(False)
        lay.invalidate(); lay.activate()
        self._expanded_width_threshold = lay.sizeHint().width()
        self._set_compact_presentation(True)
        lay.invalidate(); lay.activate()
        self._stable_size_hint = QSize(lay.sizeHint())
        if initializing:
            self.resize(self._stable_size_hint)
        self._apply_compact_layout(self.width())
        self.updateGeometry()

    def sizeHint(self) -> QSize:
        return QSize(getattr(self, "_stable_size_hint", super().sizeHint()))

    def minimumSizeHint(self) -> QSize:
        return QSize(self._edit_btn.sizeHint().width() + self._compare_btn.sizeHint().width() + 24,
                     self.sizeHint().height())

    def expanded_width_threshold(self) -> int:
        return self._expanded_width_threshold

    def resizeEvent(self, event) -> None:
        super().resizeEvent(event)
        self._apply_compact_layout(event.size().width())

    def changeEvent(self, event) -> None:
        super().changeEvent(event)
        if event.type() in {
            QEvent.Type.FontChange,
            QEvent.Type.ApplicationFontChange,
            QEvent.Type.StyleChange,
        } and hasattr(self, "_presentation_metrics_timer"):
            self._presentation_metrics_timer.start()

    def _apply_compact_layout(self, width: int) -> None:
        compact = width < self._expanded_width_threshold
        self._set_compact_presentation(compact, overflow=width < self._stable_size_hint.width())

    def _set_compact_presentation(self, compact: bool, *, overflow: bool = False) -> None:
        style = (Qt.ToolButtonStyle.ToolButtonIconOnly if compact
                 else Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        for button in self._verb_buttons:
            button.setToolButtonStyle(style)
            button.setVisible(not overflow)
        for separator in self._separators:
            separator.setVisible(not overflow)
        self._edit_btn.setVisible(overflow)
        self._step_label.setVisible(not compact)

    def _step_caption(self) -> str:
        sc = self._grid.model().table.cells[0].scale
        return f"fine ±{sc.fine_increment:g} · coarse ±{sc.coarse_increment:g}"

    def step_caption_text(self) -> str:
        return self._step_label.text()

    def actions_list(self):
        out = [self.action_undo_sel, self.action_redo, self.action_undo_all,
               self.action_revert, self.action_copy_sel, self.action_copy_table,
               self.action_paste, self.action_interpolate, self.action_map_studio,
               self.action_maf_scaling, self.action_import_table]
        out += [self.action_show_changes, self.action_compare_to, self.action_percent,
                self.action_absolute, self.action_compare_off]
        return out

    def _sel(self):
        return self._grid.selected_indexes()

    def _op(self, fn) -> None:
        fn(self._grid.model(), self._sel())

    def _interpolate_selection(self) -> None:
        try:
            self._op(edit_ops.interpolate_selection)
        except ValueError as exc:
            QMessageBox.information(self, "Interpolate Selection", str(exc))

    def _paste(self) -> None:
        try:
            pasted = clipboard.paste(self._grid.model(), self._sel())
        except (ValueError, OverflowError, ScalingError) as exc:
            QMessageBox.warning(self, "Paste failed", str(exc))
            return
        self._grid.mark_last_paste(pasted)

    def _undo_last(self) -> None:
        if self._grid.model().undo_last():
            self._grid.reconcile_last_paste_after_undo()

    def _redo_last(self) -> None:
        self._grid.model().redo_last()

    def _sync_history_actions(self, can_undo: bool, can_redo: bool) -> None:
        self.action_undo_sel.setEnabled(can_undo)
        self.action_redo.setEnabled(can_redo)

    def _undo_all(self) -> None:
        clipboard.undo_all(self._grid.model())
        self._grid.clear_last_paste()

    def _set_revert_point(self) -> None:
        clipboard.set_revert_point(self._grid.model())
        self._grid.clear_last_paste()

    # --- compare -------------------------------------------------------------
    def _on_show_changes_toggled(self, checked: bool) -> None:
        if checked:
            self._grid.model().set_compare_original()
        else:
            self._grid.model().compare_off()

    def _on_compare_to(self) -> None:
        from ecueditor.ui.editor.table_chooser import TableChooserDialog
        roms = self._roms_provider() if self._roms_provider is not None else []
        dlg = TableChooserDialog(roms, target_name=self._grid.model().table.name,
                                 target_shape=self._grid.model().table.shape(), parent=self)
        if dlg.exec():
            picked = dlg.picked_table()
            if picked is not None:               # OK-with-no-pick is a no-op (callers must null-check)
                with QSignalBlocker(self.action_show_changes):
                    self.action_show_changes.setChecked(False)
                self._grid.model().set_compare_table(picked)

    def _on_compare_off(self) -> None:
        self._grid.model().compare_off()
        self.action_show_changes.setChecked(False)
