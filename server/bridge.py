"""UI-independent adapters to the *provided* local Python domain libraries."""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes

import json
from threading import RLock
from collections import OrderedDict
import math
from pathlib import Path
from typing import Any

from .storage import StorageError, hash_files_at
from .asset_dictionary import hash_file
from .motion_authoring import new_motion_project, motion_summary, update_motion

from engines.motion import core as motion_core, assets as motion_assets
from engines.motion.animation import viewer_core

MAX_DEPTH = 64


def parse_json(raw: bytes) -> dict:
    if len(raw) > 12_000_000:
        raise ValueError('JSONの容量が上限を超えています。')
    def duplicate_free(pairs):
        d = {}
        for key, value in pairs:
            if key in d: raise ValueError(f'JSON内に重複キーがあります: {key}')
            d[key] = value
        return d
    result = json.loads(raw.decode('utf-8-sig'), object_pairs_hook=duplicate_free,
                        parse_constant=lambda x: (_ for _ in ()).throw(ValueError('非有限数は使用できません。')))
    def check(obj, level=0):
        if level > MAX_DEPTH: raise ValueError('JSONの階層が深すぎます。')
        if isinstance(obj, dict):
            if len(obj)>100000: raise ValueError('JSONの項目数が多すぎます。')
            for k,v in obj.items(): check(v,level+1)
        elif isinstance(obj,list):
            if len(obj)>100000: raise ValueError('JSONの項目数が多すぎます。')
            for v in obj:check(v,level+1)
        elif isinstance(obj,float) and not math.isfinite(obj):
            raise ValueError('有限数を指定してください。')
    check(result)
    if not isinstance(result, dict): raise ValueError('JSONの最上位はオブジェクトが必要です。')
    return result


def inspect_exportjson(path: Path, root: Path) -> dict:
    _, asset, warnings=motion_assets.load_asset(path,root)
    return {'armatures':asset.get('armatures',{}),'warnings':warnings,
            'references':asset.get('dependencies',[])}


_MODEL_CACHE: OrderedDict[tuple, tuple] = OrderedDict()
_MODEL_LOCK = RLock()
_MODEL_LIMIT = 3


def animation_dependency_signature(paths: tuple[Path, ...]) -> tuple[tuple[str, int, str | None], ...]:
    observations = {}
    files = {}
    for path in dict.fromkeys(paths):
        try:
            stat = path.stat()
            if path.is_dir():
                observations[path] = (stat.st_mtime_ns, None)
            else:
                files.setdefault(path.parent, []).append(path)
                observations[path] = (0, None)
        except FileNotFoundError:
            observations[path] = (-1, None)
    for parent, group in files.items():
        if len(group) == 1:
            path = group[0]
            observations[path] = (0, hash_file(path, stable=True))
        else:
            hashes = hash_files_at(parent, [path.name for path in group])
            for path in group:
                observations[path] = (0, hashes[path.name])
    return tuple((str(path), stamp, digest) for path, (stamp, digest) in observations.items())


def same_animation_revision(previous: tuple, current: tuple) -> bool:
    if previous == current:
        return True
    if not previous or not current or previous[0][0] != current[0][0]:
        return False

    def group(signature):
        return (
            {path: modified for path, modified, digest in signature if digest is None},
            {'source': signature[0][2], 'materials': {
                path: digest for path, _, digest in signature[1:] if digest is not None
            }},
        )

    previous_watch, before = group(previous)
    current_watch, after = group(current)
    # Directory changes and missing files can change which paths resolve.
    if previous_watch != current_watch or not before['source'] or not after['source']:
        return False
    from . import scene_logic
    return scene_logic.call('compare-animation-revisions', [before, after]) == 'unchanged'


def armature_files(path, model):
    return tuple(dict.fromkeys((path, *model.loaded_plists, *model.loaded_images,
                               *model.loaded_particle_plists, *sorted(model.observed_files))))


