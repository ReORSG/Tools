"""Offline armature preview synchronized to the project's integer 60 Hz timeline.

Pose evaluation, sprite restoration, geometry and CPU blending are taken from
viewer_core.py (the user-supplied plist_texture_viewer(7).py).  This adapter
contains no game-rule processing and never writes to input files.
"""
from __future__ import annotations

from collections import OrderedDict
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
import math
from pathlib import Path
import queue
from typing import Any

from ..core import find_item, motion_info, resolve_timeline, sha256_file
from . import viewer_core as viewer

MAX_ACTOR_PIXELS = 800_000
MAX_ACTOR_SIDE = 1000
MAX_CACHED_PIXELS = 12_000_000
MAX_CACHED_FRAMES = 120
MAX_WORKERS = 2


@dataclass(frozen=True)
class PoseSelection:
    motion: str
    frame: int
    source: str


@dataclass(frozen=True)
class RenderedPose:
    image: Any   # Pillow RGBA, intentionally not a Tk object
    camera_x: float
    camera_y: float
    scale: float

    def top_left(self, foot_x: float, foot_y: float,
                 local_anchor: tuple[float, float] = (0, 0)) -> tuple[float, float]:
        """Place stable model-local foot anchor at the requested stage position."""
        return (foot_x - self.image.width / 2 + (self.camera_x - local_anchor[0]) * self.scale,
                foot_y - self.image.height / 2 + (local_anchor[1] - self.camera_y) * self.scale)


def choose_poses(project: dict, tick: int, inspected_actor_id: str | None = None,
                 inspection_motion: str | None = None, inspection_override: bool = False
                 ) -> dict[str, PoseSelection]:
    """Resolve explicit motion sources without inventing battle-game transitions.

    - Attack stages follow end-exclusive motion intervals.
    - An explicit reaction_motion marker starts the chosen defender animation.
    - After a finite stage ends, the last pose is held (never implicit `wait`).
    - Motion-list inspection is preview-only and never changes the project.
    """
    if type(tick) is not int or tick < 0:
        raise ValueError('プレビューのTickは0以上の整数で指定してください。')
    intervals, resolved_markers, _ = resolve_timeline(project)
    results: dict[str, PoseSelection] = {}
    for interval in intervals:
        actor_id = interval['actor_id']
        if tick >= interval['start_tick']:
            info = motion_info(project, actor_id, interval['motion'])
            natural_length = info['duration'] if info and info.get('duration', 0) > 0 else 1
            def sampled_frame(elapsed: int) -> int:
                return elapsed % natural_length if info and info.get('loop') else min(elapsed, natural_length - 1)
            if tick < interval['end_tick']:
                results[actor_id] = PoseSelection(interval['motion'], sampled_frame(tick - interval['start_tick']), 'sequence')
            elif actor_id not in results or results[actor_id].source == 'sequence_end':
                length = interval['end_tick'] - interval['start_tick']
                results[actor_id] = PoseSelection(interval['motion'], sampled_frame(length - 1), 'sequence_end')
    # Apply explicit, manually-authored reaction events only; do not derive deaths or hits.
    for entry in sorted(resolved_markers, key=lambda item: item['tick']):
        marker = entry['marker']
        actor_id = marker.get('actor_id')
        if marker.get('type') != 'reaction_motion' or not actor_id or entry['tick'] > tick:
            continue
        selected = marker.get('settings', {}).get('motion')
        info = motion_info(project, actor_id, selected) if isinstance(selected, str) else None
        if not info or not isinstance(info.get('duration'), int) or info['duration'] < 1:
            continue
        duration = info['duration']
        elapsed = tick - entry['tick']
        # No implied motion transition after completion. A standalone loop can loop.
        frame = elapsed % duration if info.get('loop') else min(elapsed, duration - 1)
        results[actor_id] = PoseSelection(selected, frame, 'reaction_marker')
    if inspected_actor_id and inspection_motion:
        info = motion_info(project, inspected_actor_id, inspection_motion)
        if info and type(info.get('duration')) is int and info['duration'] > 0:
            duration = info['duration']
            frame = tick % duration if info.get('loop') else min(tick, duration - 1)
            if inspection_override or inspected_actor_id not in results:
                results[inspected_actor_id] = PoseSelection(inspection_motion, frame, 'inspection')
    # Idle preview is a single first frame; never an implicit transition out of attack.
    for actor in project.get('actors', []):
        if actor['id'] not in results:
            motions = project.get('assets', {}).get(actor.get('source_ref'), {}).get('armatures', {}).get(actor.get('armature_name'), {})
            if 'wait' in motions:
                results[actor['id']] = PoseSelection('wait', 0, 'idle_still')
            elif motions:
                results[actor['id']] = PoseSelection(next(iter(motions)), 0, 'first_still')
    return results


