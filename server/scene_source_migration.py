"""Recover original plist references from legacy generated PNGs without guessing.

Only an exact restored RGBA match or a verified legacy content-address match
is eligible. Each scene is all-or-nothing;
ambiguous candidates require an explicit choice. No asset is created/deleted.
"""
from __future__ import annotations

import copy
import hashlib
import io
import json
import os
from pathlib import Path
from typing import Any

from PIL import Image
from engines.json_encoding import compact_json_bytes
from engines.motion.plist import load_atlas_document

from . import scene_logic
from .storage import MAX_READ, StorageError, atomic_write, read_bytes, safe_relative, sha256

GENERATED_NAMES = frozenset({'scene_generated', '.scene_generated'})
MAX_PIXELS = 16_777_216
LEGACY_ID_LENGTH = 32
SELECTION_REQUEST_LIMIT = 8_000_000


def _select_sources(requests):
    """Keep each request within the native bridge's duplicate-free JSON limit."""
    def send(payload):
        try:
            return scene_logic.call('select-generated-sources', b'[' + b','.join(payload) + b']')
        except ValueError as error:
            return [{'error': str(error)} for _ in payload]

    batch = []
    size = 2
    for request in requests:
        encoded = compact_json_bytes(request)
        if batch and size + len(encoded) + 1 > SELECTION_REQUEST_LIMIT:
            yield from send(batch)
            batch = []
            size = 2
        if len(encoded) + 2 > SELECTION_REQUEST_LIMIT:
            try:
                yield {'source': scene_logic.call('select-generated-source', encoded)}
            except ValueError as error:
                yield {'error': str(error)}
            continue
        size += len(encoded) + bool(batch)
        batch.append(encoded)
    if batch:
        yield from send(batch)


def _source_key(reference: str, record: dict, decoded=None):
    uv = None
    if 'uv' in record:
        raw = record['uv']
        keys = ('u0', 'v0', 'u1', 'v1')
        if not isinstance(raw, dict) or raw.keys() != set(keys) or any(
            type(raw[key]) not in (int, float, str) for key in keys
        ):
            raise ValueError('生成PNGのUVにはu0、v0、u1、v1の数値が必要です。')
        try:
            uv = {key: float(raw[key]) for key in keys}
        except (ValueError, OverflowError) as error:
            raise ValueError('生成PNGのUVの値が不正です。') from error
    try:
        size, digest = scene_logic.call('generated-source-identity', {
            'file': reference, 'uv': uv, 'decoded': decoded,
        })
    except ValueError as error:
        messages = {
            'PartialUv': '部分UVを持つ生成PNGは手動で元素材を指定してください。',
            'MissingLegacyIdentifier': '旧生成PNGがなく、旧SHA-256形式のファイル名でもありません。元plistとキーを手動指定してください。',
            'NotGeneratedPng': '生成PNG以外は自動変換できません。',
        }
        raise ValueError(messages.get(str(error), str(error))) from error
    return tuple(size) if size is not None else None, digest


def is_generated_path(value: object) -> bool:
    return isinstance(value, str) and any(
        part.isascii() and part.lower() in GENERATED_NAMES for part in value.replace('\\', '/').split('/'))


def generated_references(value: Any, label: str = '$'):
    """Find material references including nested show events and extension fields."""
    references = list(_material_references(value, label))
    for index in _generated_indices([path for _, path in references]):
        yield references[index]


def _generated_indices(paths: list[str | None]) -> list[int]:
    return scene_logic.call('generated-scene-references', paths) if paths else []


def _material_references(value: Any, label: str):
    if isinstance(value, dict):
        for key, child in value.items():
            location = f'{label}[{json.dumps(key, ensure_ascii=False)}]'
            if key in ('file', 'plist') and isinstance(child, str):
                yield location, child
            yield from _material_references(child, location)
    elif isinstance(value, list):
        for index, child in enumerate(value):
            yield from _material_references(child, f'{label}[{index}]')


