# -*- mode: python ; coding: utf-8 -*-
# PyInstaller spec for BimmerStein Tuning Suite. Build: pyinstaller packaging/ecueditor.spec
import os
from pathlib import Path
from runpy import run_path
from PyInstaller.config import CONF
from PyInstaller.utils.hooks import collect_submodules, collect_data_files

ROOT = Path(SPECPATH).parent            # SPECPATH is injected by PyInstaller

# The registries discover these modules at runtime.
hiddenimports = []
for pkg in (
    "ecueditor.core.memory",
    "ecueditor.core.checksum.builtins",
    "ecueditor.core.comms.protocol",
    "ecueditor.core.comms.transport",
    "ecueditor.core.defs.importers",
    "ecueditor.core.logger.analysis.builtins",
    "ecueditor.core.external",
):
    hiddenimports += collect_submodules(pkg)
hiddenimports += [
    "pyqtgraph", "matplotlib.backends.backend_qtagg", "numpy", "serial",
    "scipy.interpolate", "scipy.sparse.linalg", "PySide6.QtSvg",
]   # runtime deps not always auto-found

datas = collect_data_files("ecueditor.core.maf_scaling", includes=["data/*.json"])
datas.append((str(ROOT / "tuning-suite-capabilities.json"), "."))
_res = ROOT / "resources"
if _res.is_dir():
    datas += [(str(p), str(p.parent.relative_to(ROOT))) for p in _res.rglob("*")
              if p.is_file() and "screenshots" not in p.relative_to(_res).parts]
for _legal_name in ("LICENSE", "THIRD_PARTY_NOTICES.md", "RELEASE_NOTES.md"):
    _legal_file = ROOT / _legal_name
    if _legal_file.is_file():
        datas.append((str(_legal_file), "."))
_manual_file = ROOT / "output" / "pdf" / "BimmerStein-Tuning-Suite-User-Manual.pdf"
if _manual_file.is_file():
    datas.append((str(_manual_file), "."))

_dependency_licenses_raw = os.environ.get("ECUEDITOR_DEPENDENCY_LICENSES", "")
if _dependency_licenses_raw:
    _dependency_licenses = Path(_dependency_licenses_raw)
    if not _dependency_licenses.is_dir():
        raise SystemExit(f"Dependency-license directory does not exist: {_dependency_licenses}")
    datas += [
        (str(p), str(Path("DEPENDENCY_LICENSES") / p.relative_to(_dependency_licenses).parent))
        for p in _dependency_licenses.rglob("*") if p.is_file()
    ]

_version_file_raw = os.environ.get("ECUEDITOR_VERSION_FILE", "")
_version_file = Path(_version_file_raw) if _version_file_raw else None
if _version_file is not None and not _version_file.is_file():
    raise SystemExit(f"Windows version-info file does not exist: {_version_file}")
if _version_file is not None:
    _version_info = str(_version_file)
else:
    from ecueditor import __version__ as _app_version
    from scripts.build_release import _windows_version_info

    _version_info = _windows_version_info(_app_version)

# The frozen application loads external plugins beside the executable.
_plugins = ROOT / "plugins"
if _plugins.is_dir():
    datas += [(str(p), "plugins") for p in _plugins.glob("*.py")
              if not p.name.startswith("_")]

a = Analysis(
    [str(ROOT / "ecueditor" / "__main__.py")],
    pathex=[str(ROOT)],
    binaries=[],
    datas=datas,
    hiddenimports=hiddenimports,
    hookspath=[],
    runtime_hooks=[],
    excludes=[
        "tkinter", "PyQt5", "PyQt6", "pytest", "pytestqt", "mypy", "ruff", "IPython",
        "OpenGL", "jupyter_rfb",
    ],
)
references = run_path(str(ROOT / "scripts" / "scipy_references.py"))
code_cache = CONF["code_cache"].get(id(a.pure))
if code_cache is None:
    code_cache = CONF["code_cache"][id(a.pure)] = {}
for module_name, filename, _typecode in a.pure:
    if module_name in references["REFERENCES"]:
        source = Path(filename).read_text(encoding="utf-8")
        formatted = references["format_references"](module_name, source)
        code_cache[module_name] = compile(formatted, filename, "exec", dont_inherit=True, optimize=a.optimize)
pyz = PYZ(a.pure)

# PyInstaller >= 6 defaults to putting all `datas` under dist/ecueditor/_internal/.
# contents_directory="." restores the pre-6 beside-the-EXE layout so user-editable plugins/
# remains next to the launcher EXE, where the frozen executable-relative resolver finds it.
exe = EXE(pyz, a.scripts, [], exclude_binaries=True, name="BimmerStein-Tuning-Suite",
          console=False, debug=False, icon=str(ROOT / "resources" / "icons" / "app.ico"),
          version=_version_info,
          contents_directory=".")
coll = COLLECT(exe, a.binaries, a.zipfiles, a.datas, name="BimmerStein-Tuning-Suite")
