"""Check local files identified by the shared Scene load plan."""
from pathlib import Path

from .scene_logic import call
from .storage import safe_relative


def resource_findings(root: Path, document: dict) -> list[dict[str, str]]:
    try:
        checks = call('scene-load-checks', document)
    except ValueError as error:
        return [{'severity': 'warning', 'message': f'ゲーム用の素材ロード計画を作成できませんでした。 {error}'}]

    findings = []
    for check in checks:
        relative = f"assets/{check['path']}"
        try:
            safe_relative(root, relative, must_exist=True)
        except (ValueError, OSError) as error:
            purpose = '初期表示' if check['required'] else '先読み'
            references = ', '.join(check['references'])
            findings.append({
                'severity': 'warning',
                'message': f'ゲームの{purpose}に使う素材を確認できませんでした。 {relative} ({references}) {error}',
            })
    return findings
