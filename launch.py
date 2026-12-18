#!/usr/bin/env python3
"""Start the local desktop WebView; no HTTP server or TCP socket is opened."""
from __future__ import annotations

from pathlib import Path
import sys

APP_DIRECTORY = Path(__file__).resolve().parent
MINIMUM_PYTHON_VERSION = (3, 11)
RUNTIME_DEPENDENCIES = frozenset({'webview', 'PIL'})


def ensure_supported_python(version_info=None):
    version = tuple(sys.version_info[:3] if version_info is None else version_info)
    if version[:2] < MINIMUM_PYTHON_VERSION:
        current = '.'.join(str(value) for value in version[:2])
        raise SystemExit(
            f'Python {current} は非対応です。Python 3.11以降が必要です。\n'
            'Windowsの場合、py -0p でインストール済みバージョンを確認してください。\n'
            'Python 3.11以降を導入し、setup.bat の後に .venv\\Scripts\\python.exe launch.py を実行してください。'
        )


def load_runtime():
    try:
        import webview
        from server.native_bridge import NativeBridge
        from server.native_html import build_html
    except ModuleNotFoundError as exc:
        if exc.name not in RUNTIME_DEPENDENCIES:
            raise
        raise SystemExit(
            f'起動に必要なPythonライブラリがありません: {exc.name}\n'
            'Windowsの場合はsetup.batで比較用WebView環境を設定してください。\n'
            f'手動で導入する場合: "{sys.executable}" -m pip install '
            f'-r "{APP_DIRECTORY / "requirements.txt"}"'
        ) from exc
    return webview, NativeBridge, build_html


def main():
    ensure_supported_python()
    webview, NativeBridge, build_html = load_runtime()
    bridge = NativeBridge(APP_DIRECTORY)
    window = webview.create_window(
        '制作ツール', html=build_html(), js_api=bridge,
        width=1480, height=920, min_size=(960, 640),
        background_color='#121824',
    )
    bridge._attach_window(window)
    try:
        # html= avoids the pywebview local-file HTTP server.
        # Windows uses its native Edge WebView2 implementation.
        webview.start(http_server=False)
    finally:
        bridge._close()


if __name__ == '__main__':
    main()