def _fingerprint(asset: dict, armature_name: str) -> tuple:
    return (str(asset.get('local_path', '')), str(asset.get('sha256', '')), armature_name,
            tuple(sorted((dep.get('local_path'), dep.get('sha256'))
                         for dep in asset.get('dependencies', []))))


def _check_local_file(path: Path, root: Path, expected: str, max_bytes: int) -> None:
    resolved = path.resolve(strict=True)
    if not resolved.is_relative_to(root):
        raise ValueError(f'素材Rootの外にある参照ファイルは読み込めません: {path.name}')
    if resolved.stat().st_size > max_bytes:
        raise ValueError(f'素材のサイズ上限を超えています: {path.name}')
    if sha256_file(resolved) != expected:
        raise ValueError(f'素材のSHA-256が変更されています: {path.name}。素材を再指定してください。')


def load_viewer_model(asset: dict, armature_name: str) -> viewer.ArmatureModel:
    """Validate known sources before loading the original viewer animation engine."""
    if asset.get('type') != 'exportjson_1x':
        raise ValueError('ExportJson 1.x の素材を指定してください。')
    root = Path(asset['asset_root']).resolve(strict=True)
    export_path = Path(asset['local_path'])
    _check_local_file(export_path, root, asset['sha256'], viewer.JSON_SIZE_LIMIT)
    for dep in asset.get('dependencies', []):
        max_size = 20 * 1024 * 1024 if Path(dep['local_path']).suffix.casefold() == '.plist' else 40 * 1024 * 1024
        _check_local_file(Path(dep['local_path']), root, dep['sha256'], max_size)
    model = viewer.parse_exportjson(export_path, armature_name=armature_name)
    # Reference selection is restricted to the chosen asset root. No pixel mirroring.
    viewer.resolve_armature_images(model, rotation='cw', allowed_root=root)
    # All actually opened external dependencies must be recorded in this project.
    known = {Path(dep['local_path']).resolve() for dep in asset.get('dependencies', [])}
    for path in (*model.loaded_plists, *model.loaded_images, *model.loaded_particle_plists):
        if path.resolve() != export_path.resolve() and path.resolve() not in known:
            raise ValueError(f'未登録の依存画像を検出しました: {path.name}。素材の再読込を実行してください。')
    return model


