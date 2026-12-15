"""Explicit public export. Never rewrite authoring sources or guess manifest names."""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes as _json_bytes

import re
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

from engines.quest.quest_core import parse_json_bytes, serialize_quest, sorted_waves, resolve_public_skill_id
from . import character_master, extra_masters, formation_csv, gacha_tables, json_contract, asset_dictionary, quest_routes
from .master_paths import default_master_path
from .storage import read_bytes, safe_relative, sha256

U32 = 2**32-1
DICTIONARY_EXTENSIONS = tuple(ext[1:] for ext in asset_dictionary.EXTENSIONS)
MANIFEST_NAME = 'game_assets_manifest.json'
DICTIONARY_HASH_NAME = 'asset_dictionary_sha256.json'



def _json(root, path):
    raw = read_bytes(root, path)
    return parse_json_bytes(raw), raw


def _canonical_key(key, low=0, high=U32):
    return type(key) is str and re.fullmatch(r'0|[1-9][0-9]{0,9}', key) is not None and low <= int(key) <= high


def _display(root, path, group, fields, allowed_ids):
    doc, raw = _json(root, path)
    json_contract.keys(doc, ('schema_version', group), path)
    if not json_contract.integer(doc['schema_version'], 1, 1) or type(doc[group]) is not dict:
        raise ValueError(f'{path}: Schemaが不正です。')
    for ident, row in doc[group].items():
        if not _canonical_key(ident) or int(ident) not in allowed_ids:
            raise ValueError(f'{path}: 未知のID {ident}')
        json_contract.keys(row, fields, f'{path}/{ident}')
        for key in fields:
            low = -2**31 if key == 'animationeffect' else 0
            if not json_contract.integer(row[key], low, 2**31-1):
                raise ValueError(f'{path}/{ident}/{key}: {low}～2147483647の整数が必要です。')
    return raw


def _convert_quest_skills(doc, quest_id, skills):
    changed = False
    statuses = doc.get('enemy_status') if type(doc) is dict else None
    if type(statuses) is not dict:
        return changed  # The structural validator reports missing/invalid enemy_status.
    for ident, status in statuses.items():
        if type(status) is not dict:
            continue
        resolved = []
        for field in ('skill1', 'skill2'):
            value = status.get(field)
            label = f'Quest {quest_id}/EnemyID {ident}/{field}: {value!r}'
            try:
                skill_id = resolve_public_skill_id(value)
            except ValueError as error:
                raise ValueError(f'{label}: {error}') from None
            if skill_id != 0 and skill_id not in skills:
                raise ValueError(f'{label}: Skill Masterに解決できません。')
            resolved.append(skill_id)
        if resolved[0] != 0 and resolved[0] == resolved[1]:
            raise ValueError(f"Quest {quest_id}/EnemyID {ident}/skill2: {status['skill2']!r}: 同一非ゼロSkill ID {resolved[1]} の重複です。")
        for field, skill_id in zip(('skill1', 'skill2'), resolved):
            changed |= type(status[field]) is str
            status[field] = skill_id
    return changed


def _quest_refs(doc, quest_id, items):
    for index, row in enumerate(doc["clear_rewards"]):
        if row["item_id"] not in items:
            raise ValueError(f'Quest {quest_id}/clear_rewards/{index}: 未知のOffline Item ID {row["item_id"]}')
    for wave in sorted_waves(doc):
        p = doc[wave]['placement']
        placements = p['slots'].values() if p['mode'] == 'fixed' else p['candidates']
        for enemy in placements:
            for item in enemy['drop']:
                if not _canonical_key(item, 1) or int(item) not in items:
                    raise ValueError(f'Quest {quest_id}/{wave}: 未知のOffline Item ID {item}')


