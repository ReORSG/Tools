"""Single-worker OpenGL 3.3 preview path with deterministic CPU fallback.

GPU renderer comes from the user-provided Cocos Studio viewer. The OpenGL context
must never cross threads; all rendering and resource release happens on one worker.
GPU output is read back as PNG for the HTTP-free WebView bridge. Scene v2 UI
rendering is separate and may use a CPU renderer.
"""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from threading import Lock
from typing import Callable
from PIL import Image
from engines.motion.animation import viewer_core

_ENGINE = ThreadPoolExecutor(max_workers=1, thread_name_prefix='motion_gl')
_LOCK = Lock()
_STATUS = {'mode': 'pending', 'reason': 'まだ描画していません。'}
_RENDERER = None
_BROKEN = False
_CLOSED = False


def _set_status(mode: str, reason: str) -> None:
    with _LOCK:
        _STATUS.update({'mode': mode, 'reason': reason[:300]})


def status() -> dict:
    with _LOCK:
        return dict(_STATUS)


def _work(items: list, width: int, height: int, transform: Callable):
    global _RENDERER, _BROKEN
    if _BROKEN:
        return None
    if _RENDERER is None:
        try:
            _RENDERER = viewer_core.GPUArmatureRenderer(max_cache_bytes=96*1024*1024)
        except Exception as exc:
            _BROKEN = True
            _set_status('cpu', f'OpenGLコンテキストを作成できません: {str(exc)[:180]}')
            return None
    try:
        result = _RENDERER.render(items, width, height, transform, transparent_background=True)
        _set_status('gpu', 'OpenGLによるSprite描画（画面転送時にPNGへ変換）')
        return result
    except (ValueError, RuntimeError) as exc:
        # Unsupported blend factors can vary by Sprite. Do not disable the whole
        # GPU backend for a per-frame incompatibility.
        _set_status('cpu', f'このフレームはCPU描画に切り替えました: {str(exc)[:180]}')
        return None
    except Exception as exc:
        _BROKEN = True
        _set_status('cpu', f'GPU描画処理を利用できません: {str(exc)[:180]}')
        return None


def render(items: list, width: int, height: int, transform: Callable) -> Image.Image | None:
    if _CLOSED:
        return None
    try:
        return _ENGINE.submit(_work, items, width, height, transform).result(timeout=10.0)
    except Exception as exc:
        _set_status('cpu', f'GPU描画要求が完了しませんでした: {str(exc)[:180]}')
        return None


def close() -> None:
    global _CLOSED
    if _CLOSED:
        return
    _CLOSED = True
    def release():
        global _RENDERER
        if _RENDERER is not None:
            _RENDERER.close()
            _RENDERER = None
    try:
        _ENGINE.submit(release).result(timeout=5)
    except Exception:
        pass
    _ENGINE.shutdown(wait=False, cancel_futures=True)
