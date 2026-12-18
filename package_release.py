"""Build overwriteable distribution archives with stable names.

Run from any directory: ``python package_release.py``.
The archives are written next to the project directory, never inside it.
"""
from __future__ import annotations

import json
import argparse
from pathlib import Path
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from server.scene_logic import bundled_path
from server.preview_wasm import MODULE_PATH, TOOLS_MODULE_PATH, TOOLS_TARGET, build_preview_wasm

PROJECT_DIR = Path(__file__).resolve().parent
OUTPUT_DIR = PROJECT_DIR.parent
SUITE_FILENAME = "development_tool_suite.zip"
DOCS_FILENAME = "docs.zip"
NATIVE_FILENAME = "development_tool_suite_native.zip"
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


def create_archive(destination: Path, root: Path, prefix: str, bridge: Path | None = None,
                   preview_wasm: Path | None = None, tools_core: Path | None = None,
                   tools_wasm: Path | None = None, storage: Path | None = None,
                   desktop: Path | None = None) -> int:
    bridge_path = bundled_path()
    core_path = bundled_path('tools-core')
    storage_path = bundled_path('tools-storage')
    desktop_path = bundled_path('tools-desktop')
    files = [(file, file.relative_to(root), 0o100644) for file in files_under(root)
             if (bridge is None or file.relative_to(root) != bridge_path)
             and (preview_wasm is None or file.relative_to(root) != MODULE_PATH)
             and (tools_core is None or file.relative_to(root) != core_path)
             and (tools_wasm is None or file.relative_to(root) != TOOLS_MODULE_PATH)
             and (storage is None or file.relative_to(root) != storage_path)
             and (desktop is None or file.relative_to(root) != desktop_path)]
    if bridge is not None:
        files.append((bridge, bridge_path, 0o100755))
    if preview_wasm is not None:
        files.append((preview_wasm, MODULE_PATH, 0o100644))
    if tools_core is not None:
        files.append((tools_core, core_path, 0o100755))
    if tools_wasm is not None:
        files.append((tools_wasm, TOOLS_MODULE_PATH, 0o100644))
    if storage is not None:
        files.append((storage, storage_path, 0o100755))
    if desktop is not None:
        files.append((desktop, desktop_path, 0o100755))
    with ZipFile(destination, "w", ZIP_DEFLATED, compresslevel=COMPRESSION_LEVEL, allowZip64=True) as zf:
        for file, relative, mode in files:
            name = f"{prefix}/{relative.as_posix()}"
            info = ZipInfo(name, date_time=ZIP_TIMESTAMP)
            info.compress_type = ZIP_DEFLATED
            info.external_attr = mode << 16
            zf.writestr(info, file.read_bytes(), compress_type=ZIP_DEFLATED, compresslevel=COMPRESSION_LEVEL)
        bad = zf.testzip()
        if bad is not None:
            raise RuntimeError(f"ZIPデータが破損しています: {bad}")
    return len(files)


def build_bridge() -> Path:
    return build_native('scene-tools-bridge', PROJECT_DIR / 'Cargo.toml')


def build_native(binary: str, manifest: Path) -> Path:
    command = ('cargo', 'build', '--release', '--offline', '--locked', '--bin',
               binary, '--manifest-path', str(manifest), '--message-format=json-render-diagnostics')
    process = subprocess.run(command, cwd=PROJECT_DIR, check=False, capture_output=True, text=True,
                             encoding='utf-8')
    if process.returncode:
        diagnostics = []
        for line in process.stdout.splitlines():
            message = json.loads(line)
            if message.get('reason') == 'compiler-message':
                diagnostics.append(message['message'].get('rendered') or message['message']['message'])
        raise RuntimeError(f'{binary} のビルドに失敗しました。\n{process.stderr}\n' + '\n'.join(diagnostics))
    for line in process.stdout.splitlines():
        message = json.loads(line)
        if (message.get('reason') == 'compiler-artifact' and message.get('executable')
                and message['target']['name'] == binary):
            return Path(message['executable'])
    raise RuntimeError(f'{binary} の実行ファイルが見つかりません。')


def create_native_archive(destination: Path, executable: Path) -> int:
    """Package the native desktop build using only explicitly selected files."""
    files = [(executable, executable.name, 0o100755),
             (PROJECT_DIR / 'docs' / 'architecture.md', 'docs/architecture.md', 0o100644),
             (PROJECT_DIR / 'docs' / 'quality_assurance.md', 'docs/quality_assurance.md', 0o100644)]
    with ZipFile(destination, 'w', ZIP_DEFLATED, compresslevel=COMPRESSION_LEVEL) as archive:
        for source, name, mode in files:
            info = ZipInfo(f'{ARCHIVE_ROOT}/{name}', date_time=ZIP_TIMESTAMP)
            info.compress_type = ZIP_DEFLATED
            info.external_attr = mode << 16
            archive.writestr(info, source.read_bytes(), compresslevel=COMPRESSION_LEVEL)
        if archive.testzip() is not None:
            raise RuntimeError('Native distribution ZIP is corrupt')
    return len(files)


def main() -> None:
    parser = argparse.ArgumentParser()
    variant = parser.add_mutually_exclusive_group()
    variant.add_argument('--native', action='store_true', help='Build a standalone Rust desktop distribution (default)')
    variant.add_argument('--webview', action='store_true', help='Build the WebView comparison distribution')
    parser.add_argument('--output', type=Path, help='Destination ZIP for the native distribution')
    args = parser.parse_args()
    if not args.webview:
        destination = args.output or OUTPUT_DIR / NATIVE_FILENAME
        count = create_native_archive(destination, build_native('tools-desktop', PROJECT_DIR / 'desktop' / 'Cargo.toml'))
        print(f'{destination} ({count} files)')
        return
    if args.output is not None:
        parser.error('--output is only supported for the native distribution')
    suite = OUTPUT_DIR / SUITE_FILENAME
    docs = OUTPUT_DIR / DOCS_FILENAME
    count = create_archive(suite, PROJECT_DIR, ARCHIVE_ROOT,
                           bridge=build_bridge(), preview_wasm=build_preview_wasm(),
                           tools_core=build_native('tools-core', PROJECT_DIR / 'rust_core' / 'Cargo.toml'),
                           tools_wasm=build_preview_wasm(TOOLS_TARGET, PROJECT_DIR / 'rust_core' / 'Cargo.toml'),
                           storage=build_native('tools-storage', PROJECT_DIR / 'platform' / 'Cargo.toml'),
                           desktop=build_native('tools-desktop', PROJECT_DIR / 'desktop' / 'Cargo.toml'))
    doc_count = create_archive(docs, PROJECT_DIR / DOCS_DIRNAME, DOCS_DIRNAME)
    print(f"{suite} ({count} files)")
    print(f"{docs} ({doc_count} files)")


if __name__ == "__main__":
    main()
