"""Defensive Cocos Studio 1.x metadata and atlas diagnostic reader.

This does NOT reimplement the unavailable Viewer v26 skeletal pose renderer.
Sprite restoration is for diagnostic thumbnails, not a golden-equivalent renderer.
"""
from __future__ import annotations
import base64
import io
import json
from pathlib import Path
import zlib

from .core import _depth, sha256_file, uid
from .exportjson import read_motion_exportjson, resolve_dependencies
from .plist import MAX_PLIST_BYTES, choose_atlas_texture, frame_entries, load as load_plist, load_atlas_document, particle_texture_file

MAX_EXPORT_BYTES = 24 * 1024 * 1024
MAX_IMAGE_BYTES = 40 * 1024 * 1024
MAX_DECOMPRESSED_BYTES = 40 * 1024 * 1024
MAX_PIXELS = 16_000_000
MAX_FRAMES = 15000


def resolve_child(root: Path, reference: str) -> Path:
    """Only references strictly under selected root; symlink escape refused."""
    if not isinstance(reference, str) or not reference or '\x00' in reference or '\\' in reference:
        raise ValueError('素材パスが空、または使用できない形式です。')
    path = Path(reference)
    if path.is_absolute() or path.drive or '..' in path.parts:
        raise ValueError(f'素材フォルダー外を参照するパスは読み込めません: {reference}')
    base = Path(root).resolve(strict=True)
    target = (base / path).resolve(strict=False)
    if not target.is_relative_to(base) or target == base:
        raise ValueError(f'素材フォルダー外を参照するパスは読み込めません: {reference}')
    return target


def read_plist(path: Path):
    if path.stat().st_size > MAX_PLIST_BYTES:
        raise ValueError('plistのファイルサイズが上限を超えています。')
    raw = path.read_bytes()
    if b'<!ENTITY' in raw.upper():
        # plistlib's XML reader does not need external entities.
        raise ValueError('外部Entityを含むplistは読み込めません。')
    data = load_plist(io.BytesIO(raw))
    if not isinstance(data, dict):
        raise ValueError('plistのトップレベルが辞書ではありません。')
    return data


def _list(value):
    if isinstance(value, list):
        return value
    return [value] if isinstance(value, dict) else []


def _animation_duration(motion: dict) -> int:
    """Use 1.x movement `dr` as the authoritative end-exclusive frame count.

    The supplied v26 viewer uses `int(mov.dr)` when it is positive, otherwise
    falls back to `floor(max(authored fi)) + 1`. Do not treat individual FrameData
    spans as an additional global duration (those are keyframe timing details).
    """
    declared = motion.get('dr', 0)
    if type(declared) is int and declared > 50_000:
        raise ValueError('MotionのFrame数が上限を超えています。')
    if type(declared) is int and declared > 0:
        duration = declared
    else:
        latest = 0
        for bone in _list(motion.get('mov_bone_data')):
            frames = bone.get('frame_data', [])
            if not isinstance(frames, list) or len(frames) > MAX_FRAMES:
                raise ValueError('FrameData形式またはFrame数が不正です。')
            for frame in frames:
                if not isinstance(frame, dict):
                    continue
                fi = frame.get('fi', 0)
                if type(fi) in (int, float) and 0 <= fi <= 50_000:
                    latest = max(latest, int(fi))
        duration = latest + 1
    if duration > 50_000:
        raise ValueError('MotionのFrame数が上限を超えています。')
    return max(1, duration)


def _loop_flag(motion: dict) -> bool:
    # Cocos Studio "lp": 1 typically means loop, 0 means finite.
    # Unexpected semantics should not be silently guessed.
    return motion.get('lp', 0) in (1, '1', True)


def parse_exportjson(path: Path) -> dict:
    parsed = read_motion_exportjson(path, MAX_EXPORT_BYTES)
    obj = parsed['document']
    _depth(obj)
    armatures = _list(obj.get('armature_data'))
    animations = _list(obj.get('animation_data'))
    if not armatures and not animations:
        raise ValueError('armature_data / animation_dataがありません。ExportJson 1.xを指定してください。')
    armature_names = [str(a.get('name', '')) for a in armatures if a.get('name')]
    result = {}
    for index, anim in enumerate(animations):
        aname = str(anim.get('name') or (armature_names[index] if index < len(armature_names) else f'armature_{index}'))
        motions = {}
        for motion in _list(anim.get('mov_data')):
            name = motion.get('name')
            if not isinstance(name, str) or not name:
                continue
            duration = _animation_duration(motion)
            motions[name] = {'duration': duration, 'loop': _loop_flag(motion)}
        result[aname] = motions
    for name in armature_names:
        result.setdefault(name, {})
    if not result:
        raise ValueError('Armature名が読み取れません。')
    refs = parsed['references']
    return {'armatures': result, 'references': list(dict.fromkeys(refs)),
            'bone_count': sum(len(_list(a.get('bone_data'))) for a in armatures)}


def classify_plist(data: object) -> str:
    if not isinstance(data, dict):
        return 'unknown'
    frames = data.get('frames')
    if isinstance(frames, (dict, list)) and frames:
        return 'atlas'
    if any(key in data for key in ('particleLifespan', 'emitterType', 'maxParticles')):
        return 'particle'
    return 'unknown'


def _atlas_dependency(root: Path, plist_path: Path, document: dict) -> Path:
    _, _, pages = frame_entries(document['frames'])
    metadata = document.get('metadata', {})
    if not isinstance(metadata, dict):
        raise ValueError('plist の metadata は辞書を指定してください。')
    texture = choose_atlas_texture(plist_path, metadata, None, pages)
    return resolve_child(root, texture.relative_to(root).as_posix())