def _cached_model(path: Path, root: Path, armature: str, *, scene: bool = False, with_signature=False):
    """Bounded cache; invalidated if ExportJson or loaded plist/image changes."""
    key = (str(path), str(root), armature, scene)
    with _MODEL_LOCK:
        if key in _MODEL_CACHE:
            model, fingerprints, deps = _MODEL_CACHE[key]
            try:
                current = animation_dependency_signature(deps)
                if same_animation_revision(fingerprints, current):
                    _MODEL_CACHE[key] = (model, current, deps)
                    _MODEL_CACHE.move_to_end(key)
                    return (model, current) if with_signature else model
            except OSError:
                pass
            del _MODEL_CACHE[key]
        source, = animation_dependency_signature((path,))
        model = viewer_core.parse_exportjson(path, armature_name=armature or None,
                                             expected_digest=source[2])
        viewer_core.resolve_armature_images(model, allowed_root=root, scene_assets=root if scene else None)
        deps = (*armature_files(path, model), *sorted(model.search_dirs))
        fingerprints = animation_dependency_signature(deps)
        if not same_animation_revision((source,), fingerprints[:1]):
            raise ValueError('読み込み中に ExportJson が変更されました。')
        _MODEL_CACHE[key] = (model, fingerprints, deps)
        if len(_MODEL_CACHE) > _MODEL_LIMIT:
            _MODEL_CACHE.popitem(last=False)
        return (model, fingerprints) if with_signature else model


def preview_motion(path: Path, root: Path, armature: str, motion: str, frame: int, width: int=460,height: int=360) -> bytes:
    if not 0<=frame<=100_000 or width*height>900_000:
        raise ValueError('プレビュー範囲を確認してください。')
    model=_cached_model(path, root, armature)
    movement=next((m for m in model.movements if m.name==motion),None)
    if movement is None and not motion:
        movement = next((m for m in model.movements if m.name == 'wait'), None)
        if movement is None:
            movement = next(iter(model.movements), None)
    if movement is None: raise ValueError('指定したMotionが素材にありません。')
    actual_frame=min(frame,movement.duration-1)
    from . import gpu_preview
    draws = viewer_core.armature_bone_draws(model, movement, [actual_frame])[actual_frame]
    items=viewer_core.compose_pose(model,movement,actual_frame,bone_draws=draws)
    image=gpu_preview.render(items,width,height)
    if image is None:
        image,_=viewer_core.render_armature(model,movement,actual_frame,width,height,1.0,(0,0),bone_draws=draws)
    from .raster_bridge import encode_png
    return encode_png(image)


def inspect_atlas(path: Path) -> dict:
    atlas=viewer_core.load_atlas(path)
    return {'frames':[{'name':f.name,'width':f.source_width,'height':f.source_height,
                       'x':f.x,'y':f.y,'packed_width':f.packed_width,'packed_height':f.packed_height,
                       'trim':[f.trim_x,f.trim_y], 'rotated':f.rotated} for f in atlas.frames],
            'warnings':list(atlas.warnings),'image_size':atlas.image.size,
            'texture':atlas.texture_path.name,
            'texture_mode':'embedded' if atlas.texture_path == atlas.plist_path else 'external'}



def atlas_png(path: Path) -> bytes:
    atlas=viewer_core.load_atlas(path)
    image=atlas.image
    if image.width*image.height>40_000_000:
        raise ValueError('画像の画素数が上限を超えています。')
    from .raster_bridge import encode_png, resize
    return encode_png(resize(image, (2400, 2400), cubic=True, thumbnail=True))

def sprite_png(path: Path, name: str, max_side: int=420) -> bytes:
    from .scene_atlas import restore_sprite
    atlas=viewer_core.load_atlas(path)
    frame=next((f for f in atlas.frames if f.name==name),None)
    if frame is None:raise ValueError('スプライトが見つかりません。')
    image=restore_sprite(atlas.image,frame)
    from .raster_bridge import encode_png, resize
    return encode_png(resize(image, (max_side, max_side), cubic=True, thumbnail=True))


