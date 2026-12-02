from pathlib import Path
from runpy import run_path

from nuitka.plugins.PluginBase import NuitkaPluginBase


format_references = run_path(str(Path(__file__).resolve().parents[1] / "scripts" / "scipy_references.py"))[
    "format_references"
]


class ScipyReferenceTitles(NuitkaPluginBase):
    plugin_name = "scipy-reference-titles"

    def onModuleSourceCode(self, module_name, source_filename, source_code):
        return format_references(str(module_name), source_code)
