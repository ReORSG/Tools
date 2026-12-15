"""Defensive Cocos Studio 1.x metadata and atlas diagnostic reader.

This does NOT reimplement the unavailable Viewer v26 skeletal pose renderer.
Sprite restoration is for diagnostic thumbnails, not a golden-equivalent renderer.
"""
from __future__ import annotations
import base64
import io
import json
from pathlib import Path
import re
import zlib

from .core import MAX_JSON_DEPTH, safe_json_load, sha256_file, uid
from .animation import viewer_core as source_viewer
from .exportjson import classify_document
from .plist import MAX_PLIST_BYTES, load as load_plist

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
    obj = safe_json_load(path, MAX_EXPORT_BYTES)
    if classify_document(obj) != 'armature':
        raise ValueError('ExportJson 1.xの形式を確認できません。2.x UI Actionは初版未対応です。')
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
    refs = []
    for field in ('config_file_path', 'config_png_path'):
        value = obj.get(field, [])
        for v in value if isinstance(value, list) else [value]:
            if isinstance(v, str) and v.strip():
                refs.append(v)
    return {'armatures': result, 'references': list(dict.fromkeys(refs)),
            'bone_count': sum(len(_list(a.get('bone_data'))) for a in armatures)}


def classify_plist(data: dict) -> str:
    frames = data.get('frames')
    if isinstance(frames, dict) and frames:
        return 'atlas'
    if any(key in data for key in ('particleLifespan', 'emitterType', 'maxParticles')):
        return 'particle'
    return 'unknown'


def _collect_plist_sources(root: Path, plist_path: Path, metadata: dict) -> list[Path]:
    found = []
    for key in ('textureFileName', 'realTextureFileName'):
        value = metadata.get(key)
        if isinstance(value, str) and value:
            candidate = resolve_child(root, (plist_path.parent / value).relative_to(root).as_posix())
            found.append(candidate)
    if not found:
        found.append(resolve_child(root, (plist_path.parent / (plist_path.stem + '.png')).relative_to(root).as_posix()))
    return list(dict.fromkeys(found))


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
    for name in candidates:
        try:
            # Preserve v26's deterministic ExportJson-first asset search order,
            # but constrain it to the user-selected root. Unlike basename-only
            # guessing, the source path is retained with its SHA-256.
            if not isinstance(name, str) or '..' in Path(name.replace('\\', '/')).parts:
                raise ValueError('素材Root外への相対参照は許可されません。')
            reference = source_viewer._find_export_asset(path.parent, name, root)
        except ValueError as exc:
            unresolved.append(name)
            warnings.append(f'{name}: {exc}')
            continue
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
                plist = read_plist(reference)
                plist_type = classify_plist(plist)
                typ = f'plist_{plist_type}'
                if plist_type == 'atlas':
                    embedded = plist.get('metadata', {}).get('textureImageData')
                    if not embedded:
                        for source in _collect_plist_sources(root, reference, plist.get('metadata', {})):
                            if not source.is_file():
                                rel = source.relative_to(root).as_posix()
                                unresolved.append(rel)
                                warnings.append(f'アトラス画像がありません: {rel}')
                            elif source not in seen:
                                if source.stat().st_size > MAX_IMAGE_BYTES:
                                    raise ValueError('画像容量の上限を超えています。')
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


def _numbers(value, count):
    if isinstance(value, str):
        values = [float(p) for p in re.findall(r'[-+]?(?:\d+\.?\d*|\.\d+)', value)]
    elif isinstance(value, (tuple, list)):
        values = [float(x) for x in value]
    else:
        raise ValueError('Frame座標形式が未対応です。')
    if len(values) != count:
        raise ValueError('Frame座標の要素数が一致しません。')
    return values


def extract_diagnostic_sprite(plist_path: Path, name: str):
    """Best-effort RGBA image for inspection; orientation requires Viewer regression."""
    from PIL import Image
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
        paths = _collect_plist_sources(root, plist_path, plist.get('metadata', {}))
        file = next((p for p in paths if p.is_file()), None)
        if file is None:
            raise ValueError('アトラス画像がありません。')
        if file.stat().st_size > MAX_IMAGE_BYTES:
            raise ValueError('アトラス画像が容量上限を超えています。')
        image = Image.open(file)
    with image:
        if image.width * image.height > MAX_PIXELS:
            raise ValueError('画像のピクセル数が上限を超えています。')
        image.load()
        atlas = image.convert('RGBA')
    rect = frame.get('frame', frame.get('textureRect'))
    if rect is None and all(k in frame for k in ('x','y','width','height')):
        rect = [frame['x'], frame['y'], frame['width'], frame['height']]
    x, y, w, h = (int(v) for v in _numbers(rect, 4))
    if min(x, y, w, h) < 0 or not w or not h or x + w > atlas.width or y + h > atlas.height:
        raise ValueError('Frame矩形が画像範囲外です。')
    cropped = atlas.crop((x, y, x + w, y + h))
    if frame.get('rotated', frame.get('textureRotated', False)):
        cropped = cropped.transpose(Image.Transpose.ROTATE_90)
    source_size = frame.get('sourceSize', frame.get('spriteSourceSize'))
    offset = frame.get('offset', frame.get('spriteOffset'))
    if source_size is not None and offset is not None:
        sw, sh = (int(v) for v in _numbers(source_size, 2))
        ox, oy = _numbers(offset, 2)
        if sw > 0 and sh > 0 and sw * sh <= MAX_PIXELS:
            expanded = Image.new('RGBA', (sw, sh))
            px = round((sw - cropped.width) / 2 + ox)
            py = round((sh - cropped.height) / 2 - oy)
            expanded.paste(cropped, (px, py))
            return expanded
    return cropped