def load_asset(path: Path, root: Path | None = None) -> tuple[str, dict, list[str]]:
    """Create local project asset plus diagnostics; no writes to sources."""
    path = Path(path).resolve(strict=True)
    root = Path(root or path.parent).resolve(strict=True)
    if not path.is_relative_to(root):
        raise ValueError('ExportJsonは選択した素材Root配下に置いてください。')
    parsed = parse_exportjson(path)
    warnings = []
    dependencies, seen, unresolved = [], set(), []
    candidates = parsed['references']
    if not candidates:
        candidates = [path.stem + '.plist']
        warnings.append('素材参照の明示指定がないため同名plistを候補にしました（確定探索規則ではありません）。')
    resolved_paths = resolve_dependencies(path.parent, candidates, root, warnings)
    for name, reference in zip(candidates, resolved_paths):
        if reference is None or not reference.is_file():
            unresolved.append(name)
            warnings.append(f'依存素材がありません: {name}。「素材を再指定」から対応してください。')
            continue
        if reference in seen:
            continue
        seen.add(reference)
        typ = 'plist' if reference.suffix.lower() == '.plist' else 'image'
        if typ == 'plist':
            try:
                with reference.open('rb') as stream:
                    plist, embedded = load_atlas_document(stream)
                if not isinstance(plist, dict):
                    raise ValueError('plist のルートは辞書を指定してください。')
                plist_type = classify_plist(plist)
                typ = f'plist_{plist_type}'
                source = None
                if plist_type == 'atlas' and embedded is None:
                    source = _atlas_dependency(root, reference, plist)
                elif plist_type == 'particle':
                    source = particle_texture_file(reference, plist)
                if source is not None and source not in seen:
                    if source.stat().st_size > MAX_IMAGE_BYTES:
                        label = 'アトラス画像' if plist_type == 'atlas' else 'パーティクル画像'
                        raise ValueError(f'{label}が容量上限を超えています。')
                    seen.add(source)
                    dependencies.append({'type': 'image', 'relative_path': source.relative_to(root).as_posix(),
                                         'local_path': str(source), 'sha256': sha256_file(source)})
            except Exception as exc:
                unresolved.append(name)
                warnings.append(f'{name}: plist解析失敗: {exc}')
        elif reference.stat().st_size > MAX_IMAGE_BYTES:
            unresolved.append(name)
            warnings.append(f'画像が容量上限を超えています: {name}')
            continue
        dependencies.append({'type': typ, 'relative_path': reference.relative_to(root).as_posix(),
                             'local_path': str(reference), 'sha256': sha256_file(reference)})
    asset_id = uid('asset')
    asset = {'type': 'exportjson_1x', 'relative_path': path.relative_to(root).as_posix(),
             'local_path': str(path), 'asset_root': str(root), 'sha256': sha256_file(path),
             'armatures': parsed['armatures'], 'dependencies': dependencies,
             'unresolved_references': sorted(set(unresolved)), 'bone_count': parsed['bone_count']}
    return asset_id, asset, warnings


def extract_diagnostic_sprite(plist_path: Path, name: str):
    """Best-effort RGBA image for inspection; orientation requires Viewer regression."""
    from PIL import Image
    from .animation.viewer_core import extract_sprite, parse_frames

    Image.MAX_IMAGE_PIXELS = MAX_PIXELS
    plist_path = Path(plist_path).resolve(strict=True)
    root = plist_path.parent
    plist = read_plist(plist_path)
    frames = plist.get('frames', {})
    if name not in frames:
        raise ValueError(f'フレーム「{name}」がありません。')
    frame = frames[name]
    if not isinstance(frame, dict):
        raise ValueError('アトラスFrameが辞書ではありません。')
    embedded = plist.get('metadata', {}).get('textureImageData')
    if isinstance(embedded, str):
        encoded = base64.b64decode(embedded, validate=True)
        if len(encoded) > MAX_IMAGE_BYTES:
            raise ValueError('埋込画像が容量上限を超えています。')
        if encoded.startswith((b'\x78\x9c', b'\x78\xda', b'\x78\x01')):
            decompressor = zlib.decompressobj()
            raw = decompressor.decompress(encoded, MAX_DECOMPRESSED_BYTES + 1)
            if decompressor.unconsumed_tail or len(raw) > MAX_DECOMPRESSED_BYTES:
                raise ValueError('埋込画像の展開後容量が上限を超えています。')
            raw += decompressor.flush(MAX_DECOMPRESSED_BYTES + 1 - len(raw))
            if len(raw) > MAX_DECOMPRESSED_BYTES:
                raise ValueError('埋込画像の展開後容量が上限を超えています。')
        else:
            raw = encoded
        image = Image.open(io.BytesIO(raw))
    elif isinstance(embedded, bytes):
        if len(embedded) > MAX_IMAGE_BYTES:
            raise ValueError('埋込画像が容量上限を超えています。')
        image = Image.open(io.BytesIO(embedded))
    else:
        file = _atlas_dependency(root, plist_path, plist)
        if file.stat().st_size > MAX_IMAGE_BYTES:
            raise ValueError('アトラス画像が容量上限を超えています。')
        image = Image.open(file)
    with image:
        if image.width * image.height > MAX_PIXELS:
            raise ValueError('画像のピクセル数が上限を超えています。')
        image.load()
        atlas = image.convert('RGBA')
    (_, geometry), = parse_frames([(name, frame)])
    if isinstance(geometry, Exception):
        raise geometry
    if geometry.source_width * geometry.source_height > MAX_PIXELS:
        raise ValueError('復元後のスプライトが画素数の上限を超えています。')
    return extract_sprite(atlas, geometry)
