"""Deterministic, validated Quest generation from local enemy sprite IDs.

The existing Quest schema is the output contract. Skill IDs are selected from the actual master within the requested ranges.
"""
from __future__ import annotations

import hashlib
import os
import random
from decimal import Decimal, InvalidOperation
from pathlib import Path

from engines.quest.quest_core import MAX_U32, MAX_AMOUNT, QuestError, serialize_quest, validate_quest, validate_clear_rewards
from .quest_assets import MAX_ENEMIES, enemy_assets
from .quest_item_master import ITEM_MASTER_PATH, _validate_csv_location, load_item_master
from .quest_index import MAX_FILES, MAX_FILE_SIZE, QUEST_FOLDER, quest_index
from .storage import StorageError, safe_relative

MAX_WAVES = 10
MAX_DROP_RULES = 32
MAX_DROP_SLOTS = MAX_WAVES * 9 * MAX_DROP_RULES
MAX_BATCH = 100
STAT_FIELDS = ('hp', 'attack', 'defense', 'speed', 'gold', 'skill1', 'skill2')
DEFAULT_RANGES = {
    'hp': (100, 200), 'attack': (10, 30), 'defense': (5, 20),
    'speed': (12, 20), 'gold': (0, 20), 'skill1': (0, 0), 'skill2': (0, 0),
}


def _integer(value: object, label: str, minimum: int, maximum: int) -> int:
    if type(value) is not int or not minimum <= value <= maximum:
        raise ValueError(f'{label}は{minimum}～{maximum}の整数で指定してください。')
    return value


def _percent_ticks(value: object, label: str) -> int:
    """Convert a 0..100 percent JSON number into exact 0.01% ticks."""
    if type(value) not in (int, float):
        raise ValueError(f'{label}は0～100%の数値で指定してください。')
    try:
        percent = Decimal(str(value))
    except (ValueError, InvalidOperation):
        raise ValueError(f'{label}は0～100%の数値で指定してください。') from None
    ticks = percent * 100
    if not percent.is_finite() or not 0 <= percent <= 100 or ticks != ticks.to_integral_value():
        raise ValueError(f'{label}は0～100%、0.01%単位で指定してください。')
    return int(ticks)


