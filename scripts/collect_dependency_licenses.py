from __future__ import annotations

import argparse
from importlib import metadata
from pathlib import Path
import re
import shutil
import ssl
import sys
from packaging.requirements import Requirement
from packaging.utils import canonicalize_name


ROOT = Path(__file__).resolve().parents[1]
RUNTIME_DISTRIBUTIONS = (
    "matplotlib",
    "numpy",
    "pyqtgraph",
    "pyserial",
    "PySide6",
    "scipy",
)
NUITKA_BUILD_DISTRIBUTIONS = (
    "Nuitka",
    "ordered-set",
    "zstandard",
)
_PYSIDE_DISTRIBUTIONS = {"pyside6", "pyside6-addons", "pyside6-essentials", "shiboken6",
                         "pyside6-pdf", "pyside6-webengine"}
_LICENSE_NAMES = ("license", "copying", "notice", "authors", "copyright")

_PYSERIAL_BSD = """pySerial
Copyright (C) 2001-2020 Chris Liechti <cliechti@gmx.net>

Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions
   and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of
   conditions and the following disclaimer in the documentation and/or other materials provided
   with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse
   or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER
IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF
THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
"""

_ORDERED_SET_MIT = """Copyright (c) 2012-2022 Elia Robyn Lake

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES
OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
"""


def _safe_name(value: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "-", value).strip("-")


def build_distributions(backends: tuple[str, ...]) -> list[metadata.Distribution]:
    """Resolve active requirements in the interpreter that will freeze the application."""
    roots = list(RUNTIME_DISTRIBUTIONS)
    try:
        metadata.version("ftd2xx")
    except metadata.PackageNotFoundError:
        pass
    else:
        roots.append("ftd2xx")
    if "pyinstaller" in backends:
        roots.append("PyInstaller")
    if "nuitka" in backends:
        roots.extend(NUITKA_BUILD_DISTRIBUTIONS)
    pending = [Requirement(name) for name in roots]
    found: dict[str, metadata.Distribution] = {}
    visited: set[tuple[str, frozenset[str]]] = set()
    while pending:
        requirement = pending.pop()
        name = canonicalize_name(requirement.name)
        key = (name, frozenset(requirement.extras))
        if key in visited:
            continue
        visited.add(key)
        dist = metadata.distribution(name)
        found[name] = dist
        for dep in map(Requirement, dist.requires or ()):
            if dep.marker is None or any(dep.marker.evaluate({"extra": extra})
                                         for extra in ("", *requirement.extras)):
                pending.append(dep)
    return [found[name] for name in sorted(found)]


def _declared_license(dist: metadata.Distribution) -> str:
    value = (
        dist.metadata.get("License-Expression")
        or dist.metadata.get("License")
        or "See included license files"
    ).strip()
    if "\n" not in value:
        return value
    for line in value.splitlines():
        normalized = line.strip()
        if normalized and any(character.isalnum() for character in normalized):
            return normalized[:200]
    return "See included license files"


def _license_files(dist: metadata.Distribution) -> list[tuple[Path, Path]]:
    found: list[tuple[Path, Path]] = []
    for relative in dist.files or ():
        parts = tuple(part.lower() for part in Path(str(relative)).parts)
        name = parts[-1] if parts else ""
        in_license_dir = any(p.endswith(".dist-info") and parts[i+1:i+2] == ("licenses",)
                             for i, p in enumerate(parts))
        if not in_license_dir and not name.startswith(_LICENSE_NAMES):
            continue
        path = Path(str(relative))
        source = Path(dist.locate_file(relative)).resolve()
        if path.anchor or ".." in path.parts or not source.is_relative_to(
            Path(dist.locate_file("")).resolve()
        ):
            raise ValueError(f"License file is outside the package directory: {relative}")
        if source.is_file():
            found.append((source, path))
    return found


