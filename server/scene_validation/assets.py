"""Collect draft diagnostics in the order expected by the editor."""
from __future__ import annotations

import math

from engines.json_encoding import compact_json_bytes

BATCH_SIZE = 256


class AssetChecks:
    def __init__(self, issues: list[dict]) -> None:
        self.issues = issues
        self.path_checks: list[tuple[str, str]] = []
        self.image_checks: list[tuple[str, dict]] = []
        self.toggle_checks: list[tuple[str, dict]] = []

    def report(self, level: str, message: str) -> None:
        self.issues.append({'severity': level, 'message': message})

    def original_path(self, path, name):
        if not isinstance(path, str) or not path.startswith('./assets/') or len(path) > 4096:
            self.report('error', f'{name}: 素材は ./assets/ 配下を指定してください。')
            return False
        return True

    def image_ref(self, item: dict, name: str) -> None:
        source = item.get('source')
        path = source.get('plist') if isinstance(source, dict) else item.get('file')
        if not self.original_path(path, name):
            return
        image = {key: item[key] for key in ('file', 'source', 'uv') if key in item}
        try:
            compact_json_bytes(image)
        except (ValueError, RecursionError):
            self.report('error', f'{name}: 画像設定をJSONで表現できません。')
        else:
            self.image_checks.append((name, image))

    def widget_fields(self, group, record, ref):
        for key, default in (('px', 0), ('py', 0), ('sx', 1), ('sy', 1), ('rotate', 0)):
            number = record.get(key, default)
            if type(number) not in (float, int) or not math.isfinite(number) or abs(number) > 1e6:
                self.report('error', f'{ref}: {key}は有効な数値で指定してください。')
            elif key in ('sx', 'sy') and not 0.02 <= number <= 32.0:
                self.report('error', f'{ref}: {key}は0.02〜32の倍率で指定してください。')
        from ..scene_isometric import validate_image_isometric
        for message in validate_image_isometric(record, ref, group == 'image'):
            self.report('error', message)
        for flip_key in ('flip_x', 'flip_y'):
            if flip_key in record and type(record[flip_key]) is not bool:
                self.report('error', f'{ref}: {flip_key}は真偽値で指定してください。')
        if group in ('button', 'toggle button'):
            states = record.get('state')
            required = ('idle', 'on push') if group == 'button' else ('off', 'on')
            if not isinstance(states, dict) or any(not isinstance(states.get(k), dict) for k in required):
                self.report('error', f'{ref}: 状態別画像が不足しています。')
            else:
                for key in required:
                    self.image_ref(states[key], f'{ref}.{key}')
                if group == 'toggle button':
                    appearance = {'state': states}
                    try:
                        compact_json_bytes(appearance)
                    except (ValueError, RecursionError):
                        self.report('error', f'{ref}: 状態別画像をJSONで表現できません。')
                    else:
                        self.toggle_checks.append((ref, appearance))
        elif group == 'animation':
            path = record.get('file')
            if self.original_path(path, ref):
                self.path_checks.append((ref, path))
            if 'source' in record:
                self.report('error', f'{ref}: アニメーション素材はfileで指定してください。')
            if not isinstance(record.get('key'), str) or not record['key']:
                self.report('error', f'{ref}: Motion名が指定されていません。')
        else:
            self.image_ref(record, ref)
            if group == 'window':
                size, slices = record.get('size'), record.get('slice')
                if not isinstance(size, dict) or not isinstance(slices, dict):
                    self.report('error', f'{ref}: スライス画像のサイズと分割幅が必要です。')
                else:
                    for key in ('width', 'height'):
                        if type(size.get(key)) not in (int, float) or not 1 <= size[key] <= 8192:
                            self.report('error', f'{ref}: {key}の値が不正です。')
                    for key in ('left', 'right', 'top', 'bottom'):
                        if type(slices.get(key)) not in (int, float) or not 0 <= slices[key] <= 8192:
                            self.report('error', f'{ref}: 分割幅{key}が不正です。')


    def registry(self, document: dict, assets: dict, ui: dict, kinds: set[str]) -> None:
        refs: set[str] = set()
        keys: list[str] = []
        for group in kinds:
            entries = assets.get('animation') if group == 'animation' else ui.get(group, {})
            if entries is None and group != 'animation':
                continue
            if not isinstance(entries, dict):
                self.report('error', f'{group}の要素一覧が不正です。')
                continue
            if len(entries) > 20000:
                self.report('error', f'{group}の要素数が多すぎます。')
                continue
            for name, record in entries.items():
                ref = ('animation.' if group == 'animation' else 'ui.' + group + '.') + name
                refs.add(ref)
                keys.append(ref)
                if not isinstance(record, dict) or not isinstance(name, str) or not name:
                    self.report('error', f'{ref}: 要素の形式が不正です。')
                    continue
                self.widget_fields(group, record, ref)
        from ..scene_features import iter_scene_widgets
        for reference, group, record, depth in iter_scene_widgets(document):
            if depth:
                self.widget_fields(group, record, reference)
        for ref in ('background', 'bgm', 'se'):
            elements = assets.get(ref, {})
            if not isinstance(elements, dict):
                self.report('error', f'assets.{ref}の形式が不正です。')
                continue
            for key, entry in elements.items():
                refs.add(ref + '.' + key)
                if ref in ('bgm', 'se'):
                    from ..scene_features import SCENE_NAME
                    if not SCENE_NAME.fullmatch(key) or not isinstance(entry, dict) or set(entry) != {'file'}:
                        self.report('error', f'{ref}.{key}: 音声登録は識別名とfileのみのObjectが必要です。')
                        continue
                    path = entry['file']
                    if not isinstance(path, str) or not path.startswith('./assets/') or len(path) > 4096:
                        self.report('error', f'{ref}.{key}: 音源は ./assets/ 配下を指定してください。')
                        continue
                    if not path.lower().endswith(('.wav', '.mp3', '.ogg', '.hca')):
                        self.report('error', f'{ref}.{key}: Scene音源はWAV/MP3/OGG/HCAが必要です。')
                    self.path_checks.append((f'{ref}.{key}', path))
            if ref == 'background' and 'main' in elements and isinstance(elements['main'], dict):
                self.image_ref(elements['main'], 'background.main')
        ordering = document.get('asset_order')
        if (not isinstance(ordering, list) or any(not isinstance(x, str) for x in ordering)
            or len(ordering) != len(set(ordering)) or set(ordering) != set(keys)):
            self.report('error', 'asset_orderが要素と一致していません（欠落または重複）。')
        for label in ('critical', 'prefetch'):
            records = document.get(label)
            if not isinstance(records, list) or any(not isinstance(x, str) for x in records):
                self.report('error', f'{label}はアセット参照の配列で指定してください。')
            elif len(records) != len(set(records)) or any(x not in refs for x in records):
                self.report('error', f'{label}に重複・存在しない参照があります。')

    def buttons(self, document: dict) -> None:
        from ..scene_buttons import appearance_errors, iter_buttons, STATE_KEYS
        button_appearances = []
        for label, record in iter_buttons(document):
            issues_before = len(self.issues)
            for message in appearance_errors(record):
                self.report('error', f'{label}: {message}')
            states = record.get('state')
            if isinstance(states, dict):
                for key in STATE_KEYS:
                    part = states.get(key)
                    if not isinstance(part, dict):
                        continue
                    if isinstance(part.get('repeat'), dict):
                        self.image_ref(part['repeat'], f'{label}.{key}.repeat')
                    layout = part.get('edge_layout')
                    if isinstance(layout, dict) and layout.get('mode') == 'separate' and isinstance(layout.get('right'), dict):
                        self.image_ref(layout['right'], f'{label}.{key}.edge_layout.right')
            if len(self.issues) == issues_before:
                appearance = {key: record[key] for key in ('state', 'repeat_width', 'press_scale')
                              if key in record}
                try:
                    compact_json_bytes(appearance)
                except (ValueError, RecursionError):
                    self.report('error', f'{label}: 状態別画像をJSONで表現できません。')
                else:
                    button_appearances.append((label, appearance))
        if button_appearances:
            from .. import scene_logic
            for start in range(0, len(button_appearances), BATCH_SIZE):
                batch = button_appearances[start:start + BATCH_SIZE]
                for label, reason in scene_logic.call('button-appearance-issues', batch):
                    self.report('error', f'{label}: ボタンの画像設定が不正です。({reason})')

    def validate_sources(self) -> None:
        if self.toggle_checks:
            from .. import scene_logic
            for start in range(0, len(self.toggle_checks), BATCH_SIZE):
                for ref, reason in scene_logic.call('toggle-appearance-issues', self.toggle_checks[start:start + BATCH_SIZE]):
                    self.report('error', f'{ref}: トグルの画像設定が不正です。({reason})')
        if self.image_checks:
            from .. import scene_logic
            for start in range(0, len(self.image_checks), BATCH_SIZE):
                batch = self.image_checks[start:start + BATCH_SIZE]
                errors = scene_logic.call('scene-image-source-errors', [item for _, item in batch])
                if len(errors) != len(batch):
                    raise ValueError('画像設定の検証結果の件数が一致しません。')
                for (name, _), error in zip(batch, errors):
                    if error:
                        self.report('error', f'{name}: 画像設定が不正です。({error})')
        from ..paths import scene_asset_path_errors
        path_errors = scene_asset_path_errors(path for _, path in self.path_checks)
        for label, path in self.path_checks:
            if (error := path_errors.get(path)) and error != 'Generated':
                self.report('error', f'{label}: 素材Pathが不正または予約領域です: {path!r} ({error})')
