"""Build overwriteable distribution archives with stable names.

Run from any directory: ``python package_release.py``.
The archives are written next to the project directory, never inside it.
"""
from __future__ import annotations

from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

PROJECT_DIR = Path(__file__).resolve().parent
OUTPUT_DIR = PROJECT_DIR.parent
SUITE_FILENAME = "development_tool_suite.zip"
DOCS_FILENAME = "docs.zip"
ARCHIVE_ROOT = "development_tool_suite"
DOCS_DIRNAME = "docs"
COMPRESSION_LEVEL = 6
ZIP_TIMESTAMP = (1980, 1, 1, 0, 0, 0)
IGNORED_DIRECTORIES = frozenset({"__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache", ".git", ".venv", "venv", "out", "assets", "exports", "scene_generated", ".scene_generated", ".tox", "legacy_compat", "target"})
IGNORED_FILES = frozenset({".DS_Store", "migrate_scene_resolution.py", "scene_resolution.py", "legacy_compat.py", "skill_quest_logic.py"})
IGNORED_SUFFIXES = frozenset({".pyc", ".pyo", ".bak", ".tmp", ".log"})


def files_under(folder: Path) -> list[Path]:
    if not folder.is_dir():
        raise FileNotFoundError(f"配布元ディレクトリがありません: {folder}")
    included: list[Path] = []
    for item in sorted(folder.rglob("*")):
        relative_parts = item.relative_to(folder).parts
        if any(part in IGNORED_DIRECTORIES for part in relative_parts):
            continue
        if item.is_symlink():
            raise ValueError(f"シンボリックリンクは配布物に含めません: {item}")
        if not item.is_file():
            continue
        if item.name in IGNORED_FILES or item.suffix.lower() in IGNORED_SUFFIXES:
            continue
        included.append(item)
    return included


def create_archive(destination: Path, root: Path, prefix: str) -> int:
    files = files_under(root)
    with ZipFile(destination, "w", ZIP_DEFLATED, compresslevel=COMPRESSION_LEVEL, allowZip64=True) as zf:
        for file in files:
            name = f"{prefix}/{file.relative_to(root).as_posix()}"
            info = ZipInfo(name, date_time=ZIP_TIMESTAMP)
            info.compress_type = ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            zf.writestr(info, file.read_bytes(), compress_type=ZIP_DEFLATED, compresslevel=COMPRESSION_LEVEL)
        bad = zf.testzip()
        if bad is not None:
            raise RuntimeError(f"ZIPデータが破損しています: {bad}")
    return len(files)


def main() -> None:
    suite = OUTPUT_DIR / SUITE_FILENAME
    docs = OUTPUT_DIR / DOCS_FILENAME
    count = create_archive(suite, PROJECT_DIR, ARCHIVE_ROOT)
    doc_count = create_archive(docs, PROJECT_DIR / DOCS_DIRNAME, DOCS_DIRNAME)
    print(f"{suite} ({count} files)")
    print(f"{docs} ({doc_count} files)")


if __name__ == "__main__":
    main()
