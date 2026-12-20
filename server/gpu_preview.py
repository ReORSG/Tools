"""Single-worker Rust GPU preview path with deterministic CPU fallback.

Sprite geometry is supplied by the editor; native GPU rendering runs on one worker.
GPU output is read back as PNG for the HTTP-free WebView bridge. Scene v2 UI
rendering is separate and may use a CPU renderer.
"""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from threading import Lock
from PIL import Image
import json
import subprocess
from .storage_bridge import binary_path, CREATE_FLAGS

_ENGINE = ThreadPoolExecutor(max_workers=1, thread_name_prefix='motion_gl')
_LOCK = Lock()
_STATUS = {'mode': 'pending', 'reason': 'まだ描画していません。'}
_BROKEN = False
_CLOSED = False
_PROCESS = None


def _set_status(mode: str, reason: str) -> None:
    with _LOCK:
        _STATUS.update({'mode': mode, 'reason': reason[:300]})


def status() -> dict:
    with _LOCK:
        return dict(_STATUS)


def _stop_process():
    global _PROCESS
    process, _PROCESS = _PROCESS, None
    if process is not None:
        if process.poll() is None:
            process.kill()
        process.wait()
        try:
            process.stdin.close()
        except BrokenPipeError:
            # The child has already exited; there is no pending request to flush.
            pass
        finally:
            process.stdout.close()


def _native_render(width, height, metadata, pixels):
    global _PROCESS
    size = len(metadata) + sum(map(len, pixels))
    if size > 100 * 1024 * 1024:
        raise ValueError('GPU request exceeds limit')
    if _PROCESS is None or _PROCESS.poll() is not None:
        _stop_process()
        _PROCESS = subprocess.Popen((str(binary_path()), '--gpu-worker'), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                    creationflags=CREATE_FLAGS)
    process = _PROCESS
    header = json.dumps({'dimensions': (width, height), 'metadata_size': len(metadata),
                         'content_size': size}, separators=(',', ':')).encode('utf-8') + b'\n'
    process.stdin.write(header)
    process.stdin.write(metadata)
    for data in pixels:
        process.stdin.write(data)
    process.stdin.flush()
    response = process.stdout.readline(65536)
    if not response:
        _stop_process()
        raise ValueError('GPU worker exited without a response')
    reply = json.loads(response)
    if not reply.get('ok'):
        raise ValueError(reply.get('error', 'GPU worker failed'))
    expected = width * height * 4
    if reply['data']['size'] != expected:
        _stop_process()
        raise ValueError('Invalid GPU framebuffer size')
    rgba = process.stdout.read(expected)
    if len(rgba) != expected:
        _stop_process()
        raise ValueError('Incomplete GPU framebuffer')
    return rgba


def _work(items: list, width: int, height: int, view: dict):
    global _BROKEN
    if _BROKEN or _CLOSED:
        return None
    try:
        entries = []
        pixels = []
        for item in items:
            if item.image is None:
                continue
            entries.append({'size': item.image.size, 'matrix': item.matrix,
                            'pivot': (item.texture.pivot_x, item.texture.pivot_y), 'view': view,
                            'tint': item.tint, 'blend': item.blend})
            pixels.append(item.image.convert('RGBA').tobytes())
        metadata = json.dumps(entries, separators=(',', ':'), allow_nan=False).encode('utf-8')
        rgba = _native_render(width, height, metadata, pixels)
        _set_status('gpu', 'Rust GPUによるSprite描画')
        return Image.frombytes('RGBA', (width, height), rgba)
    except (ValueError, OSError) as exc:
        _set_status('cpu', f'GPU描画要求をCPUへ切り替えました: {str(exc)[:180]}')
        if 'No compatible GPU adapter' in str(exc):
            _BROKEN = True
        return None


def render(items: list, width: int, height: int, *, scale=1.0, camera=(0, 0),
           flip_uv_y=False, flip_screen_y=False, flip_uv_x=False) -> Image.Image | None:
    if _CLOSED:
        return None
    from .raster_bridge import view_parameters
    view = view_parameters(scale, camera, flip_uv_y, flip_screen_y, flip_uv_x)
    try:
        return _ENGINE.submit(_work, items, width, height, view).result(timeout=10.0)
    except Exception as exc:
        _stop_process()
        _set_status('cpu', f'GPU描画要求が完了しませんでした: {str(exc)[:180]}')
        return None


def close() -> None:
    global _CLOSED
    if _CLOSED:
        return
    _CLOSED = True
    _stop_process()
    _ENGINE.shutdown(wait=False, cancel_futures=True)