def _drop_configuration(root: Path, raw: dict, *, verify_references: bool = True, allow_legacy_items: bool = False) -> tuple[list[dict], tuple[int, int], str]:
    rules_raw = raw.get('drop_rules', [])
    count_raw = raw.get('drop_count', [0, 0])
    if not isinstance(rules_raw, list) or len(rules_raw) > MAX_DROP_RULES:
        raise ValueError(f'Drop候補は最大{MAX_DROP_RULES}種類です。')
    if not isinstance(count_raw, list) or len(count_raw) != 2:
        raise ValueError('Drop候補明細数は最小・最大を指定してください。')
    minimum = _integer(count_raw[0], 'Drop候補明細数の最小', 0, MAX_DROP_SLOTS)
    maximum = _integer(count_raw[1], 'Drop候補明細数の最大', minimum, MAX_DROP_SLOTS)
    if not rules_raw and maximum:
        raise ValueError('Drop候補を登録してから枠数を設定してください。')
    parsed: list[dict] = []
    seen: set[int] = set()
    for ix, item in enumerate(rules_raw, start=1):
        if not isinstance(item, dict) or set(item) != {'item_id', 'probability_percent', 'count'}:
            raise ValueError(f'Drop候補{ix}の項目が不正です。')
        item_id = _integer(item['item_id'], f'Drop候補{ix}のItem ID', 0 if allow_legacy_items and not verify_references else 1, MAX_U32)
        if item_id in seen:
            raise ValueError(f'Drop候補のItem ID {item_id}が重複しています。')
        seen.add(item_id)
        rates = item['probability_percent']
        counts = item['count']
        if not isinstance(rates, list) or len(rates) != 2:
            raise ValueError(f'Drop候補{ix}の重み範囲が不正です。')
        if not isinstance(counts, list) or len(counts) != 2:
            raise ValueError(f'Drop候補{ix}の個数範囲が不正です。')
        low = _percent_ticks(rates[0], f'Drop候補{ix}の重み最小')
        high = _percent_ticks(rates[1], f'Drop候補{ix}の重み最大')
        if low > high:
            raise ValueError(f'Drop候補{ix}の重みは最小値以下の最大値を指定できません。')
        count_low = _integer(counts[0], f'Drop候補{ix}の個数最小', 1, MAX_AMOUNT)
        count_high = _integer(counts[1], f'Drop候補{ix}の個数最大', count_low, MAX_AMOUNT)
        parsed.append({'item_id': item_id, 'rate_ticks': (low, high), 'count': (count_low, count_high)})
    rewards = raw.get('clear_rewards', [])
    errors = validate_clear_rewards(rewards)
    if errors:
        raise ValueError(errors[0].message)
    seen.update(row['item_id'] for row in rewards)
    master_path = raw.get('item_master_path') or (ITEM_MASTER_PATH if seen else None)
    master_revision = ''
    if master_path is not None:
        if not isinstance(master_path, str) or not master_path:
            raise ValueError('アイテムCSVのパスが不正です。')
        if verify_references:
            master = load_item_master(root, master_path)
            unknown = sorted(seen - {int(ident) for ident in master['items']})
            if unknown:
                raise ValueError(f'アイテムCSVに存在しないItem IDがあります: {unknown[0]}')
            # The same preview cannot be committed against a changed item catalog.
            master_revision = hashlib.sha256(repr(sorted(master['items'].items())).encode('utf-8')).hexdigest()
        else:
            if allow_legacy_items:
                safe_relative(root, master_path)
            else:
                _validate_csv_location(root, master_path)
    return parsed, (minimum, maximum), master_revision