def collect(root: Path, *, include_quests=False, include_gacha=False, include_dictionaries=False):
    output = {}
    sources = {}
    kinds = {}

    def read(path, limit=32*1024*1024):
        data = read_bytes(root, path, limit)
        sources[path] = sha256(data)
        return data

    def add(path, data, kind=None):
        asset_dictionary.validate_asset_path(path)
        if path in output:
            raise ValueError(f'公開出力先が重複しています: {path}')
        output[path] = data
        if kind is not None:
            kinds[path] = kind

    masters = {}
    for kind in ('skill', 'ability', 'tactics', 'offline_item'):
        path = default_master_path(kind)
        rows = extra_masters.parse_csv(kind, read(path, extra_masters.MAX_BYTES))
        # No local extension dictionary: public data uses standard codes only.
        extra_masters.validate_rows(kind, rows)
        if not rows:
            raise ValueError(f'{path}: マスターが空です。')
        masters[kind] = {int(row[0]) for row in rows}
        add(path.removeprefix('out/'), extra_masters.csv_bytes(kind, rows), kind + '_csv')
    if not set(extra_masters.OFFLINE_ITEM_NAMES) <= masters['offline_item']:
        raise ValueError('Offline Item Masterに確定済みID 1～4が必要です。')
    path = default_master_path('character')
    rows = character_master.parse_csv(read(path, gacha_tables.MAX_CHARACTER_MASTER_BYTES))
    if not rows:
        raise ValueError('Character Masterが空です。')
    rows = character_master.validate_rows(rows, skill_ids=masters['skill'], tactics_ids=masters['tactics'], require_skill_reference=True, require_tactics_reference=True)
    masters['character'] = {row[0] for row in rows}
    add(path.removeprefix('out/'), character_master.csv_bytes(rows), 'character_csv')
    path = 'out/data/formation/formation.csv'
    # Public display values are the parsed source strings, not re-escaped text.
    normalized = formation_csv.normalize_formation_csv(read(path).decode('utf-8-sig'), protect_formulas=False, require_sequential_ids=False)
    add(path.removeprefix('out/'), normalized, 'formation_csv')
    for group, kind, fields in (('characters', 'character', ('animationeffect',)), ('skills', 'skill', ('voice', 'skillcost'))):
        path = f'out/data/{kind}/{kind}_quest_display.json'
        if safe_relative(root, path).is_file():
            raw = _display(root, path, group, fields, masters[kind]);sources[path] = sha256(raw)
            add(path.removeprefix('out/'), raw, kind + '_quest_display_json')
    if include_gacha:
        for kind, name in gacha_tables.KIND_FILE.items():
            path = 'assets/gacha/'+name
            raw = read(path, gacha_tables.MAX_GACHA_BYTES)
            gacha_tables.validate_table(parse_json_bytes(raw), masters['character'])
            add('gacha/'+name, raw, 'gacha_json')
    if include_quests:
        folder = safe_relative(root, 'out/quest/.anchor').parent
        paths = sorted(folder.glob('*.json'))
        if not paths:
            raise ValueError('Quest JSONがありません。')
        for file in paths:
            if not _canonical_key(file.stem):
                raise ValueError(f'非正規Questファイル名: {file.name}')
            ident = int(file.stem)
            path = 'out/quest/'+file.name
            raw = read(path)
            doc = parse_json_bytes(raw)
            converted = _convert_quest_skills(doc, ident, masters['skill'])
            serialize_quest(doc)
            _quest_refs(doc, ident, masters['offline_item'])
            add(path.removeprefix('out/'), serialize_quest(doc) if converted else raw, 'quest_json')
        # Routes are a separate Client Build asset, not an eleventh user dictionary.
        if safe_relative(root, quest_routes.ROUTE_PATH).exists():
            raw = read(quest_routes.ROUTE_PATH, quest_routes.MAX_BYTES)
            routes = quest_routes.parse(raw)
            buttons, ambiguous = [], []
            if routes:
                buttons, ambiguous = quest_routes.scene_buttons(read(quest_routes.SCENE_PATH))
            ids = {int(Path(path).stem) for path, kind in kinds.items() if kind == 'quest_json'}
            quest_routes.check_references(routes, buttons, ids, ambiguous)
            add(quest_routes.ROUTE_PATH.removeprefix('out/'), raw, 'quest_routes_json')
    if include_dictionaries:
        # Build the same dictionary bytes as the dictionary editor, without writing out/.
        if not safe_relative(root, 'assets/.anchor').parent.is_dir():
            raise ValueError('入力素材 assets/ がありません。')
        generated, _ = asset_dictionary.compile_outputs(root)
        entries = []
        for ext in DICTIONARY_EXTENSIONS:
            relative = f'{ext}/{asset_dictionary.OUTPUT_NAME}'
            data = generated[f'{asset_dictionary.OUTPUT_ROOT}/{relative}']
            add('dict/' + relative, data, 'asset_dictionary')
            entries.append({'path': relative, 'sha256': sha256(data)})
        add(DICTIONARY_HASH_NAME, _json_bytes({'files': entries}))
    # The manifest describes exactly the managed files in this export, not a full Release.
    add(MANIFEST_NAME, _json_bytes({'schema_version': 1, 'files': [
        {'path': './assets/' + path, 'kind': kinds[path], 'size_bytes': len(output[path]),
         'sha256': sha256(output[path])} for path in sorted(kinds)
    ]}))
    # Recheck source revisions before emitting a bundle; no writes to sources.
    for path, digest in sources.items():
        if sha256(read_bytes(root, path)) != digest:
            raise ValueError(f'出力準備中に原本が変更されました: {path}')
    return output


def export(root: Path, destination: Path, **kwargs):
    if destination.suffix.lower() != '.zip':
        raise ValueError('出力先は新規ZIPファイルを指定してください。')
    if destination.exists() or destination.is_symlink():
        raise FileExistsError('既存ファイルは上書きしません。')
    if any(part.casefold() == '.git' for part in destination.resolve().parts):
        raise ValueError('Git管理領域へ出力できません。')
    output = collect(root, **kwargs)
    # Create exclusively. Remove only the newly-created file if writing fails.
    with destination.open('x+b') as stream:
        try:
            with ZipFile(stream, 'w', ZIP_DEFLATED) as zf:
                for name, data in sorted(output.items()):
                    zf.writestr(name, data)
                if zf.testzip() is not None:
                    raise ValueError('ZIPの整合性検査に失敗しました。')
        except Exception:
            stream.close()
            destination.unlink(missing_ok=True)
            raise
    return len(output)
