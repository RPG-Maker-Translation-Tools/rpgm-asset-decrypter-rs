"""Validate the single CI wheel before publishing it as a build artifact."""

import sys

try:
    import tomllib
except ModuleNotFoundError:  # Python 3.10 wheel runners
    import tomli as tomllib
from email.parser import BytesParser
from pathlib import Path
from zipfile import ZipFile


wheel, = map(Path, sys.argv[1:])
version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
prefix = f"rpgmasd-{version}-cp310-abi3-"
assert wheel.name.startswith(prefix), wheel
platform = wheel.stem[len(prefix):]
if sys.platform == "win32":
    assert platform == "win_amd64", platform
else:
    assert platform in {"manylinux_2_28_x86_64", "musllinux_1_2_x86_64"}, platform
with ZipFile(wheel) as archive:
    files = archive.namelist()
    assert "rpgmasd/py.typed" in files
    assert "rpgmasd/__init__.pyi" in files
    assert any(name.endswith("/LICENSE.txt") for name in files)
    metadata = BytesParser().parsebytes(archive.read(f"rpgmasd-{version}.dist-info/METADATA"))
    assert metadata["Version"] == version
    assert metadata["Requires-Python"] == ">=3.10"
    assert "Requires-Dist" not in metadata