def _image_records(doc: dict):
    """Only schema positions that accept plist source; windows remain file-only."""
    def escaped(value):
        return value.replace('~', '~0').replace('/', '~1')

    def widget(group, item, label, pointer):
        if not isinstance(item, dict):
            return
        if group == 'image':
            yield label, pointer, item
        elif group in ('button', 'toggle button'):
            states = item.get('state')
            if isinstance(states, dict):
                for key, record in states.items():
                    if isinstance(record, dict):
                        state_pointer = f'{pointer}/state/{escaped(key)}'
                        yield f'{label}.state.{key}', state_pointer, record
                        if group == 'button' and isinstance(record.get('repeat'), dict):
                            yield f'{label}.state.{key}.repeat', f'{state_pointer}/repeat', record['repeat']
                        layout = record.get('edge_layout')
                        if group == 'button' and isinstance(layout, dict) and layout.get('mode') == 'separate' and isinstance(layout.get('right'), dict):
                            yield (f'{label}.state.{key}.edge_layout.right',
                                   f'{state_pointer}/edge_layout/right', layout['right'])
        events = item.get('events')
        if isinstance(events, list):
            for i, event in enumerate(events):
                if isinstance(event, dict) and event.get('type') == 'show':
                    spec = event.get('asset')
                    if isinstance(spec, dict):
                        yield from widget(spec.get('group'), spec.get('data'),
                                          f'{label}.events[{i}].asset.data',
                                          f'{pointer}/events/{i}/asset/data')
    assets = doc.get('assets', {})
    if not isinstance(assets, dict):
        return
    ui = assets.get('ui', {})
    if isinstance(ui, dict):
        for group, items in ui.items():
            if isinstance(items, dict):
                for name, item in items.items():
                    yield from widget(group, item, f'ui.{group}.{name}',
                                      f'/assets/ui/{escaped(group)}/{escaped(name)}')


def _pixel_keys(image: Image.Image, *, legacy_header: bytes | None = None):
    if image.width * image.height > MAX_PIXELS:
        raise ValueError('画像の画素数が上限を超えています。')
    rgba = image if image.mode == 'RGBA' else image.convert('RGBA')
    pixels = rgba.tobytes()
    key = (rgba.size, hashlib.sha256(pixels).hexdigest())
    if legacy_header is None:
        return key, None
    legacy = hashlib.sha256(legacy_header)
    legacy.update(pixels)
    return key, (None, legacy.hexdigest()[:LEGACY_ID_LENGTH])


def _old_image(root: Path, reference: str, record: dict):
    # The two historically used directory names are accepted only for migration.
    normalized = reference.replace('\\', '/').removeprefix('./')
    path = safe_relative(root, normalized)
    if not path.is_file() and _generated_indices([normalized.split('/', 1)[0]]):
        # Legacy scene-relative imports are accepted only when a single in-root
        # location can be established. No basename or unrestricted search.
        alternatives = [safe_relative(root, prefix + '/' + normalized)
                        for prefix in ('assets', 'out/scene')]
        existing = [candidate for candidate in alternatives if candidate.is_file()]
        if len(existing) > 1:
            raise ValueError('旧生成PNGの相対Pathに複数の実体があります。元参照を明示してください。')
        if existing:
            path = existing[0]
    if path.exists() and not path.is_file():
        raise ValueError('旧生成PNGの参照先がファイルではありません。')
    if not path.is_file():
        raise FileNotFoundError('旧生成PNGが見つかりません。')
    if path.stat().st_size > MAX_READ:
        raise ValueError('旧生成PNGの容量が上限を超えています。')
    if path.suffix.lower() != '.png':
        raise ValueError('生成PNG以外は自動変換できません。')
    with Image.open(path) as decoded:
        if decoded.width * decoded.height > MAX_PIXELS:
            raise ValueError('生成PNGが大きすぎます。')
        (size, digest), _ = _pixel_keys(decoded)
        return _source_key(reference, record, {'size': size, 'sha256': digest})


def _missing_image_key(reference: str, record: dict):
    """The old generated_sprite_png used SHA256(size prefix + restored RGBA)[:32].

    No arbitrary filename or approximate match is accepted. Without the old
    image we conservatively require an explicitly full UV (or no UV).
    """
    return _source_key(reference, record)


def _plist_paths(root: Path):
    assets = safe_relative(root, 'assets/.scan_anchor').parent
    def fail(error):
        raise error
    for folder, dirs, files in os.walk(assets, followlinks=False, onerror=fail):
        base = Path(folder)
        dirs[:] = sorted(d for d in dirs if not d.startswith('.') and not is_generated_path(d)
                         and not (base / d).is_symlink())
        for name in sorted(files):
            path = base / name
            if path.suffix.lower() == '.plist' and not name.startswith('.') and not path.is_symlink():
                yield path