def _copy_distribution_licenses(
    dist: metadata.Distribution, output: Path, project_license: Path
) -> list[str]:
    package_name = dist.metadata.get("Name") or "unknown"
    package_dir = output / f"{_safe_name(package_name)}-{_safe_name(dist.version)}"
    package_dir.mkdir(parents=True, exist_ok=True)
    copied: list[str] = []

    if (canonicalize_name(package_name) in _PYSIDE_DISTRIBUTIONS
            and re.search(r"\bGPL-2\.0-(only|or-later)\b", _declared_license(dist))):
        target = package_dir / "GPL-2.0.txt"
        shutil.copy2(project_license, target)
        copied.append(target.relative_to(output).as_posix())
    for source, relative in _license_files(dist):
        # The parent already identifies the wheel. Keep nested license names within Windows path limits.
        if relative.parts[0].lower().endswith(".dist-info"):
            relative = Path("wheel", *relative.parts[1:])
        target = package_dir / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)
        copied.append(target.relative_to(output).as_posix())

    if package_name.lower() == "pyserial" and not copied:
        target = package_dir / "BSD-3-Clause.txt"
        target.write_text(_PYSERIAL_BSD, encoding="utf-8")
        copied.append(target.relative_to(output).as_posix())

    if package_name.lower() == "ordered-set" and not copied:
        target = package_dir / "MIT-LICENSE.txt"
        target.write_text(_ORDERED_SET_MIT, encoding="utf-8")
        copied.append(target.relative_to(output).as_posix())

    if not copied:
        license_text = dist.metadata.get("License") or ""
        if len(license_text) < 80:
            raise RuntimeError(f"No complete license text found for {package_name} {dist.version}")
        target = package_dir / "LICENSE-from-package-metadata.txt"
        target.write_text(license_text + "\n", encoding="utf-8")
        copied.append(target.relative_to(output).as_posix())

    return copied


def collect_dependency_licenses(
    output: Path,
    *,
    root: Path = ROOT,
    backends: tuple[str, ...] = ("pyinstaller",),
) -> Path:
    output = output.resolve()
    if output.exists() and any(output.iterdir()):
        raise FileExistsError(f"Dependency-license output is not empty: {output}")
    output.mkdir(parents=True, exist_ok=True)

    project_license = root / "LICENSE"
    if not project_license.is_file():
        raise FileNotFoundError(project_license)

    index: list[str] = [
        "BimmerStein Tuning Suite bundled dependency license inventory",
        "",
        "This inventory is generated from the exact Python environment used for the Windows build.",
        "The original license files below are copied without modification.",
        "",
    ]

    python_license = Path(sys.base_prefix) / "LICENSE.txt"
    if not python_license.is_file():
        raise FileNotFoundError(f"Python license was not found: {python_license}")
    python_target = output / f"Python-{sys.version_info.major}.{sys.version_info.minor}.{sys.version_info.micro}"
    python_target.mkdir()
    shutil.copy2(python_license, python_target / "LICENSE.txt")
    index.extend((
        f"Python {sys.version.split()[0]}",
        "  License files: " + (python_target / "LICENSE.txt").relative_to(output).as_posix(),
        "",
    ))

    for dist in build_distributions(backends):
        copied = _copy_distribution_licenses(dist, output, project_license)
        index.extend((
            f"{dist.metadata['Name']} {dist.version}",
            f"  Declared license: {_declared_license(dist)}",
            *(f"  License file: {path}" for path in copied),
            "",
        ))

    packaging_dist = metadata.distribution("packaging")
    apache_source = next(
        (source for source, relative in _license_files(packaging_dist)
         if relative.name.upper() == "LICENSE.APACHE"),
        None,
    )
    if apache_source is None:
        raise RuntimeError("Apache-2.0 text required for bundled OpenSSL was not found")
    openssl_version = ssl.OPENSSL_VERSION.replace("OpenSSL ", "", 1).split()[0]
    openssl_dir = output / f"OpenSSL-{_safe_name(openssl_version)}"
    openssl_dir.mkdir()
    shutil.copy2(apache_source, openssl_dir / "Apache-2.0.txt")
    index.extend((
        f"OpenSSL {openssl_version}",
        "  Declared license: Apache-2.0",
        "  License file: " + (openssl_dir / "Apache-2.0.txt").relative_to(output).as_posix(),
        "",
        "Microsoft Visual C++ Runtime",
        "  Microsoft redistributable runtime files are included by the Python and Qt distributions.",
        "",
    ))

    (output / "INDEX.txt").write_text("\n".join(index).rstrip() + "\n", encoding="utf-8")
    return output


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Collect licenses for the frozen BimmerStein Tuning Suite build"
    )
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--backend",
        action="append",
        choices=("pyinstaller", "nuitka"),
        dest="backends",
    )
    args = parser.parse_args(argv)
    collect_dependency_licenses(
        args.output,
        backends=tuple(args.backends or ("pyinstaller",)),
    )
    print(args.output.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
