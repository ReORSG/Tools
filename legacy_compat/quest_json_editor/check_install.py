#!/usr/bin/env python3
"""Quest JSON Editor: offline integrity and import check (no GUI launch)."""
from __future__ import annotations

import importlib
import sys
from pathlib import Path

APP_DIRECTORY = Path(__file__).resolve().parent
MIN_PYTHON_VERSION = (3, 10)
REQUIRED_MODULES = (
    "app",
    "drop_batch",
    "drop_dialog",
    "quest_core",
    "sprite_cache",
    "sprite_catalog",
    "sprite_integration",
    "sprite_tasks",
    "sprite_thumbnail_worker",
)
OPTIONAL_PREVIEW_MODULE = "sprite_viewer"


def main() -> int:
    if sys.version_info < MIN_PYTHON_VERSION:
        print("Python 3.10以上が必要です。", file=sys.stderr)
        return 1

    missing_files = [name + ".py" for name in (*REQUIRED_MODULES, OPTIONAL_PREVIEW_MODULE)
                     if not (APP_DIRECTORY / (name + ".py")).is_file()]
    if missing_files:
        print("エディターのファイルが不足しています:", ", ".join(missing_files), file=sys.stderr)
        print("修正版ZIPをリポジトリのルートに展開し、tools/quest_json_editorを上書きしてください。", file=sys.stderr)
        return 1

    # Restrict import resolution to the current app directory ahead of any stale copies.
    sys.path.insert(0, str(APP_DIRECTORY))
    try:
        for module_name in REQUIRED_MODULES:
            importlib.import_module(module_name)
    except (ImportError, SyntaxError, RuntimeError) as error:
        print(f"必須モジュールの読み込みに失敗しました: {error}", file=sys.stderr)
        return 1

    print("エディターの必須ファイルとPythonモジュールを確認しました。")
    try:
        importlib.import_module("PIL")
    except ImportError:
        print("補足: スプライトプレビューにはPillowが必要です。")
        print("python -m pip install -r requirements-preview.txt")
    else:
        print("スプライトプレビュー用Pillowを確認しました。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
