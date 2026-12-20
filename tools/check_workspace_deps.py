#!/usr/bin/env python3
"""Memastikan setiap dependensi crate memakai `workspace = true` (SPEC-001, Req 2.4).

Pemakaian: check_workspace_deps.py <folder backend>
Keluar dengan kode 1 bila ada crate yang mendeklarasikan versi sendiri.
"""
import sys
import tomllib
from pathlib import Path

DEP_TABLES = ("dependencies", "dev-dependencies", "build-dependencies")


def dependency_tables(manifest: dict):
    """Menghasilkan (lokasi, tabel) untuk tabel dependensi biasa dan per-target."""
    for name in DEP_TABLES:
        if name in manifest:
            yield name, manifest[name]
    for target, body in manifest.get("target", {}).items():
        for name in DEP_TABLES:
            if name in body:
                yield f"target.{target}.{name}", body[name]


def main(backend: Path) -> int:
    manifests = [backend / "Cargo.toml", *sorted(backend.glob("crates/*/Cargo.toml"))]
    problems = []
    for path in manifests:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        for location, table in dependency_tables(data):
            for dep, spec in table.items():
                if not (isinstance(spec, dict) and spec.get("workspace") is True):
                    problems.append(
                        f"{path.relative_to(backend)}: [{location}] {dep} harus "
                        f"`{dep} = {{ workspace = true }}` (versi hanya di [workspace.dependencies])"
                    )
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        sys.exit(2)
    sys.exit(main(Path(sys.argv[1])))
