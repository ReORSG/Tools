"""Shared bounded thumbnail cache and single subprocess queue for the Quest editor.

No ExportJson/Pillow parsing runs on the Tk thread; jobs are coalesced by source
path, mtime, dimensions, and file length. An explicit refresh invalidates a path.
"""
from __future__ import annotations

from collections import OrderedDict, deque
from pathlib import Path
import tkinter as tk
from typing import Callable

from sprite_tasks import THUMBNAIL_POLL_MS, ThumbnailJob, ThumbnailOutcome

MAX_CACHE_ITEMS = 48
MAX_CACHE_BYTES = 24 * 1024 * 1024
MAX_PENDING_JOBS = 18


class SpriteThumbnailCache:
    def __init__(self, root: tk.Misc, worker_script: Path, width: int, height: int) -> None:
        self.root = root
        self.worker_script = worker_script
        self.width = width
        self.height = height
        self._cache: OrderedDict[tuple, ThumbnailOutcome] = OrderedDict()
        self._cache_bytes = 0
        self._waiting: dict[tuple, list[Callable[[ThumbnailOutcome], None]]] = {}
        self._pending: deque[tuple[tuple, Path]] = deque()
        self._active: tuple | None = None
        self._job: ThumbnailJob | None = None
        self._after: str | None = None
        self.started_jobs = 0

    def key(self, path: Path) -> tuple:
        location = path.resolve(strict=True)
        info = location.stat()
        return (str(location), info.st_mtime_ns, info.st_size, self.width, self.height)

    def get(self, path: Path) -> ThumbnailOutcome | None:
        key = self.key(path)
        found = self._cache.get(key)
        if found is not None:
            self._cache.move_to_end(key)
        return found

    def invalidate(self, path: Path) -> None:
        location = str(path.resolve())
        for key in list(self._cache):
            if key[0] == location:
                removed = self._cache.pop(key)
                self._cache_bytes -= len(removed.png or b"")

    def request(self, path: Path, on_ready: Callable[[ThumbnailOutcome], None], *, force: bool = False) -> None:
        if force:
            self.invalidate(path)
        key = self.key(path)
        hit = self._cache.get(key)
        if hit is not None:
            self._cache.move_to_end(key)
            self.root.after_idle(lambda: on_ready(hit))
            return
        if key in self._waiting:
            self._waiting[key].append(on_ready)
            return
        if len(self._pending) >= MAX_PENDING_JOBS:
            self.root.after_idle(lambda: on_ready(ThumbnailOutcome(None, error="プレビュー待ち件数の上限に達しました")))
            return
        self._waiting[key] = [on_ready]
        self._pending.append((key, path))
        self._start_next()

    def _start_next(self) -> None:
        if self._job is not None or not self._pending:
            return
        key, path = self._pending.popleft()
        self._active = key
        try:
            self._job = ThumbnailJob(path, self.worker_script, self.width, self.height)
            self.started_jobs += 1
            self._after = self.root.after(THUMBNAIL_POLL_MS, self._poll)
        except OSError as exc:
            self._active = None
            self._notify(key, ThumbnailOutcome(None, error=str(exc)))
            self.root.after_idle(self._start_next)

    def _notify(self, key: tuple, outcome: ThumbnailOutcome) -> None:
        if outcome.png is not None and len(outcome.png) <= MAX_CACHE_BYTES:
            if key in self._cache:
                self._cache_bytes -= len(self._cache.pop(key).png or b"")
            self._cache[key] = outcome
            self._cache_bytes += len(outcome.png)
            while (len(self._cache) > MAX_CACHE_ITEMS or self._cache_bytes > MAX_CACHE_BYTES) and self._cache:
                _, old = self._cache.popitem(last=False)
                self._cache_bytes -= len(old.png or b"")
        for callback in self._waiting.pop(key, []):
            callback(outcome)

    def _poll(self) -> None:
        self._after = None
        job = self._job
        if job is None:
            return
        outcome = job.poll()
        if outcome is None:
            self._after = self.root.after(THUMBNAIL_POLL_MS, self._poll)
            return
        key = self._active
        self._active = None
        self._job = None
        if key is not None:
            self._notify(key, outcome)
        self._start_next()

    def close(self) -> None:
        if self._after is not None:
            self.root.after_cancel(self._after)
            self._after = None
        if self._job is not None:
            self._job.cancel()
            self._job = None
        self._active = None
        self._pending.clear()
        self._waiting.clear()
        self._cache.clear()
        self._cache_bytes = 0
