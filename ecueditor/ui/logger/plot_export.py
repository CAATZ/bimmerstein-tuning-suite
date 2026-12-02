"""File export options for logger charts."""
from pathlib import Path

from PySide6.QtCore import QBuffer, QIODevice, QMimeData, QRectF, QSize
from PySide6.QtGui import QPainter
from PySide6.QtSvg import QSvgGenerator
from PySide6.QtWidgets import QApplication
from pyqtgraph import GraphicsView, PlotItem
from pyqtgraph.GraphicsScene.exportDialog import ExportDialog
from pyqtgraph.exporters import CSVExporter, Exporter, MatplotlibExporter, SVGExporter


class PlotSvgExporter(SVGExporter):
    def export(self, fileName=None, toBytes=False, copy=False):
        if fileName is None and not (toBytes or copy):
            return self.fileSaveDialog(filter="Scalable Vector Graphics (*.svg)")

        size = QSize(max(1, round(self.params["width"])), max(1, round(self.params["height"])))
        target = QRectF(0, 0, size.width(), size.height())
        buffer = QBuffer()
        buffer.open(QIODevice.OpenModeFlag.WriteOnly)
        svg = QSvgGenerator(QSvgGenerator.SvgVersion.Svg11)
        svg.setOutputDevice(buffer)
        svg.setSize(size)
        svg.setViewBox(target)
        painter = QPainter(svg)
        try:
            painter.fillRect(target, self.params["background"])
            self.setExportMode(True, {"antialias": True, "painter": painter})
            self.render(painter, target, self.getSourceRect())
        finally:
            self.setExportMode(False)
            painter.end()
        data = bytes(buffer.data())
        if self.params["scaling stroke"]:
            data = data.replace(b' vector-effect="non-scaling-stroke"', b"")
        if toBytes:
            return data
        if copy:
            mime = QMimeData()
            mime.setData("image/svg+xml", data)
            QApplication.clipboard().setMimeData(mime)
        else:
            Path(fileName).write_bytes(data)


def register_plot_svg_exporter() -> None:
    if SVGExporter in Exporter.Exporters:
        Exporter.Exporters[Exporter.Exporters.index(SVGExporter)] = PlotSvgExporter


class PlotExportDialog(ExportDialog):
    def updateFormatList(self):
        super().updateFormatList()
        if isinstance(self.ui.itemTree.currentItem().gitem, PlotItem):
            return
        formats = self.ui.formatList
        for row in reversed(range(formats.count())):
            if formats.item(row).expClass in (CSVExporter, MatplotlibExporter):
                formats.takeItem(row)

    def exportClicked(self):
        if not isinstance(self.currentExporter, MatplotlibExporter):
            return super().exportClicked()
        plot = self.currentExporter.item
        curves = plot.curves
        # The exporter scales both arrays immediately; channels awaiting a sample return None.
        plot.curves = [curve for curve in curves if curve.getData()[0] is not None]
        try:
            super().exportClicked()
        finally:
            plot.curves = curves


def configure_plot_dialogs(window) -> None:
    for view in window.findChildren(GraphicsView):
        scene = view.scene()
        action = scene.contextMenu[0]
        action.triggered.disconnect(scene.showExportDialog)

        def show_export(_checked=False, scene=scene):
            if scene.exportDialog is None:
                scene.exportDialog = PlotExportDialog(scene)
                scene.destroyed.connect(scene.exportDialog.deleteLater)
            scene.showExportDialog()

        action.triggered.connect(show_export)
