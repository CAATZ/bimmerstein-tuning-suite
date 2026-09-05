"""Exact raster reuse for unchanged plot axes during navigation and selection."""
from typing import Any

import numpy as np


class TextLayoutCache:
    """Reuse Agg 3.11 glyph layouts for one gesture, retaining native rasterization."""

    def __init__(self, renderer) -> None:
        import matplotlib as mpl
        from matplotlib.backends.backend_agg import RendererAgg
        from matplotlib.ft2font import FT2Font

        self._renderer: Any = None
        self._draw: Any = None
        self._layouts: dict[Any, tuple] = {}
        # The private glyph-layout API was introduced in 3.11. Other versions/backends
        # retain their normal renderer until their layout contract has been verified.
        if (mpl.__version__.split(".")[:2] != ["3", "11"]
                or type(renderer) is not RendererAgg
                or not callable(getattr(FT2Font, "_layout", None))
                or not all(callable(getattr(renderer, name, None)) for name in
                           ("_prepare_font", "_draw_text_glyphs_and_boxes"))
                or getattr(renderer.draw_text, "__func__", None) is not RendererAgg.draw_text):
            return
        self._renderer = renderer
        self._draw = renderer.draw_text
        self._renderer.draw_text = self.draw_text

    def draw_text(self, gc, x, y, s, prop, angle, ismath=False, mtext=None):
        if ismath:
            return self._draw(gc, x, y, s, prop, angle, ismath, mtext)
        import matplotlib as mpl
        from matplotlib.backends.backend_agg import _fontManager, get_hinting_flag

        renderer = self._renderer
        flags = get_hinting_flag()
        features = mtext.get_fontfeatures() if mtext is not None else None
        language = mtext.get_language() if mtext is not None else None
        font_config = (
            tuple(tuple(mpl.rcParams[f"font.{family}"]) for family in
                  ("serif", "sans-serif", "cursive", "fantasy", "monospace")),
            mpl.rcParams["text.kerning_factor"], mpl.rcParams["font.enable_last_resort"],
            id(_fontManager), id(_fontManager.ttflist), len(_fontManager.ttflist),
            _fontManager.defaultFamily["ttf"],
        )
        key = (s, prop.copy(), renderer.dpi, flags, features, language, font_config)
        if key not in self._layouts:
            font = renderer._prepare_font(prop)
            items = font._layout(s, flags=flags, features=features, language=language)
            size = prop.get_size_in_points()
            self._layouts[key] = tuple(
                (item.ft_object, size, item.glyph_index, 0, 1, item.x, item.y)
                for item in items
            )
        # This native helper resets each shared font's size/transform and applies the
        # current position, angle, color, clipping and antialiasing for every glyph.
        renderer._draw_text_glyphs_and_boxes(gc, x, y, angle, self._layouts[key], [])

    def close(self) -> None:
        if self._renderer is not None:
            self._renderer.draw_text = self._draw
        self._layouts.clear()
        self._renderer = None
        self._draw = None


class StaticAxesCache:
    """Cache static axes until the gesture ends or the scene is rebuilt."""

    def __init__(self, axes, *, install: bool = True, whole_figure: bool = False) -> None:
        self.axes = axes
        self._draw = axes.draw
        self._cache: Any = None
        self._installed = install
        self._whole_figure = whole_figure
        if install:
            axes.draw = self.draw

    def draw(self, renderer) -> None:
        if not all(hasattr(renderer, name) for name in
                   ("buffer_rgba", "copy_from_bbox", "restore_region")):
            self._draw(renderer)
            return
        pixels = np.asarray(renderer.buffer_rgba())
        key = (pixels.shape, renderer.dpi, self.axes.get_position().bounds)
        if self._cache is not None:
            previous_key, bounds, before, after = self._cache
            x0, y0, x1, y1 = bounds
            if key == previous_key and np.array_equal(before, pixels[y0:y1, x0:x1]):
                renderer.restore_region(after)
                return

        from matplotlib.transforms import Bbox

        bbox = self.axes.figure.bbox if self._whole_figure else self.axes.get_tightbbox(renderer)
        if bbox is None:
            self._draw(renderer)
            return
        bbox = bbox.padded(4)
        height, width = pixels.shape[:2]
        x0, x1 = max(0, int(np.floor(bbox.x0))), min(width, int(np.ceil(bbox.x1)))
        y0 = max(0, height - int(np.ceil(bbox.y1)))
        y1 = min(height, height - int(np.floor(bbox.y0)))
        if x1 <= x0 or y1 <= y0:
            self._draw(renderer)
            return
        before = pixels[y0:y1, x0:x1].copy()
        self._draw(renderer)
        after = renderer.copy_from_bbox(Bbox.from_extents(x0, height - y1, x1, height - y0))
        self._cache = (key, (x0, y0, x1, y1), before, after)

    def invalidate(self) -> None:
        self._cache = None

    def close(self) -> None:
        if self._installed:
            self.axes.draw = self._draw
        self.invalidate()


class SelectionAxesCache:
    """Reuse an unchanged 3D scene for one queued selection frame at a time."""

    def __init__(self, canvas, axes) -> None:
        self.canvas = canvas
        self.axes = axes
        self._draw = axes.draw
        # 3D tick/label bounds are updated by draw itself; the previous tightbbox
        # can omit labels after a camera change. Preserve the complete figure.
        self._static = StaticAxesCache(axes, install=False, whole_figure=True)
        self._key: Any = None
        self._marker: Any = None

    def invalidate(self) -> None:
        if self.axes.draw == self._draw_selection:
            self.axes.draw = self._draw
        self._static.invalidate()
        self._key = None
        self._marker = None

    def request_draw(self, marker) -> None:
        # The selected point must retain its native place after the other 3D
        # artists and before later figure axes (including an overlapping colorbar).
        artists = [artist for artist in self.axes._children if artist.get_visible()]
        if (self.axes.computed_zorder or marker not in artists
                or sorted(artists, key=lambda artist: artist.zorder)[-1] is not marker):
            self.invalidate()
            self.canvas.draw_idle()
            return
        self._marker = marker
        self.axes.draw = self._draw_selection
        self.canvas.draw_idle()

    def _draw_selection(self, renderer) -> None:
        marker = self._marker
        try:
            key = (
                self.axes.get_proj().tobytes(), self.axes.get_position().bounds,
                self.axes.figure.bbox.bounds, renderer.dpi,
            )
            if key != self._key:
                self._static.invalidate()
            visible = marker.get_visible()
            marker.set_visible(False)
            try:
                self._static.draw(renderer)
            finally:
                marker.set_visible(visible)
            if visible:
                marker.do_3d_projection()
                marker.draw(renderer)
            self._key = key
        finally:
            self.axes.draw = self._draw