def prepare(root: Path, raw: object, *, verify_references: bool = True, allow_legacy_items: bool = False) -> tuple[dict, list[int]]:
    if not isinstance(raw, dict):
        raise ValueError('ランダム生成の条件が不正です。')
    permitted = {'wave_count', 'quest_count', 'mode', 'min_count', 'max_count',
                 'enemy_ids', 'ranges', 'attributes', 'seed', 'slots',
                 'drop_rules', 'drop_count', 'item_master_path', 'objecttype', 'animationeffect', 'bosstype', 'clear_rewards'}
    if set(raw) - permitted:
        raise ValueError('ランダム生成に未対応の項目があります。')
    waves = _integer(raw.get('wave_count'), 'ウェーブ数', 1, MAX_WAVES)
    quests = _integer(raw.get('quest_count'), 'クエスト作成数', 1, MAX_BATCH)
    mode = raw.get('mode')
    if mode not in ('fixed', 'auto'):
        raise ValueError('配置方式は固定配置か自動配置です。')
    minimum = _integer(raw.get('min_count'), '敵の最小数', 1, 9)
    maximum = _integer(raw.get('max_count'), '敵の最大数', minimum, 9)
    seed = _integer(raw.get('seed'), '乱数シード', 0, MAX_U32)
    slots = raw.get('slots', list(range(1, 10)))
    if (not isinstance(slots, list) or not slots or len(slots) > 9
            or len(set(map(str, slots))) != len(slots)
            or any(type(slot) is not int or not 1 <= slot <= 9 for slot in slots)):
        raise ValueError('固定配置のマスは1～9から重複なしで選択してください。')
    if mode == 'fixed' and maximum > len(slots):
        raise ValueError('敵の最大数は、選択した配置マス数を超えられません。')
    attributes = raw.get('attributes')
    if (not isinstance(attributes, list) or not attributes or len(attributes) > 4
            or any(type(x) is not int or x not in (0, 1, 2, 3) for x in attributes)
            or len(set(attributes)) != len(attributes)):
        raise ValueError('属性は斬・突・打・遠から1つ以上選択してください。')
    raw_ranges = raw.get('ranges')
    if not isinstance(raw_ranges, dict) or set(raw_ranges) != set(STAT_FIELDS):
        raise ValueError('ステータスの範囲が不足しています。')
    ranges = {}
    for field in STAT_FIELDS:
        pair = raw_ranges[field]
        if not isinstance(pair, list) or len(pair) != 2:
            raise ValueError(f'{field}の範囲は最小値と最大値が必要です。')
        maximum_value = 32 if field == 'speed' else MAX_U32
        low = _integer(pair[0], f'{field}の最小値', 0, maximum_value)
        high = _integer(pair[1], f'{field}の最大値', low, maximum_value)
        ranges[field] = (low, high)
    skill_pools = None
    a, b = ranges['skill1'], ranges['skill2']
    if a[0] == a[1] == b[0] == b[1] and a[0] != 0 and not allow_legacy_items:
        raise ValueError('Skill1とSkill2の有効な組み合わせがありません。')
    if verify_references:
        from .character_master import _read_skill_ids
        ids = _read_skill_ids(root) if a[1] or b[1] else set()
        if ids is None:
            raise ValueError('Skill Masterが必要です。')
        candidates = sorted(ids | {0})
        skill_pools = [[i for i in candidates if lo <= i <= hi] for lo, hi in (a, b)]
        if not skill_pools[0] or not skill_pools[1]:
            raise ValueError('Skill ID範囲に有効な候補がありません。')
        if len(skill_pools[1]) == 1 and skill_pools[1][0] != 0:
            skill_pools[0] = [i for i in skill_pools[0] if i != skill_pools[1][0]]
        if not skill_pools[0]:
            raise ValueError('Skill1とSkill2の有効な組み合わせがありません。')
    drop_rules, drop_count, master_revision = _drop_configuration(root, raw, verify_references=verify_references, allow_legacy_items=allow_legacy_items)
    requested = raw.get('enemy_ids')
    if requested is not None and (not isinstance(requested, list) or len(requested) > MAX_ENEMIES
            or any(type(x) is not int or not 0 <= x <= MAX_U32 for x in requested)
            or len(set(requested)) != len(requested)):
        raise ValueError('敵IDは整数を重複なしで指定してください。')
    pool = sorted(requested or [])
    if verify_references:
        source = enemy_assets(root)
        available = {entry['id'] for entry in source['entries']}
        if not available:
            raise ValueError('敵素材がありません。assets/image/character/sprite/ のmini_<ID>_l.ExportJsonが必要です。')
        if requested and not set(requested).issubset(available):
            raise ValueError('敵IDは存在するスプライトのIDを重複なしで指定してください。')
        pool = sorted(requested or available)
    objecttype = raw.get('objecttype')
    if objecttype is not None:
        _integer(objecttype, '敵分類 objecttype', 0, 2)
    elif verify_references:
        raise ValueError('敵分類 objecttype を明示してください。素材IDから推測しません。')
    animationeffect = _integer(raw.get('animationeffect', 0), 'animationeffect', -2**31, 2**31-1)
    bosstype = _integer(raw.get('bosstype', 0), 'bosstype', 0, 3)
    if verify_references and objecttype in (1, 2) and maximum > 1:
        raise ValueError('宝箱の生成条件では敵数最大を1にしてください。')
    if bosstype >= 1 and verify_references and not any(rule['rate_ticks'][1] > 0 for rule in drop_rules):
        raise ValueError('ボス（bosstype>=1）の生成には正の重みを持つDrop候補が必要です。')
    config = {'wave_count': waves, 'quest_count': quests, 'mode': mode,
              'min_count': minimum, 'max_count': maximum,
              'seed': seed, 'attributes': sorted(attributes), 'ranges': ranges, 'slots': sorted(slots),
              'drop_rules': drop_rules, 'drop_count': drop_count, 'skill_pools': skill_pools,
              'clear_rewards': raw.get('clear_rewards', []),
              'objecttype': objecttype, 'animationeffect': animationeffect, 'bosstype': bosstype,
              'master_path': raw.get('item_master_path'), 'master_revision': master_revision}
    return config, pool