def _candidates(root: Path, wanted: set):
    from . import bridge
    from .scene_render import _load_source_atlas
    by_key = {key: [] for key in wanted}
    sizes = {key[0] for key in wanted if key[0] is not None}
    legacy_ids = {key[1] for key in wanted if key[0] is None}
    legacy_headers = {}
    warnings = []
    if not wanted:
        return by_key, warnings
    for path in _plist_paths(root):
        relative = path.relative_to(root).as_posix()
        try:
            # Check frame sizes before decoding a potentially very large atlas.
            # Particle plists have no frame keys and cannot be migration targets.
            if path.stat().st_size > MAX_READ:
                raise ValueError('plistの容量が上限を超えています。')
            decoded = load_atlas_document(io.BytesIO(read_bytes(root, relative)))
            data, _, kind = decoded
            if kind != 'atlas':
                continue
            geometry = bridge.viewer_core.prepare_atlas_geometry(data['frames'])
            warnings.extend(f'{relative}: {message}' for message in geometry.warnings)
            relevant = bool(legacy_ids)
            for name, frame in geometry.parsed:
                if isinstance(frame, Exception):
                    warnings.append(f'{relative} / {name}: {frame}')
                else:
                    relevant |= (frame.source_width, frame.source_height) in sizes
            if not relevant:
                continue
            atlas = _load_source_atlas(root, path, decoded=decoded, geometry=geometry)
            if legacy_ids:
                unknown_sizes = sorted({
                    (frame.source_width, frame.source_height) for frame in atlas.frames
                    if (frame.source_width, frame.source_height) not in legacy_headers
                    and frame.source_width * frame.source_height <= MAX_PIXELS
                })
                if unknown_sizes:
                    headers = scene_logic.call('generated-rgba-headers', unknown_sizes)
                    legacy_headers.update(
                        (size, header.encode('ascii')) for size, header in zip(unknown_sizes, headers, strict=True)
                    )
            for frame in atlas.frames:
                if not legacy_ids and (frame.source_width, frame.source_height) not in sizes:
                    continue
                try:
                    if frame.source_width * frame.source_height > MAX_PIXELS:
                        raise ValueError('画像の画素数が上限を超えています。')
                    image = bridge.viewer_core.extract_sprite(atlas.image, frame)
                    header = legacy_headers[image.size] if legacy_ids else None
                    key, legacy_key = _pixel_keys(image, legacy_header=header)
                except (OSError, ValueError) as exc:
                    warnings.append(f'{relative} / {frame.name}: {exc}')
                    continue
                for candidate_key in (key, legacy_key):
                    if candidate_key in by_key:
                        by_key[candidate_key].append({
                            'source': {'type': 'plist_sprite', 'plist': './' + relative,
                                       'sprite': frame.name,
                                       'texture': 'embedded' if atlas.texture_path == atlas.plist_path else 'external'},
                            'size': key[0], 'sha256': key[1],
                            'legacy': legacy_key[1] if legacy_key is not None else None,
                        })
            # A malformed frame may have been dropped by the loader.
            if atlas.warnings:
                warnings.extend(f'{relative}: {message}' for message in atlas.warnings if f'{relative}: {message}' not in warnings)
        except (OSError, ValueError, TypeError, KeyError, SyntaxError, OverflowError, Image.DecompressionBombError) as exc:
            warnings.append(f'{relative}: {exc}')
    return by_key, warnings


