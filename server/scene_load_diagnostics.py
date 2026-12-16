"""Check local files identified by the shared Scene load plan."""
from __future__ import annotations

from io import BytesIO
from pathlib import Path
from typing import NamedTuple

from PIL import Image

from engines.motion.animation.viewer_core import MAX_TEXTURE_PIXELS, _inflate_embedded_texture
from engines.motion.exportjson import read_runtime_exportjson_references, resolve_dependencies
from engines.motion.plist import choose_atlas_texture, inspect_scene_atlas, particle_texture_file

from .paths import scene_asset_path, scene_material_paths
from .scene_logic import call
from .storage import safe_relative


def resource_findings(root: Path, document: dict) -> list[dict[str, str]]:
    try:
        result = {'Ok': call('scene-load-checks', document)}
    except ValueError as error:
        result = {'Err': str(error)}
    findings, _ = planned_resource_findings(root, document, result)
    return findings


def planned_resource_findings(root: Path, document: dict, result: dict) -> tuple[list[dict[str, str]], dict | None]:
    if (failure := result.get('Err')) is not None:
        return [{'severity': 'warning', 'message': f'ゲーム用の素材ロード計画を作成できませんでした。 {failure}'}], None
    diagnostics = result['Ok']

    findings = []
    checked = {}
    inspected = {}
    assets = root.resolve() / 'assets'
    if issue := diagnostics['transition_issue']:
        findings.append({
            'severity': 'warning',
            'message': f"ゲーム用の遷移設定を検証できませんでした。{issue['reference']}: {issue['reason']}",
        })
    for issue in diagnostics['dependency_issues']:
        findings.append({
            'severity': 'warning',
            'message': f'ゲーム用の素材設定に問題があります。 {issue}',
        })
    resources = diagnostics['resources']
    paths = list(dict.fromkeys(check['path'] for check in resources))
    try:
        resolved_paths = scene_material_paths(root, paths)
    except (ValueError, OSError) as error:
        resolved_paths = dict.fromkeys(paths, {'error': str(error)})
    for check in resources:
        relative = f"assets/{check['path']}"
        purpose = '初期表示' if check['required'] else '先読み'
        prefetch = set(check.get('prefetch_references', ()))
        references = ', '.join(f'{ref}（先読み）' if ref in prefetch else ref
                               for ref in check['references'])
        try:
            resolved = resolved_paths[check['path']]
            if 'error' in resolved:
                raise ValueError(resolved['error'])
            actual = f"assets/{resolved['path']}" if 'path' in resolved else relative
            path = safe_relative(root, actual, must_exist=True)
        except (ValueError, OSError) as error:
            inspected[check['path']] = {'ready': False, 'dependencies': []}
            findings.append({
                'severity': 'warning',
                'message': f'ゲームの{purpose}に使う素材を確認できませんでした。 {relative} ({references}) {error}',
            })
            continue
        resource = _resource_check(root, path, checked)
        outcome = _inspection_outcome(assets, resource)
        inspected[check['path']] = outcome
        if resource.error is not None:
            findings.append({
                'severity': 'warning',
                'message': f'ゲームの{purpose}に使う素材の形式または依存先に問題があります。 {relative} ({references}) {resource.error}',
            })
            continue
        for sprite, bindings in check.get('sprites', {}).items():
            if sprite not in resource.frames:
                outcome.setdefault('failed_bindings', []).extend(bindings)
                findings.append({
                    'severity': 'warning',
                    'message': f'アトラスにスプライトがありません。 {relative} ({", ".join(bindings)}) {sprite}',
                })
        for mode, bindings in check.get('texture_storage', {}).items():
            if resource.storage is not None and mode != resource.storage:
                outcome.setdefault('failed_bindings', []).extend(bindings)
                findings.append({
                    'severity': 'warning',
                    'message': f'アトラスのテクスチャ格納形式が指定と一致しません。 {relative} ({", ".join(bindings)}) {mode} / {resource.storage}',
                })
    for path, resource in checked.items():
        inspected.setdefault(path.relative_to(assets).as_posix(), _inspection_outcome(assets, resource))
    try:
        readiness = call('scene-load-results', {'document': document, 'files': inspected})
    except ValueError as error:
        findings.append({'severity': 'warning', 'message': f'ゲーム用の素材ロード結果を検証できませんでした。 {error}'})
        readiness = None
    return findings, readiness


def _inspection_outcome(assets: Path, resource: ResourceCheck) -> dict:
    return {'ready': resource.error is None,
            'dependencies': [path.relative_to(assets).as_posix() for path in resource.dependencies]}


class ResourceCheck(NamedTuple):
    error: str | None
    frames: set[str]
    storage: str | None = None
    image_size: tuple[int, int] | None = None
    dependencies: tuple[Path, ...] = ()


IMAGE_FORMATS = {'.png': 'PNG', '.jpg': 'JPEG'}


def _resource_check(root: Path, path: Path, checked: dict[Path, ResourceCheck]) -> ResourceCheck:
    if path not in checked:
        frames: set[str] = set()
        dependencies: list[Path] = []
        try:
            if path.suffix.lower() in IMAGE_FORMATS:
                result = ResourceCheck(None, frames, image_size=_image_dimensions(path))
            else:
                storage = _validate_structured_resource(root, path, checked, frames, dependencies)
                result = ResourceCheck(None, frames, storage, dependencies=tuple(dependencies))
        except (ValueError, OSError) as error:
            result = ResourceCheck(str(error), frames, dependencies=tuple(dependencies))
        checked[path] = result
    return checked[path]