def _generate(config: dict, enemy_ids: list[int], index: int) -> dict:
    # The first Quest is invariant under changes to batch size.
    rng = random.Random((config['seed'] << 32) | index)
    document = {'clear_rewards': config['clear_rewards'], 'enemy_status': {}}
    used: set[int] = set()
    placements: list[dict] = []
    for wave_index in range(1, config['wave_count'] + 1):
        count = rng.randint(config['min_count'], config['max_count'])
        if config['mode'] == 'fixed':
            slots = rng.sample(config['slots'], count)
            placement = {'mode': 'fixed', 'slots': {}}
            for slot in sorted(slots):
                enemy_id = rng.choice(enemy_ids)
                used.add(enemy_id)
                placement['slots'][str(slot)] = {'id': enemy_id, 'multi': [], 'drop': {}, 'bosstype': config['bosstype']}
                placements.append(placement['slots'][str(slot)])
        else:
            # A candidate list is a pool: the game's auto-placement chooses the
            # actual positions, and potentially repeats a candidate at runtime.
            count = min(count, len(enemy_ids))
            candidates = rng.sample(enemy_ids, count)
            used.update(candidates)
            placement = {'mode': 'auto', 'min_count': config['min_count'],
                         'max_count': config['max_count'],
                         'candidates': [{'id': eid, 'drop': {}, 'bosstype': config['bosstype']} for eid in candidates]}
            placements.extend(placement['candidates'])
        document[f'wave{wave_index}'] = {'placement': placement}
    for enemy_id in sorted(used):
        status = {field: rng.randint(*config['ranges'][field]) for field in STAT_FIELDS}
        first, second = config['skill_pools']
        if first != [0] or second != [0]:
            status['skill1'] = rng.choice(first)
            status['skill2'] = rng.choice([i for i in second if i == 0 or i != status['skill1']])
        status['attribute'] = rng.choice(config['attributes'])
        status.update(objecttype=config['objecttype'], animationeffect=config['animationeffect'])
        document['enemy_status'][str(enemy_id)] = status
    # Drop entries belong to placements, not to shared enemy_status.  Sample
    # distinct (placement, ItemID) pairs, so a repeated enemy ID can have
    # different drops and an ItemID cannot overwrite itself on one placement.
    rules = config['drop_rules']
    if rules:
        selected_count = rng.randint(*config['drop_count'])
        capacity = len(placements) * len(rules)
        if selected_count > capacity:
            raise ValueError(f'Dropを{selected_count}枠配置するには配置先・候補アイテムが不足しています（最大{capacity}枠）。')
        mandatory = []
        if config['bosstype'] >= 1:
            positive_rules = [i for i, rule in enumerate(rules) if rule['rate_ticks'][1] > 0]
            if selected_count < len(placements) or not positive_rules:
                raise ValueError(f'ボス全{len(placements)}配置に正の重みのDrop候補が必要です。候補明細数を増やしてください。')
            mandatory = [i * len(rules) + rng.choice(positive_rules) for i in range(len(placements))]
        if mandatory:
            mandatory_set = set(mandatory)
            remaining = [i for i in range(capacity) if i not in mandatory_set]
            selected_entries = mandatory + rng.sample(remaining, selected_count - len(mandatory))
        else:
            selected_entries = rng.sample(range(capacity), selected_count)
        mandatory_set = set(mandatory)
        for selected in selected_entries:
            placement, rule = placements[selected // len(rules)], rules[selected % len(rules)]
            low, high = rule['rate_ticks']
            probability = rng.randint(max(low, 1) if selected in mandatory_set else low, high) / 10_000
            placement['drop'][str(rule['item_id'])] = {
                'probability': probability, 'count': rng.randint(*rule['count'])}
    errors = [finding for finding in validate_quest(document) if finding.severity == 'error']
    if errors:
        raise QuestError(f'生成結果が不正です: {errors[0].message}')
    return document


def _pool_revision(pool: list[int], config: dict) -> str:
    payload = ','.join(map(str, pool)) + '\n' + (config['master_path'] or '') + '\n' + config['master_revision'] + '\n' + repr(config['skill_pools'])
    return hashlib.sha256(payload.encode('utf-8')).hexdigest()


def _plan(root: Path, raw: object) -> tuple[dict, list[int], dict, list[int]]:
    config, pool = prepare(root, raw)
    index = quest_index(root)
    if len(index['items']) + config['quest_count'] > MAX_FILES:
        raise ValueError(f'クエストファイルの上限{MAX_FILES}件を超えます。')
    start = index['next_id']
    if start is None or start + config['quest_count'] - 1 > MAX_U32:
        raise ValueError('クエストIDの上限を超えます。')
    ids = list(range(start, start + config['quest_count']))
    return config, pool, index, ids


def preview(root: Path, raw: object) -> dict:
    config, pool, index, ids = _plan(root, raw)
    document = _generate(config, pool, 0)
    if config['bosstype'] >= 1:
        for i in range(1, config['quest_count']):
            _generate(config, pool, i)
    waves = []
    for n in range(1, config['wave_count'] + 1):
        placement = document[f'wave{n}']['placement']
        if placement['mode'] == 'fixed':
            row = [{'slot': int(slot), 'id': item['id'], 'drop': item['drop'], 'bosstype': item['bosstype']} for slot, item in placement['slots'].items()]
        else:
            row = [{'id': item['id'], 'drop': item['drop'], 'bosstype': item['bosstype']} for item in placement['candidates']]
        waves.append({'wave': n, 'enemies': row})
    return {'document': document, 'revision': index['revision'],
            'paths': [f'{QUEST_FOLDER}/{ident}.json' for ident in ids],
            'waves': waves, 'enemy_pool_count': len(pool),
            'unique_enemy_count': len(document['enemy_status']),
            'drop_entry_count': sum(len(item['drop']) for wave in waves for item in wave['enemies']),
            'pool_revision': _pool_revision(pool, config)}


def create(root: Path, raw: object, revision: object, pool_revision: object) -> dict:
    config, pool, index, ids = _plan(root, raw)
    if not isinstance(revision, str) or revision != index['revision']:
        raise StorageError('クエスト一覧が更新されています。生成結果を再確認してください。')
    if not isinstance(pool_revision, str) or pool_revision != _pool_revision(pool, config):
        raise StorageError('敵素材・Skill Master・アイテムCSVの候補が更新されています。生成結果を再確認してください。')
    # Validate *all* generated JSON before writing any file.
    prepared = []
    for i, ident in enumerate(ids):
        payload = serialize_quest(_generate(config, pool, i))
        if len(payload) > MAX_FILE_SIZE:
            raise ValueError(f'{ident}.jsonが最大ファイルサイズを超えます。')
        path = safe_relative(root, f'{QUEST_FOLDER}/{ident}.json')
        if path.exists() or path.is_symlink():
            raise StorageError(f'{path.name}は既に存在します。生成結果を再確認してください。')
        prepared.append((path, payload))
    folder = safe_relative(root, QUEST_FOLDER + '/.anchor').parent
    folder.mkdir(parents=True, exist_ok=True)
    created = []
    try:
        for path, payload in prepared:
            # Exclusive creation prevents overwriting files created externally
            # after the preview, even if the directory changes concurrently.
            with path.open('xb') as output:
                created.append(path)
                output.write(payload)
                output.flush()
                os.fsync(output.fileno())
    except OSError:
        for path in reversed(created):
            path.unlink(missing_ok=True)
        raise
    return {'created': [f'{QUEST_FOLDER}/{ident}.json' for ident in ids],
            'count': len(created), 'index': quest_index(root)}