def build_plan(root: Path, choices: dict | None = None) -> tuple[dict, list]:
    """Preview all top-level authored scene files; return report and private writes."""
    from . import bridge
    from .scene_migration import upgrade_scene
    from .scene_uv import document_uv_errors
    from .native_bridge import _json_bytes
    root = root.resolve(strict=True)
    choices = {} if choices is None else choices
    if not isinstance(choices, dict):
        raise ValueError('選択内容はObjectで指定してください。')
    folder = safe_relative(root, 'out/scene/.scan_anchor').parent
    scenes = []
    wanted = set()
    reports = []
    pixel_cache = {}
    for path in sorted(folder.iterdir()) if folder.is_dir() else []:
        if path.suffix.lower() != '.json' or path.name.startswith('.') or path.stem == 'scene_index':
            continue
        relative = path.relative_to(root).as_posix()
        try:
            raw = read_bytes(root, relative)
            doc = bridge.parse_json(raw)
            if not list(generated_references(doc)):
                reports.append({'path': relative, 'status': 'unchanged', 'references': [], 'errors': [], 'sha256': sha256(raw)})
                continue
            upgraded, _ = upgrade_scene(copy.deepcopy(doc))
            refs = []
            errors = []
            records = list(_image_records(upgraded))
            paths = [record.get('file') for _, _, record in records]
            for index in _generated_indices([path if isinstance(path, str) else None for path in paths]):
                label, pointer, record = records[index]
                reference = record['file']
                entry = {'label': label, 'file': reference, 'candidates': []}
                try:
                    if 'source' in record:
                        raise ValueError('sourceとfileが混在しています。')
                    cache_key = (reference, json.dumps(record.get('uv'), sort_keys=True), 'uv' in record)
                    if cache_key not in pixel_cache:
                        try:
                            pixel_cache[cache_key] = _old_image(root, reference, record)
                        except FileNotFoundError:
                            pixel_cache[cache_key] = _missing_image_key(reference, record)
                    key = pixel_cache[cache_key]
                    wanted.add(key)
                    if key[0] is None:
                        entry['match_method'] = 'legacy_filename_sha256'
                        entry['legacy_identifier'] = key[1]
                    else:
                        entry['match_method'] = 'rgba_sha256'
                        entry['pixel_sha256'] = key[1]
                    refs.append((entry, pointer, key))
                except (OSError, ValueError, TypeError, Image.DecompressionBombError) as exc:
                    entry['error'] = str(exc)
                    refs.append((entry, pointer, None))
            scenes.append((relative, raw, upgraded, refs, errors))
        except (OSError, ValueError, TypeError) as exc:
            reports.append({'path': relative, 'status': 'blocked', 'references': [], 'errors': [str(exc)]})
    candidates, warnings = _candidates(root, wanted)
    writes = []
    for relative, raw, doc, refs, errors in scenes:
        replacements = {}
        selections = []
        for entry, pointer, key in refs:
            if key is None:
                selections.append((entry, pointer, None))
                continue
            matches = candidates[key]
            entry['candidates'] = [match['source'] for match in matches]
            # Mapping is keyed by old file reference; same pixels can have multiple identities.
            entry['choice_key'] = json.dumps([relative, entry['label']], ensure_ascii=False, separators=(',', ':'))
            choice = choices.get(entry['choice_key'], choices.get(entry['file']))
            selections.append((entry, pointer, {'key': key, 'candidates': matches, 'choice': choice}))
        results = iter(_select_sources(request for _, _, request in selections if request is not None))
        for entry, pointer, request in selections:
            if request is None:
                errors.append(f'{entry["label"]}: {entry["error"]}')
                continue
            result = next(results)
            if 'error' in result:
                error = result['error']
                key, matches = request['key'], request['candidates']
                if str(error) in ('NoCandidate', 'InvalidChoice') and not matches:
                    entry['error'] = '旧ファイル名のSHA-256に一致する元素材なし' if key[0] is None else '一致候補なし'
                elif str(error) in ('AmbiguousCandidate', 'InvalidChoice'):
                    entry['error'] = '一致候補が複数または選択が不正です。元plistとキーを明示してください。'
                else:
                    entry['error'] = str(error)
                errors.append(f'{entry["label"]}: {entry["error"]}')
                continue
            selected = result['source']
            entry['selected'] = selected
            replacements[pointer] = {'file': entry['file'], 'source': selected}
        if not errors:
            try:
                # Compact JSON escapes newlines inside strings. The separator
                # lets SceneLogic enforce the two input limits independently.
                request = b'\n'.join((compact_json_bytes(doc), compact_json_bytes(replacements)))
                doc = scene_logic.call('rewrite-generated-sources', request)
            except ValueError as error:
                errors.append(f'生成素材の参照を変換できません: {error}')
        if not errors:
            errors.extend(f['message'] for f in bridge.validate_scene(doc) if f['severity'] == 'error')
            errors.extend(document_uv_errors(root, doc))
        report = {'path': relative, 'status': 'blocked' if errors else 'ready',
                  'references': [entry for entry, _, _ in refs], 'errors': errors, 'sha256': sha256(raw)}
        if not errors:
            encoded = _json_bytes(doc)
            report['output_sha256'] = sha256(encoded)
            writes.append((relative, sha256(raw), encoded))
        reports.append(report)
    reports.sort(key=lambda r: r['path'])
    report = {'scenes': reports, 'scan_warnings': warnings, 'ready': len(writes),
              'blocked': sum(r['status'] == 'blocked' for r in reports),
              'unchanged': sum(r['status'] == 'unchanged' for r in reports)}
    report['plan_sha256'] = sha256(json.dumps(report, ensure_ascii=False, sort_keys=True).encode('utf-8'))
    return report, writes


def migrate(root: Path, *, choices: dict | None = None, expected_plan: str | None = None) -> dict:
    report, writes = build_plan(root, choices)
    if expected_plan is None:
        return report
    if report['plan_sha256'] != expected_plan:
        raise StorageError('確認後にSceneまたは素材が変更されました。再確認してください。')
    saved, failed = [], []
    for path, original_hash, encoded in writes:
        try:
            saved.append(atomic_write(root, path, encoded, expected_hash=original_hash, overwrite=True))
        except (OSError, ValueError) as exc:
            failed.append({'path': path, 'error': str(exc)})
    return {**report, 'saved': saved, 'failed': failed}