def quest_serialize(document: dict) -> tuple[bytes,list[dict]]:
    from . import tools_core
    result = tools_core.call('quest.editor_save', {'document': document})
    return result['json'].encode('utf-8'), result['findings']


def scene_entries(document: dict) -> list[dict]:
    root=document.get('assets',{})
    if not isinstance(root,dict):return []
    ui=root.get('ui',{})
    if not isinstance(ui,dict):return []
    groups={**ui,'animation':root.get('animation',{})}
    result=[]
    for group,objects in groups.items():
        if not isinstance(objects,dict): continue
        for name,item in objects.items():
            if not isinstance(item,dict): continue
            result.append({'key':f'{group}/{name}','group':group,'name':name,
                           'x':item.get('px',0),'y':item.get('py',0),
                           'sx':item.get('sx',1),'sy':item.get('sy',1),
                           'rotate':item.get('rotate',0),
                           'file':item.get('file',item.get('source',''))})
    return result


def validate_scene(document: dict) -> list[dict]:
    """Validate the Scene v2 subset supported by the current native editor.

    A valid scene has uniquely identifiable assets and safe references. Unknown
    fields are preserved rather than discarded, and may require manual review.
    This is deliberately not presented as complete Scene v52 validation.
    """
    issues: list[dict] = []

    def report(level: str, message: str) -> None:
        issues.append({'severity': level, 'message': message})

    if not isinstance(document, dict):
        return [{'severity': 'error', 'message': 'SceneはJSONオブジェクトで指定してください。'}]
    from .scene_source_migration import generated_references
    for label, path in generated_references(document):
        report('error', f'{label}: 生成素材は使用できません。Scene素材参照変換を実行してください: {path}')
    if type(document.get('version')) is not int or document['version'] != 2:
        report('error', 'Scene version 2が必要です。')
    scene = document.get('scene')
    from .scene_documents import SCENE_NAME_FORMAT, valid_scene_name
    if not valid_scene_name(scene):
        report('error', f'シーン名は{SCENE_NAME_FORMAT}が必要です。')
    assets = document.get('assets')
    if not isinstance(assets, dict):
        report('error', 'assetsがありません。')
        return issues
    ui = assets.get('ui')
    if not isinstance(ui, dict):
        report('error', 'assets.uiがありません。')
        return issues
    for group in ('image', 'button'):
        if not isinstance(ui.get(group), dict):
            report('error', f'assets.ui.{group}はオブジェクトが必要です。')
    refs: set[str] = set()
    keys: list[str] = []
    kinds = {'image', 'button', 'toggle button', 'window', 'animation'}
    path_checks = []
    image_checks = []
    toggle_checks = []

    def original_path(path, name):
        if not isinstance(path, str) or not path.startswith('./assets/') or len(path) > 4096:
            report('error', f'{name}: 素材は ./assets/ 配下を指定してください。')
            return False
        return True

    def image_ref(item: dict, name: str) -> None:
        source = item.get('source')
        path = source.get('plist') if isinstance(source, dict) else item.get('file')
        if not original_path(path, name):
            return
        image = {key: item[key] for key in ('file', 'source', 'uv') if key in item}
        try:
            compact_json_bytes(image)
        except (ValueError, RecursionError):
            report('error', f'{name}: 画像設定をJSONで表現できません。')
        else:
            image_checks.append((name, image))

    def widget_fields(group, record, ref):
        for key, default in (('px', 0), ('py', 0), ('sx', 1), ('sy', 1), ('rotate', 0)):
            number = record.get(key, default)
            if type(number) not in (float, int) or not math.isfinite(number) or abs(number) > 1e6:
                report('error', f'{ref}: {key}は有効な数値で指定してください。')
            elif key in ('sx', 'sy') and not 0.02 <= number <= 32.0:
                report('error', f'{ref}: {key}は0.02〜32の倍率で指定してください。')
        from .scene_isometric import validate_image_isometric
        for message in validate_image_isometric(record, ref, group == 'image'):
            report('error', message)
        for flip_key in ('flip_x', 'flip_y'):
            if flip_key in record and type(record[flip_key]) is not bool:
                report('error', f'{ref}: {flip_key}は真偽値で指定してください。')
        if group in ('button', 'toggle button'):
            states = record.get('state')
            required = ('idle', 'on push') if group == 'button' else ('off', 'on')
            if not isinstance(states, dict) or any(not isinstance(states.get(k), dict) for k in required):
                report('error', f'{ref}: 状態別画像が不足しています。')
            else:
                for key in required:
                    image_ref(states[key], f'{ref}.{key}')
                if group == 'toggle button':
                    appearance = {'state': states}
                    try:
                        compact_json_bytes(appearance)
                    except (ValueError, RecursionError):
                        report('error', f'{ref}: 状態別画像をJSONで表現できません。')
                    else:
                        toggle_checks.append((ref, appearance))
        elif group == 'animation':
            path = record.get('file')
            if original_path(path, ref):
                path_checks.append((ref, path))
            if 'source' in record:
                report('error', f'{ref}: アニメーション素材はfileで指定してください。')
            if not isinstance(record.get('key'), str) or not record['key']:
                report('error', f'{ref}: Motion名が指定されていません。')
        else:
            image_ref(record, ref)
            if group == 'window':
                size, slices = record.get('size'), record.get('slice')
                if not isinstance(size, dict) or not isinstance(slices, dict):
                    report('error', f'{ref}: スライス画像のサイズと分割幅が必要です。')
                else:
                    for key in ('width', 'height'):
                        if type(size.get(key)) not in (int, float) or not 1 <= size[key] <= 8192:
                            report('error', f'{ref}: {key}の値が不正です。')
                    for key in ('left', 'right', 'top', 'bottom'):
                        if type(slices.get(key)) not in (int, float) or not 0 <= slices[key] <= 8192:
                            report('error', f'{ref}: 分割幅{key}が不正です。')

    for group in kinds:
        entries = assets.get('animation') if group == 'animation' else ui.get(group, {})
        if entries is None and group != 'animation':
            continue
        if not isinstance(entries, dict):
            report('error', f'{group}の要素一覧が不正です。')
            continue
        if len(entries) > 20000:
            report('error', f'{group}の要素数が多すぎます。')
            continue
        for name, record in entries.items():
            ref = ('animation.' if group == 'animation' else 'ui.' + group + '.') + name
            refs.add(ref)
            keys.append(ref)
            if not isinstance(record, dict) or not isinstance(name, str) or not name:
                report('error', f'{ref}: 要素の形式が不正です。')
                continue
            widget_fields(group, record, ref)
    from .scene_features import iter_scene_widgets
    for reference, group, record, depth in iter_scene_widgets(document):
        if depth:
            widget_fields(group, record, reference)
    for ref in ('background', 'bgm', 'se'):
        elements = assets.get(ref, {})
        if not isinstance(elements, dict):
            report('error', f'assets.{ref}の形式が不正です。')
            continue
        for key, entry in elements.items():
            refs.add(ref + '.' + key)
            if ref in ('bgm', 'se'):
                from .scene_features import SCENE_NAME
                if not SCENE_NAME.fullmatch(key) or not isinstance(entry, dict) or set(entry) != {'file'}:
                    report('error', f'{ref}.{key}: 音声登録は識別名とfileのみのObjectが必要です。')
                    continue
                path = entry['file']
                if not isinstance(path, str) or not path.startswith('./assets/') or len(path) > 4096:
                    report('error', f'{ref}.{key}: 音源は ./assets/ 配下を指定してください。')
                    continue
                if not path.lower().endswith(('.wav', '.mp3', '.ogg', '.hca')):
                    report('error', f'{ref}.{key}: Scene音源はWAV/MP3/OGG/HCAが必要です。')
                path_checks.append((f'{ref}.{key}', path))
        if ref == 'background' and 'main' in elements and isinstance(elements['main'], dict):
            image_ref(elements['main'], 'background.main')
    ordering = document.get('asset_order')
    if ordering is not None:
        if (not isinstance(ordering, list) or any(not isinstance(x, str) for x in ordering)
            or len(ordering) != len(set(ordering)) or set(ordering) != set(keys)):
            report('error', 'asset_orderが要素と一致していません（欠落または重複）。')
    for label in ('critical', 'prefetch'):
        records = document.get(label, [])
        if not isinstance(records, list) or any(not isinstance(x, str) for x in records):
            report('error', f'{label}はアセット参照の配列で指定してください。')
        elif len(records) != len(set(records)) or any(x not in refs for x in records):
            report('error', f'{label}に重複・存在しない参照があります。')
    from .scene_buttons import appearance_errors, iter_buttons, STATE_KEYS
    button_appearances = []
    for label, record in iter_buttons(document):
        issues_before = len(issues)
        for message in appearance_errors(record):
            report('error', f'{label}: {message}')
        states = record.get('state')
        if isinstance(states, dict):
            for key in STATE_KEYS:
                part = states.get(key)
                if not isinstance(part, dict):
                    continue
                if isinstance(part.get('repeat'), dict):
                    image_ref(part['repeat'], f'{label}.{key}.repeat')
                layout = part.get('edge_layout')
                if isinstance(layout, dict) and layout.get('mode') == 'separate' and isinstance(layout.get('right'), dict):
                    image_ref(layout['right'], f'{label}.{key}.edge_layout.right')
        if len(issues) == issues_before:
            appearance = {key: record[key] for key in ('state', 'repeat_width', 'press_scale')
                          if key in record}
            try:
                compact_json_bytes(appearance)
            except (ValueError, RecursionError):
                report('error', f'{label}: 状態別画像をJSONで表現できません。')
            else:
                button_appearances.append((label, appearance))
    if button_appearances:
        from . import scene_logic
        for start in range(0, len(button_appearances), 256):
            batch = button_appearances[start:start + 256]
            for label, reason in scene_logic.call('button-appearance-issues', batch):
                report('error', f'{label}: ボタンの画像設定が不正です。({reason})')
    if toggle_checks:
        from . import scene_logic
        for start in range(0, len(toggle_checks), 256):
            for ref, reason in scene_logic.call('toggle-appearance-issues', toggle_checks[start:start + 256]):
                report('error', f'{ref}: トグルの画像設定が不正です。({reason})')
    if image_checks:
        from . import scene_logic
        for start in range(0, len(image_checks), 256):
            batch = image_checks[start:start + 256]
            errors = scene_logic.call('scene-image-source-errors', [item for _, item in batch])
            if len(errors) != len(batch):
                raise ValueError('画像設定の検証結果の件数が一致しません。')
            for (name, _), error in zip(batch, errors):
                if error:
                    report('error', f'{name}: 画像設定が不正です。({error})')
    from .paths import scene_asset_path_errors
    path_errors = scene_asset_path_errors(path for _, path in path_checks)
    for label, path in path_checks:
        if (error := path_errors.get(path)) and error != 'Generated':
            report('error', f'{label}: 素材Pathが不正または予約領域です: {path!r} ({error})')
    from .scene_text import document_text_errors
    for message in document_text_errors(document):
        report('error', message)
    from .scene_features import validate_interactions
    issues.extend(validate_interactions(document))
    if any(group not in kinds for group in ui):
        report('warning', '未対応のWidget種類が含まれています。編集前に内容を確認してください。')
    return issues
