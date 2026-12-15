"""Check local files identified by the shared Scene load plan."""
from pathlib import Path

from engines.motion.assets import classify_plist
from engines.motion.exportjson import read_exportjson_references, resolve_dependencies
from engines.motion.plist import choose_atlas_texture, frame_entries, load_atlas_document, particle_texture_file

from .paths import scene_asset_path
from .scene_logic import call
from .storage import safe_relative


def resource_findings(root: Path, document: dict) -> list[dict[str, str]]:
    try:
        result = {'Ok': call('scene-load-checks', document)}
    except ValueError as error:
        result = {'Err': str(error)}
    return planned_resource_findings(root, result)


def planned_resource_findings(root: Path, result: dict) -> list[dict[str, str]]:
    if (failure := result.get('Err')) is not None:
        return [{'severity': 'warning', 'message': f'ゲーム用の素材ロード計画を作成できませんでした。 {failure}'}]
    diagnostics = result['Ok']

    findings = []
    if issue := diagnostics['transition_issue']:
        findings.append({
            'severity': 'warning',
            'message': f"ゲーム用の遷移設定を検証できませんでした。{issue['reference']}: {issue['reason']}",
        })
    for check in diagnostics['resources']:
        relative = f"assets/{check['path']}"
        purpose = '初期表示' if check['required'] else '先読み'
        references = ', '.join(check['references'])
        try:
            path = safe_relative(root, relative, must_exist=True)
        except (ValueError, OSError) as error:
            findings.append({
                'severity': 'warning',
                'message': f'ゲームの{purpose}に使う素材を確認できませんでした。 {relative} ({references}) {error}',
            })
            continue
        try:
            _validate_structured_resource(root, path)
        except (ValueError, OSError) as error:
            findings.append({
                'severity': 'warning',
                'message': f'ゲームの{purpose}に使う素材の形式または依存先に問題があります。 {relative} ({references}) {error}',
            })
    return findings


def _validate_structured_resource(root: Path, path: Path) -> None:
    suffix = path.suffix.lower()
    if suffix == '.exportjson':
        references = list(dict.fromkeys(read_exportjson_references(path)))
        resolved = resolve_dependencies(path.parent, references, root / 'assets')
        missing = [reference for reference, material in zip(references, resolved) if material is None]
        if missing:
            raise ValueError('ExportJson の参照先が見つかりません。 ' + ', '.join(missing))
        for material in dict.fromkeys(resolved):
            relative = scene_asset_path('./' + material.relative_to(root.resolve()).as_posix())
            dependency = safe_relative(root, relative, must_exist=True)
            if dependency.suffix.lower() == '.plist':
                try:
                    _validate_structured_resource(root, dependency)
                except (ValueError, OSError) as error:
                    raise ValueError(f'{relative}: {error}') from error
    elif suffix == '.plist':
        with path.open('rb') as source:
            document, embedded = load_atlas_document(source)
        if not isinstance(document, dict):
            raise ValueError('Scene の plist は辞書をルートに指定してください。')
        if classify_plist(document) == 'particle':
            texture = particle_texture_file(path, document)
            if texture is not None:
                relative = scene_asset_path('./' + texture.relative_to(root.resolve()).as_posix())
                safe_relative(root, relative, must_exist=True)
            return
        if 'frames' not in document:
            return
        _, _, pages = frame_entries(document['frames'])
        if embedded is None:
            metadata = document.get('metadata', {})
            if not isinstance(metadata, dict):
                raise ValueError('plist の metadata は辞書を指定してください。')
            texture = choose_atlas_texture(path, metadata, None, pages)
            relative = scene_asset_path('./' + texture.relative_to(root.resolve()).as_posix())
            safe_relative(root, relative, must_exist=True)