class AnimationPreview:
    """Background asset loader plus bounded LRU bitmap cache (UI-neutral)."""

    def __init__(self) -> None:
        self.models: dict[tuple, viewer.ArmatureModel] = {}
        self.errors: dict[tuple, str] = {}
        self.pending: dict[tuple, Future] = {}
        self.finished: queue.SimpleQueue = queue.SimpleQueue()
        self.pool = ThreadPoolExecutor(max_workers=MAX_WORKERS, thread_name_prefix='motion_asset')
        self.frames: OrderedDict[tuple, RenderedPose] = OrderedDict()
        self.cached_pixels = 0
        self.bounds: dict[tuple, tuple[float, float, float, float]] = {}
        self.requested_backend = 'gpu'
        self.active_backend = 'cpu'
        self.gpu_error: str | None = None
        self._gpu: viewer.GPUArmatureRenderer | None = None

    def key(self, asset: dict, armature_name: str) -> tuple:
        return _fingerprint(asset, armature_name)

    def request(self, asset: dict, armature_name: str) -> tuple | None:
        key = self.key(asset, armature_name)
        if key not in self.models and key not in self.errors and key not in self.pending:
            future = self.pool.submit(load_viewer_model, asset.copy(), armature_name)
            self.pending[key] = future
            future.add_done_callback(lambda fut, fingerprint=key: self.finished.put((fingerprint, fut)))
        return key

    def poll(self) -> bool:
        """Collect completed loads whether the done callback ran yet or not.

        Future.result() can finish just before its done callback enqueues the
        notification, so process done() futures directly as well.
        """
        changed = False
        while True:
            try:
                key, future = self.finished.get_nowait()
            except queue.Empty:
                break
            if self.pending.get(key) is not future or not future.done():
                continue
            self._complete(key, future)
            changed = True
        for key, future in tuple(self.pending.items()):
            if future.done():
                self._complete(key, future)
                changed = True
        return changed

    def _complete(self, key: tuple, future: Future) -> None:
        if self.pending.get(key) is not future:
            return
        self.pending.pop(key, None)
        try:
            self.models[key] = future.result()
        except Exception as exc:
            self.errors[key] = f'{type(exc).__name__}: {exc}'

    def clear(self) -> None:
        self.models.clear()
        self.errors.clear()
        self.pending.clear()
        self.frames.clear()
        self.bounds.clear()
        self.cached_pixels = 0
        if self._gpu is not None:
            self._gpu.clear_textures()

    def set_backend(self, backend: str) -> None:
        if backend not in ('gpu', 'cpu'):
            raise ValueError('描画方式はgpuまたはcpuです。')
        self.requested_backend = backend
        self.frames.clear()
        self.cached_pixels = 0
        if backend == 'gpu':
            self.gpu_error = None  # Explicit retry is permitted.
        else:
            self.active_backend = 'cpu'

    def close(self) -> None:
        self.pool.shutdown(wait=False, cancel_futures=True)
        if self._gpu is not None:
            self._gpu.close()
            self._gpu = None

    def foot_anchor(self, key: tuple, normalized: tuple[float, float]) -> tuple[float, float]:
        """Use one fixed reference pose across all stages to avoid anchor jitter."""
        model = self.models[key]
        reference = next((mv for mv in model.movements if mv.name == 'wait'), model.movements[0])
        bounds_key = (key, reference.name)
        if bounds_key not in self.bounds:
            self.bounds[bounds_key] = viewer.pose_bounds(model, reference)
        x0, y0, x1, y1 = self.bounds[bounds_key]
        return (x0 + (x1 - x0) * normalized[0], y1 - (y1 - y0) * normalized[1])

    def render(self, key: tuple, motion_name: str, frame: int, scale: float,
               hair_layer: str = 'original') -> RenderedPose:
        model = self.models[key]
        if not model.sprites:
            raise ValueError('キャラクター画像が解決されていません。plist/PNGの参照を確認してください。')
        movement = next((mv for mv in model.movements if mv.name == motion_name), None)
        if movement is None:
            raise ValueError(f'指定Motionが素材にありません: {motion_name}')
        if type(frame) is not int:
            raise ValueError('プレビューFrameは整数で指定してください。')
        frame = max(0, min(frame, movement.duration - 1))
        if not math.isfinite(scale) or not 0 < scale <= 12:
            raise ValueError('プレビュー倍率は0より大きい有限数（最大12）で指定してください。')
        cache_key = (key, motion_name, frame, round(scale, 4), hair_layer,
                     self.requested_backend, bool(self.gpu_error))
        found = self.frames.get(cache_key)
        if found is not None:
            self.frames.move_to_end(cache_key)
            return found
        bounds_key = (key, motion_name)
        if bounds_key not in self.bounds:
            self.bounds[bounds_key] = viewer.pose_bounds(model, movement)
        x0, y0, x1, y1 = self.bounds[bounds_key]
        width = max(2, math.ceil((x1 - x0) * scale))
        height = max(2, math.ceil((y1 - y0) * scale))
        if width > MAX_ACTOR_SIDE or height > MAX_ACTOR_SIDE or width * height > MAX_ACTOR_PIXELS:
            raise ValueError('描画範囲が大きすぎます。Stage倍率またはActor倍率を下げてください。')
        camera = ((x0 + x1) / 2, (y0 + y1) / 2)
        image = None
        if self.requested_backend == 'gpu' and self.gpu_error is None:
            try:
                if self._gpu is None:
                    self._gpu = viewer.GPUArmatureRenderer()
                sprites = viewer.compose_pose(model, movement, frame, hair_layer=hair_layer)
                image = self._gpu.render(
                    sprites, width, height,
                    lambda item, w, h: viewer.sprite_pixel_to_screen(
                        item, w, h, scale, camera),
                    transparent_background=True,
                )
                self.active_backend = 'gpu'
            except Exception as exc:
                # Draw the same tick in CPU mode, and surface the actual mode in UI.
                self.gpu_error = f'{type(exc).__name__}: {exc}'
                self.active_backend = 'cpu'
        if image is None:
            image, _ = viewer.render_armature(model, movement, frame, width, height,
                                              scale, camera, hair_layer=hair_layer)
            self.active_backend = 'cpu'
        output = RenderedPose(image, camera[0], camera[1], scale)
        pixels = width * height
        while self.frames and (len(self.frames) >= MAX_CACHED_FRAMES
                               or self.cached_pixels + pixels > MAX_CACHED_PIXELS):
            _, evicted = self.frames.popitem(last=False)
            self.cached_pixels -= evicted.image.width * evicted.image.height
        if pixels <= MAX_CACHED_PIXELS:
            self.frames[cache_key] = output
            self.cached_pixels += pixels
        return output


def orientation_warning(asset: dict, actor: dict) -> str | None:
    """Never replace _l/_r configuration sets by horizontally mirroring pixels."""
    name = Path(asset.get('relative_path', '')).stem
    match = viewer.SIDE_PATTERN.fullmatch(name)
    if not match:
        return None
    required = 'left' if match.group('side').lower() == 'l' else 'right'
    if actor.get('orientation') != required:
        return f'向きが一致しません（{name}: {required}用）。対応するExportJsonを読み込んでください。'
    return None