def _validate_structured_resource(root: Path, path: Path, checked: dict[Path, ResourceCheck],
                                  frames: set[str], dependencies: list[Path]) -> str | None:
    suffix = path.suffix.lower()
    if suffix == '.exportjson':
        references = list(dict.fromkeys(read_runtime_exportjson_references(path)))
        resolved = resolve_dependencies(path.parent, references, root / 'assets', runtime=True)
        missing = [reference for reference, material in zip(references, resolved) if material is None]
        if missing:
            raise ValueError('ExportJson の参照先が見つかりません。 ' + ', '.join(missing))
        for material in dict.fromkeys(resolved):
            relative = scene_asset_path('./' + material.relative_to(root.resolve()).as_posix(), runtime=True)
            dependency = safe_relative(root, relative, must_exist=True)
            if dependency.suffix.lower() == '.plist' or dependency.suffix.lower() in IMAGE_FORMATS:
                dependencies.append(dependency)
                error = _resource_check(root, dependency, checked).error
                if error is not None:
                    raise ValueError(f'{relative}: {error}')
    elif suffix == '.plist':
        with path.open('rb') as source:
            atlas = inspect_scene_atlas(source)
        document, embedded, kind = atlas.decoded
        frames.update(atlas.frame_names)
        if not isinstance(document, dict):
            raise ValueError('Scene の plist は辞書をルートに指定してください。')
        if kind == 'particle':
            embedded_image = document.get('textureImageData')
            if isinstance(embedded_image, bytes) and embedded_image:
                _embedded_image_dimensions(embedded_image)
                return None
            texture = particle_texture_file(path, document, scene_assets=root / 'assets')
            if texture is not None:
                relative = scene_asset_path('./' + texture.relative_to(root.resolve()).as_posix(), runtime=True)
                texture = safe_relative(root, relative, must_exist=True)
                if texture.suffix.lower() not in IMAGE_FORMATS:
                    raise ValueError(f'パーティクルのテクスチャはPNGまたはJPGを指定してください。 {relative}')
                dependencies.append(texture)
                error = _resource_check(root, texture, checked).error
                if error is not None:
                    raise ValueError(f'{relative}: {error}')
            return None
        if kind != 'atlas':
            raise ValueError('plist の構造をアトラスまたはパーティクルとして認識できません。')
        if embedded is not None:
            _check_atlas_extent(_embedded_image_dimensions(embedded), atlas.extent)
            return 'embedded'
        metadata = document.get('metadata', {})
        if not isinstance(metadata, dict):
            raise ValueError('plist の metadata は辞書を指定してください。')
        texture = choose_atlas_texture(path, metadata, None, atlas.page_names, runtime=True)
        relative = scene_asset_path('./' + texture.relative_to(root.resolve()).as_posix(), runtime=True)
        texture = safe_relative(root, relative, must_exist=True)
        if texture.suffix.lower() not in IMAGE_FORMATS:
            raise ValueError(f'アトラスのテクスチャはPNGまたはJPGを指定してください。 {relative}')
        dependencies.append(texture)
        resource = _resource_check(root, texture, checked)
        if resource.error is not None:
            raise ValueError(f'{relative}: {resource.error}')
        _check_atlas_extent(resource.image_size, atlas.extent)
        return 'external'
    return None


def _embedded_image_dimensions(encoded: bytes) -> tuple[int, int]:
    return _image_dimensions(BytesIO(_inflate_embedded_texture(encoded)))


def _image_dimensions(source: Path | BytesIO) -> tuple[int, int]:
    try:
        with Image.open(source) as image:
            if isinstance(source, Path) and image.format != IMAGE_FORMATS.get(source.suffix.lower()):
                raise ValueError(f'画像の形式と拡張子が一致しません。 {source.name}')
            size = image.size
            if size[0] * size[1] > MAX_TEXTURE_PIXELS:
                raise ValueError('画像サイズが上限を超えています。')
            if image.format != 'PNG':
                image.load()
                return size
            image.verify()
        # PNG verification checks the container. Decode once as well so a
        # structurally valid image with corrupt compressed data is reported.
        with Image.open(source) as image:
            image.load()
    except Image.DecompressionBombError as error:
        raise ValueError('画像サイズが上限を超えています。') from error
    except (OSError, SyntaxError) as error:
        label = source.name if isinstance(source, Path) else '埋め込み画像'
        raise ValueError(f'画像ファイルの形式を検証できません。 {label}: {error}') from error
    return size


def _check_atlas_extent(size: tuple[int, int] | None, extent: list[int] | None) -> None:
    if extent is None:
        raise ValueError('アトラスのフレーム範囲を確認できません。')
    if size is None:
        raise ValueError('アトラスの画像寸法を確認できません。')
    width, height = size
    if extent[0] > width or extent[1] > height:
        raise ValueError(f'アトラスのフレームが画像の範囲外です。 必要範囲 {extent[0]}×{extent[1]}、画像 {width}×{height}')
