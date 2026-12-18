"""Isolated sprite preview processes: never run Cocos parsing on Tk's UI thread.

The same local Python interpreter is used for both operations. Command-line
arguments are fixed and passed without a shell. Only thumbnails are written to
a private temporary directory; neither operation changes Quest JSON or assets.
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
import subprocess
import sys
import tempfile
import time

THUMBNAIL_TIMEOUT_SECONDS = 18.0
THUMBNAIL_MAX_BYTES = 4 * 1024 * 1024
THUMBNAIL_ERROR_MAX_BYTES = 4096
THUMBNAIL_POLL_MS = 100
MAX_VIEWER_WINDOWS = 3


@dataclass(frozen=True)
class ThumbnailOutcome:
    png: bytes | None
    details: str = ""
    error: str = ""


class ThumbnailJob:
    """Single, cancellable thumbnail subprocess. Poll from Tk's event loop."""

    def __init__(self, path: Path, worker_script: Path, width: int, height: int,
                 timeout: float = THUMBNAIL_TIMEOUT_SECONDS) -> None:
        self._temp = tempfile.TemporaryDirectory(prefix="quest_sprite_preview_")
        self._folder = Path(self._temp.name)
        self._png_path = self._folder / "thumbnail.png"
        self._message_path = self._folder / "result.txt"
        self._started = time.monotonic()
        self.timeout = timeout
        self._closed = False
        args = [sys.executable, str(worker_script), "--file", str(path),
                "--png", str(self._png_path), "--result", str(self._message_path),
                "--width", str(width), "--height", str(height)]
        try:
            self.process = subprocess.Popen(
                args, cwd=str(worker_script.parent), stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                close_fds=True,
            )
        except BaseException:
            self._temp.cleanup()
            self._closed = True
            raise

    def poll(self) -> ThumbnailOutcome | None:
        if self._closed:
            return ThumbnailOutcome(None, error="プレビュー処理は終了しています")
        status = self.process.poll()
        if status is None:
            if time.monotonic() - self._started > self.timeout:
                self.cancel()
                return ThumbnailOutcome(None, error=f"プレビューの処理時間が上限（{self.timeout:g}秒）を超えました")
            return None
        try:
            description = self._message_path.read_text(encoding="utf-8")[:THUMBNAIL_ERROR_MAX_BYTES] if self._message_path.is_file() else ""
            if status != 0:
                return ThumbnailOutcome(None, error=description or f"プレビュー処理が異常終了しました (code {status})")
            if not self._png_path.is_file() or self._png_path.stat().st_size > THUMBNAIL_MAX_BYTES:
                return ThumbnailOutcome(None, error="プレビュー画像の生成結果が不正です")
            return ThumbnailOutcome(self._png_path.read_bytes(), details=description)
        except OSError as exc:
            return ThumbnailOutcome(None, error=f"プレビュー結果を読めません: {exc}")
        finally:
            self._cleanup()

    def cancel(self) -> None:
        if self._closed:
            return
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=0.15)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(timeout=0.15)
        self._cleanup()

    def _cleanup(self) -> None:
        if not self._closed:
            self._closed = True
            self._temp.cleanup()


def launch_detail_viewer(path: Path, viewer_script: Path) -> subprocess.Popen[bytes]:
    """Launch viewer's new direct-file CLI; never create a nested Tk window."""
    return subprocess.Popen(
        [sys.executable, str(viewer_script), "--file", str(path), "--renderer", "cpu"],
        cwd=str(viewer_script.parent), stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        close_fds=True,
    )
