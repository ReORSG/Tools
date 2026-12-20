from __future__ import annotations

from typing import TYPE_CHECKING
from .. import asset_dictionary
from ..storage import safe_relative
from .parameters import _obj, _require

if TYPE_CHECKING:
    from ..native_bridge import NativeBridge


def handle(session: NativeBridge, operation: str, query: dict[str, list[str]], data: object) -> object:
    root = session.base_dir
    if operation == '/api/public-data/export':
        from ..public_data import export
        import re
        obj = _obj(data)
        name = obj.get('filename')
        _require(isinstance(name, str) and re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.zip', name) is not None,
                 '出力ファイル名は半角英数字・_・-のZIP名を指定してください。')
        for key in ('include_quests', 'include_gacha'):
            _require(type(obj.get(key)) is bool, '出力対象の指定が不正です。')
        _require('rewards' not in obj, '固定報酬はQuest内clear_rewardsで設定してください。')
        include_dictionaries = obj.get('include_dictionaries', False)
        _require(type(include_dictionaries) is bool, '辞書出力の指定が不正です。')
        relative = 'exports/' + name
        target = safe_relative(root, relative)
        target.parent.mkdir(parents=True, exist_ok=True)
        count = export(root, target, include_quests=obj['include_quests'], include_gacha=obj['include_gacha'], include_dictionaries=include_dictionaries)
        return {'path': relative, 'files': count}
    if operation == '/api/dictionary/preview':
        return asset_dictionary.preview(root)
    if operation == '/api/dictionary/generate':
        obj = _obj(data)
        _require(obj.get('confirmation') == 'replace_generated_dictionaries', '辞書の生成を確認してください。')
        expected = obj.get('expected_sha256')
        _require(isinstance(expected, dict) and all(
            isinstance(key, str) and (value is None or (isinstance(value, str) and len(value) == 64))
            for key, value in expected.items()), '更新対象の確認情報が不正です。')
        return asset_dictionary.generate(root, expected)

    raise ValueError('許可されていない操作です。')
