"""UI-independent adapters to the *provided* local Python domain libraries."""
from __future__ import annotations

from .scene_validation.assets import AssetChecks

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

    checks = AssetChecks(issues)
    report = checks.report

    if not isinstance(document, dict):
        return [{'severity': 'error', 'message': 'SceneはJSONオブジェクトで指定してください。'}]
    from .scene_documents import generated_references
    for label, path in generated_references(document):
        report('error', f'{label}: 生成素材は使用できません。元素材を指定してください: {path}')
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
    kinds = {'image', 'button', 'toggle button', 'window', 'animation'}
    checks.registry(document, assets, ui, kinds)
    checks.buttons(document)
    checks.validate_sources()
    from .scene_text import document_text_errors
    for message in document_text_errors(document):
        report('error', message)
    from .scene_features import validate_interactions
    issues.extend(validate_interactions(document))
    if any(group not in kinds for group in ui):
        report('warning', '未対応のWidget種類が含まれています。編集前に内容を確認してください。')
    return issues
