"""60-tick timeline/domain. Only display-event data; no battle-game rules."""
from __future__ import annotations

from copy import deepcopy
from dataclasses import dataclass
import hashlib
import json
import math
import os
import re
from pathlib import Path
import tempfile
import uuid

SCHEMA_VERSION = 1
TICKS_PER_SECOND = 60
MAX_PROJECT_BYTES = 12 * 1024 * 1024
MAX_JSON_DEPTH = 48
MAX_TICKS = 60 * 60 * 60 * 12
MOTIONS = ('attack', 'attack2', 'attack_in', 'attack_out', 'damage', 'dead',
           'def_damage', 'def_wait', 'entry', 'escape', 'flatline', 'landing',
           'run', 'skill_all', 'skill_in', 'skill_out', 'wait', 'win')
EVENT_TYPES = ('hit_visual', 'damage_number', 'reaction_motion',
               'movement_start', 'movement_end', 'cutin_show', 'cutin_hide',
               'particle_show', 'particle_hide', 'voice_request', 'se_request',
               'camera_shake', 'annotation')
EVIDENCE_STATUSES = ('unverified', 'provisional', 'observed', 'adopted')
ACTIONS = {'normal_attack': ('attack_in', 'attack', 'attack_out'),
           'special_attack': ('attack_in', 'attack2', 'attack_out')}
CUSTOM_ACTION = 'custom_sequence'
MAX_SEQUENCE_STAGES = 64

# 仮座標: 画面左奥を敵、右手前を味方とする。原作実測座標ではない。
DEFAULT_ENEMY_ORIGIN = (275.0, 155.0)
DEFAULT_ALLY_ORIGIN = (525.0, 325.0)


def default_stage_parameters() -> dict:
    # 変更可能なリストは毎回新規生成し、プロジェクト間で共有しない。
    return {
        'ally_origin': list(DEFAULT_ALLY_ORIGIN),
        'enemy_origin': list(DEFAULT_ENEMY_ORIGIN),
        'basis_x': [57.0, 19.0],
        'basis_y': [-57.0, 19.0],
        'foot_anchor': [0.5, 1.0],
        'global_scale': 1.0,
        # Screen-space coordinate frame for matching user-supplied game screenshots.
        'viewport_size': [800, 500],
    }


def stage_world_position(stage_layout: dict, actor: dict) -> list[float]:
    """Actorの画面上の仮位置を求める。論理Formation番号は不変。"""
    params = stage_layout['parameters']
    slot = actor['formation_slot']
    col = (slot - 1) % 3 - 1
    row = (slot - 1) // 3 - 1
    origin = params['ally_origin'] if actor['team'] == 'ally' else params['enemy_origin']
    bx, by = params['basis_x'], params['basis_y']
    offset = actor.get('offset', [0.0, 0.0])
    return [origin[0] + bx[0] * col + by[0] * row + offset[0],
            origin[1] + bx[1] * col + by[1] * row + offset[1]]


def apply_left_back_enemy_origins(project: dict) -> None:
    """既存プロジェクトへ新しい標準位置基点を明示適用（Undoは呼び出し側）。"""
    params = project['stage_layout']['parameters']
    defaults = default_stage_parameters()
    params['enemy_origin'] = defaults['enemy_origin']
    params['ally_origin'] = defaults['ally_origin']
    project['stage_layout']['status'] = 'unverified'
    project['stage_layout']['note'] = (
        '敵＝画面左奥、味方＝画面右手前の仮配置に変更。原作実測値ではありません。'
    )



def valid_movement(movement: object) -> bool:
    """The end condition is arriving at the target, not an arbitrary timer."""
    if movement is None:
        return True
    if (not isinstance(movement, dict) or
            not {'target', 'speed_px_per_tick'} <= set(movement) or
            set(movement) - {'target', 'speed_px_per_tick', 'start_on'} or
            movement.get('start_on', 'motion_end') not in ('motion_start', 'motion_end')):
        return False
    target = movement.get('target')
    speed = movement.get('speed_px_per_tick')
    return (isinstance(target, list) and len(target) == 2 and
            all(type(v) in (int, float) and math.isfinite(v) and abs(v) <= 100000 for v in target) and
            type(speed) in (int, float) and math.isfinite(speed) and 0 < speed <= 10000)


def set_stage_movement(seq: dict, index: int, movement: dict | None) -> None:
    """After the selected motion, move until arrival, then apply the waiting time."""
    if not 0 <= index < len(seq.get('stages', [])) - 1:
        raise ValueError('移動は次のMotionが存在する段階にのみ指定できます。')
    if not valid_movement(movement):
        raise ValueError('移動先は有限なX/Y座標、速度は0より大きいpx/frameで指定してください。')
    entries = seq.setdefault('movement_after', [None] * len(seq['stages']))
    if len(entries) != len(seq['stages']):
        raise ValueError('Motionと移動区間の数が一致しません。')
    entries[index] = deepcopy(movement)
    seq['approved'] = False


def actor_world_at_tick(project: dict, actor_id: str, tick: int,
                        intervals: list[dict] | None = None) -> list[float]:
    """Exact, deterministic in-flight and arrived positions in game screen pixels."""
    actor = find_item(project.get('actors', []), actor_id)
    if actor is None:
        raise ValueError('位置を計算するActorが存在しません。')
    position = stage_world_position(project['stage_layout'], actor)
    if intervals is None:
        intervals, _, _ = resolve_timeline(project)
    for stage in intervals:
        if stage['actor_id'] != actor_id or not stage.get('movement_target'):
            continue
        start = stage['move_start_tick']
        end = stage['move_end_tick']
        if tick < start:
            break
        source = stage['movement_start']
        target = stage['movement_target']
        if end > start and tick < end:
            fraction = (tick - start) / (end - start)
            return [source[0] + (target[0] - source[0]) * fraction,
                    source[1] + (target[1] - source[1]) * fraction]
        position = list(target)
    return position


@dataclass(frozen=True)
class Issue:
    code: str
    message_ja: str
    source_path: str = ''
    recoverable: bool = True
    suggested_action: str = ''
    level: str = 'error'


def uid(prefix: str) -> str:
    return f'{prefix}_{uuid.uuid4().hex[:12]}'


def new_project() -> dict:
    project = {
        'schema_version': SCHEMA_VERSION,
        'kind': 'battle_motion_timing_project',
        'timebase': {'ticks_per_second': TICKS_PER_SECOND},
        'assets': {}, 'actors': [], 'sequences': [], 'markers': [],
        'stage_layout': {
            'status': 'unverified',
            'parameters': default_stage_parameters(),
            'note': '敵＝画面左奥、味方＝画面右手前の初期仮配置。原作の測定値ではありません。'
        },
        'source_evidence': {'notes': '未検証。元Viewerとの一致検証は未実施。'},
        'editor': {'zoom': 8.0, 'reference_path': '', 'snap': 1},
    }
    from .presets import ensure_library
    ensure_library(project)
    return project


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def _depth(value, depth=0):
    if depth > MAX_JSON_DEPTH:
        raise ValueError('JSONの階層が上限を超えています。')
    if isinstance(value, dict):
        for k, v in value.items():
            _depth(k, depth + 1)
            _depth(v, depth + 1)
    elif isinstance(value, list):
        for v in value:
            _depth(v, depth + 1)


def safe_json_load(path: Path, limit: int = MAX_PROJECT_BYTES):
    path = Path(path)
    if path.stat().st_size > limit:
        raise ValueError(f'ファイル容量が上限({limit}バイト)を超えています。')
    data = json.loads(path.read_text(encoding='utf-8'), parse_constant=lambda value: (_ for _ in ()).throw(ValueError(f'非有限数: {value}')))
    _depth(data)
    return data


def atomic_json_save(data: dict, path: Path) -> None:
    """Safe on same filesystem: write+fsync+os.replace+best-effort dir sync."""
    path = Path(path).resolve(strict=False)
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + '\n'
    if len(text.encode('utf-8')) > MAX_PROJECT_BYTES:
        raise ValueError('保存するJSONが容量上限を超えています。')
    temp_path = None
    try:
        with tempfile.NamedTemporaryFile('w', encoding='utf-8', newline='\n', dir=path.parent,
                                         prefix=f'.{path.name}.', suffix='.tmp', delete=False) as output:
            temp_path = Path(output.name)
            output.write(text)
            output.flush()
            os.fsync(output.fileno())
        # Roundtrip JSON check before replacing an existing file.
        if safe_json_load(temp_path) != data:
            raise ValueError('保存直前のJSON検査で内容が一致しません。')
        os.replace(temp_path, path)
        temp_path = None
        if os.name != 'nt':
            descriptor = os.open(path.parent, os.O_RDONLY)
            try:
                os.fsync(descriptor)
            finally:
                os.close(descriptor)
    finally:
        if temp_path is not None:
            temp_path.unlink(missing_ok=True)


def assert_distinct_output(target: Path, project: dict, project_path: Path | None = None) -> None:
    dest = Path(target).resolve(strict=False)
    protected = [Path(asset.get('local_path', '')).resolve(strict=False)
                 for asset in project['assets'].values() if asset.get('local_path')]
    protected.extend(Path(dep['local_path']).resolve(strict=False)
                     for asset in project['assets'].values()
                     for dep in asset.get('dependencies', []) if dep.get('local_path'))
    reference = project.get('editor', {}).get('reference_path')
    if reference:
        protected.append(Path(reference).resolve(strict=False))
    if project_path is not None:
        protected.append(Path(project_path).resolve(strict=False))
    if dest in protected:
        raise ValueError('元の素材ファイルまたはプロジェクトを上書きする保存先は指定できません。')


def find_item(items: list, item_id: str):
    return next((x for x in items if x['id'] == item_id), None)


def motion_info(project: dict, actor_id: str, motion: str) -> dict | None:
    actor = find_item(project['actors'], actor_id)
    if not actor:
        return None
    asset = project['assets'].get(actor.get('source_ref'))
    if not asset:
        return None
    armature = actor.get('armature_name')
    collection = asset.get('armatures', {})
    return collection.get(armature, {}).get(motion)


def new_actor(project: dict, asset_id: str, armature: str, team='ally', role='attacker') -> dict:
    if asset_id not in project['assets']:
        raise ValueError('選択した素材IDが見つかりません。')
    if team not in ('ally', 'enemy'):
        raise ValueError('陣営はallyまたはenemyです。')
    if armature not in project['assets'][asset_id]['armatures']:
        raise ValueError('選択したArmatureが見つかりません。')
    stem = Path(project['assets'][asset_id].get('relative_path', '')).stem
    side_match = re.search(r'_(l|r)(?:\(\d+\))?$', stem, flags=re.IGNORECASE)
    source_orientation = 'right' if side_match and side_match.group(1).lower() == 'r' else 'left'
    actor = {'id': uid('actor'), 'label': f'{"味方" if team == "ally" else "敵"} {role}', 
             'role': role, 'team': team, 'formation_slot': 1,
             'source_ref': asset_id, 'armature_name': armature, 'orientation': source_orientation,
             'offset': [0.0, 0.0], 'scale': 1.0, 'anchor': [0.5, 1.0]}
    project['actors'].append(actor)
    return actor


def prepare_relative_timing(project: dict) -> list[str]:
    """Upgrade v0.3 projects in memory without moving any authored event tick.

    The first conversion freezes the original global tick at the current pose;
    future motion duration edits track the chosen stage boundary. Report every
    conversion to the caller and require a new approval for export.
    """
    notes: list[str] = []
    for seq in project.get('sequences', []):
        stages = seq.get('stages', [])
        if not isinstance(stages, list):
            continue
        ids = seq.get('stage_ids')
        if not isinstance(ids, list) or len(ids) != len(stages) or len(set(ids)) != len(ids) or not all(isinstance(x, str) and x for x in ids):
            seq['stage_ids'] = [uid('stage') for _ in stages]
            notes.append(f'{seq.get("id", "Sequence")}: Motion識別子を設定しました。')
        seq.setdefault('movement_after', [None] * len(stages))
        waits = seq.get('wait_after_ticks')
        if waits is None:
            seq['wait_after_ticks'] = [0] * len(stages)
        for marker in project.get('markers', []):
            when = marker.get('when', {})
            if when.get('sequence_id') != seq.get('id') or when.get('anchor') not in ('stage_start','stage_end'):
                continue
            i = when.get('stage_index')
            if type(i) is int and 0 <= i < len(stages) and not when.get('stage_id'):
                when['stage_id'] = seq['stage_ids'][i]
    intervals, _, _ = resolve_timeline(project)
    if not intervals:
        return notes
    for marker in project.get('markers', []):
        when = marker.get('when', {})
        if when.get('anchor') != 'absolute':
            continue
        tick = when.get('tick')
        if type(tick) is not int or tick < 0:
            continue
        anchor = relative_when_for_tick(intervals, tick, marker.get('actor_id'))
        if anchor is None:
            continue
        marker['when'] = anchor
        marker['approved'] = False
        marker['evidence_status'] = 'unverified'
        notes.append(f'{marker.get("label", marker.get("id", "イベント"))}: {tick}fをMotion相対位置へ変換しました（再承認が必要）。')
    return notes


def relative_when_for_tick(intervals: list[dict], tick: int, actor_id: str | None = None) -> dict | None:
    """Select the nearest authored stage boundary, retaining the exact input tick."""
    if type(tick) is not int or not 0 <= tick <= MAX_TICKS:
        raise ValueError('イベント時刻は0以上の整数フレームで指定してください。')
    if not intervals:
        return None
    choices = [stage for stage in intervals if stage['actor_id'] == actor_id] if actor_id else []
    choices = choices or intervals
    # Prefer motion containing the playhead. Within it choose the nearest edge.
    inside = [s for s in choices if s['start_tick'] <= tick < s['end_tick']]
    candidates = inside or choices
    stage, anchor, baseline = min(
        ((s, a, s[key]) for s in candidates for a, key in
         (('stage_start','start_tick'),('stage_end','end_tick'))),
        key=lambda v: (abs(tick-v[2]), v[0]['start_tick'], 0 if v[1]=='stage_start' else 1)
    )
    return {'anchor': anchor, 'sequence_id': stage['sequence_id'],
            'stage_index': stage['stage_index'], 'stage_id': stage['stage_id'],
            'offset_ticks': tick - baseline}


def new_sequence(project: dict, actor_id: str, action: str) -> dict:
    if action not in ACTIONS and action != CUSTOM_ACTION:
        raise ValueError('Sequence種類が未対応です。')
    if find_item(project['actors'], actor_id) is None:
        raise ValueError('Actorが見つかりません。')
    motions = list(ACTIONS[action]) if action in ACTIONS else []
    if action == CUSTOM_ACTION:
        actor = find_item(project['actors'], actor_id)
        armature = project['assets'][actor['source_ref']].get('armatures', {}).get(actor['armature_name'], {})
        if not armature:
            raise ValueError('選択したActorに再生可能なMotionがありません。素材を確認してください。')
        motions = [next(iter(armature))]
    existing = next((seq for seq in project['sequences'] if seq['actor_id'] == actor_id), None)
    if existing is not None and action == CUSTOM_ACTION:
        existing['action'] = CUSTOM_ACTION
        existing['approved'] = False
        return existing
    if existing is not None:
        old_ids = existing.get('stage_ids', [])
        removed_ids = set(old_ids[len(motions):])
        if any(m.get('when', {}).get('sequence_id') == existing['id'] and
               m.get('when', {}).get('stage_id') in removed_ids for m in project['markers']):
            raise ValueError('新しい3段階Presetに存在しないMotionを参照するイベントがあります。基準Motionを先に変更してください。')
        ids = (old_ids[:len(motions)] + [uid('stage') for _ in range(max(0, len(motions)-len(old_ids)))])
        waits = existing.get('wait_after_ticks', [])[:len(motions)]
        waits = (waits + [0]*len(motions))[:len(motions)]
        waits[-1] = 0
        movement = (existing.get('movement_after', [])[:len(motions)] + [None]*len(motions))[:len(motions)]
        movement[-1] = None
        existing.update(action=action, stages=motions, stage_ids=ids,
                        wait_after_ticks=waits, movement_after=movement, loop_ends={}, approved=False)
        _repair_relative_indices(project, existing)
        return existing
    sequence = {'id': uid('sequence'), 'actor_id': actor_id, 'action': action,
                'start_tick': 0, 'stages': motions,
                'stage_ids': [uid('stage') for _ in motions],
                'wait_after_ticks': [0] * len(motions),
                'movement_after': [None] * len(motions),
                'loop_ends': {}, 'approved': False}
    project['sequences'].append(sequence)
    return sequence


def _check_sequence_editable(seq: dict) -> None:
    if seq.get('action') != CUSTOM_ACTION:
        raise ValueError('通常・特殊攻撃の3段階順は固定です。「自由編集へ切替」を使用してください。')


def reorder_stage(project: dict, sequence_id: str, source_index: int, target_index: int) -> None:
    seq = find_item(project['sequences'], sequence_id)
    if not seq:
        raise ValueError('Sequenceがありません。')
    _check_sequence_editable(seq)
    count = len(seq['stages'])
    if not (0 <= source_index < count and 0 <= target_index < count):
        raise ValueError('並べ替え先のMotionがありません。')
    if source_index == target_index:
        return
    # Loop overrides are indexed in v1; remap them together with stage identity.
    loops = {sid: seq.get('loop_ends', {}).get(str(i)) for i, sid in enumerate(seq['stage_ids'])}
    seq.setdefault('movement_after', [None] * len(seq['stages']))
    for field in ('stages', 'stage_ids', 'wait_after_ticks', 'movement_after'):
        item = seq[field].pop(source_index)
        seq[field].insert(target_index, item)
    seq['loop_ends'] = {str(i): loops[sid] for i, sid in enumerate(seq['stage_ids']) if loops[sid] is not None}
    seq['wait_after_ticks'][-1] = 0  # The last motion has no subsequent gap.
    seq['movement_after'][-1] = None
    _repair_relative_indices(project, seq)
    seq['approved'] = False


def _repair_relative_indices(project: dict, seq: dict) -> None:
    index_by_id = {sid: i for i, sid in enumerate(seq['stage_ids'])}
    for marker in project['markers']:
        when = marker.get('when', {})
        if when.get('sequence_id') == seq['id'] and when.get('anchor') in ('stage_start', 'stage_end'):
            if when.get('stage_id') in index_by_id:
                when['stage_index'] = index_by_id[when['stage_id']]
            marker['approved'] = False


def insert_stage(project: dict, sequence_id: str, motion: str, index: int | None = None) -> None:
    seq = find_item(project['sequences'], sequence_id)
    if seq is None:
        raise ValueError('Sequenceがありません。')
    _check_sequence_editable(seq)
    if motion not in MOTIONS or (seq.get('actor_id') and motion_info(project, seq['actor_id'], motion) is None):
        raise ValueError(f'選択したActorに「{motion}」がありません。')
    if len(seq['stages']) >= MAX_SEQUENCE_STAGES:
        raise ValueError(f'Motion数の上限は{MAX_SEQUENCE_STAGES}件です。')
    pos = len(seq['stages']) if index is None else index
    if type(pos) is not int or not 0 <= pos <= len(seq['stages']):
        raise ValueError('追加する位置が不正です。')
    if seq['stages']:
        # Keep existing wait on its original stage; trailing wait is always 0.
        pass
    seq.setdefault('movement_after', [None] * len(seq['stages']))
    seq['stages'].insert(pos, motion)
    seq['stage_ids'].insert(pos, uid('stage'))
    seq['movement_after'].insert(pos, None)
    seq['wait_after_ticks'].insert(pos, 0)
    seq['loop_ends'] = {str(int(k)+(int(k)>=pos)): v for k,v in seq.get('loop_ends', {}).items()}
    seq['wait_after_ticks'][-1] = 0
    seq['movement_after'][-1] = None
    _repair_relative_indices(project, seq)
    seq['approved'] = False


def remove_stage(project: dict, sequence_id: str, index: int) -> None:
    seq = find_item(project['sequences'], sequence_id)
    if seq is None:
        raise ValueError('Sequenceがありません。')
    _check_sequence_editable(seq)
    if len(seq['stages']) <= 1:
        raise ValueError('最後のMotionは削除できません。')
    if type(index) is not int or not 0 <= index < len(seq['stages']):
        raise ValueError('削除するMotionがありません。')
    sid = seq['stage_ids'][index]
    if any(m.get('when', {}).get('stage_id') == sid and m.get('when', {}).get('sequence_id') == sequence_id for m in project['markers']):
        raise ValueError('このMotionを参照するイベントがあります。先にイベントの基準Motionを変更してください。')
    seq.setdefault('movement_after', [None] * len(seq['stages']))
    for field in ('stages', 'stage_ids', 'wait_after_ticks', 'movement_after'):
        seq[field].pop(index)
    seq['loop_ends'] = {str(int(k)-(int(k)>index)): v for k,v in seq.get('loop_ends', {}).items() if int(k)!=index}
    seq['wait_after_ticks'][-1] = 0
    seq['movement_after'][-1] = None
    _repair_relative_indices(project, seq)
    seq['approved'] = False


def set_stage_wait(seq: dict, index: int, ticks: int) -> None:
    if type(ticks) is not int or ticks < 0 or ticks > MAX_TICKS:
        raise ValueError('待機時間は0以上の整数フレームで入力してください。')
    if not 0 <= index < len(seq.get('stages', [])) - 1:
        raise ValueError('待機時間は次のMotionがある段階だけに設定できます。')
    seq['wait_after_ticks'][index] = ticks
    seq['approved'] = False


def new_marker(project: dict, tick: int, kind='hit_visual', actor_id: str | None = None) -> dict:
    if kind not in EVENT_TYPES:
        raise ValueError('Marker種類が未対応です。')
    if type(tick) is not int or not 0 <= tick <= MAX_TICKS:
        raise ValueError('Markerの時刻は0以上の整数Frameです。')
    intervals, _, _ = resolve_timeline(project)
    when = relative_when_for_tick(intervals, tick, actor_id)
    if when is None:
        raise ValueError('イベントを追加する前にMotion Sequenceを作成してください。')
    marker = {'id': uid('marker'), 'type': kind, 'actor_id': actor_id,
              'track': kind, 'label': kind, 'when': when,
              'evidence_status': 'unverified', 'approved': False,
              'note': '', 'settings': {}}
    project['markers'].append(marker)
    return marker


def resolve_timeline(project: dict) -> tuple[list[dict], list[dict], list[Issue]]:
    """Resolve character-specific motion lengths, inter-stage waits and relative events."""
    intervals, resolved, issues = [], [], []
    for seq in project.get('sequences', []):
        cursor = seq.get('start_tick')
        if type(cursor) is not int or not 0 <= cursor <= MAX_TICKS:
            issues.append(Issue('SEQ_START', 'シーケンス開始Tickが不正です。', seq.get('id', ''), suggested_action='開始位置に0以上の整数を入力してください。'))
            continue
        motions = seq.get('stages', [])
        waits = seq.get('wait_after_ticks', [0]*len(motions))
        movements = seq.get('movement_after', [None]*len(motions))
        ids = seq.get('stage_ids', ['']*len(motions))
        if not isinstance(motions, list) or not isinstance(waits, list) or len(waits) != len(motions) or not isinstance(ids, list) or len(ids) != len(motions) or not isinstance(movements, list) or len(movements) != len(motions):
            issues.append(Issue('STAGE_SHAPE', 'Motionと待機時間の件数が一致しません。', seq.get('id', ''), suggested_action='Sequenceを再設定してください。'))
            continue
        actor = find_item(project.get('actors', []), seq.get('actor_id', ''))
        position = stage_world_position(project['stage_layout'], actor) if actor else [0.0, 0.0]
        for index, motion in enumerate(motions):
            info = motion_info(project, seq.get('actor_id', ''), motion)
            if info is None:
                issues.append(Issue('MOTION_MISSING', f'モーション「{motion}」を参照素材で確認できません。', seq.get('id', ''), suggested_action='素材とArmatureを確認してください。'))
                break
            duration = info.get('duration')
            if type(duration) is not int or duration <= 0:
                issues.append(Issue('MOTION_DURATION', f'モーション「{motion}」の長さが未確定です。', seq.get('id', ''), suggested_action='有効なFrameDataを含むExportJsonを指定してください。'))
                break
            if info.get('loop', False):
                duration = seq.get('loop_ends', {}).get(str(index), 0)
                if type(duration) is not int or duration <= 0:
                    issues.append(Issue('LOOP_END', f'ループモーション「{motion}」の終了Frameを明示してください。', seq.get('id', ''), suggested_action='詳細設定でループ終了Frameを指定してください。'))
                    break
            gap = waits[index]
            if type(gap) is not int or not 0 <= gap <= MAX_TICKS or (index == len(motions) - 1 and gap != 0):
                issues.append(Issue('STAGE_WAIT', f'「{motion}」終了後の待機フレームが不正です。', seq.get('id', ''), suggested_action='次のMotionとの待機時間に0以上の整数を設定してください。'))
                break
            movement = movements[index]
            if not valid_movement(movement) or (index == len(motions) - 1 and movement is not None):
                issues.append(Issue('MOVE_INVALID', f'「{motion}」の移動先・速度を確認してください。最後のMotionには移動区間を付けられません。', seq.get('id', ''), suggested_action='移動先X/Yと正の速度px/frameを再入力してください。'))
                break
            target = list(movement['target']) if movement else None
            distance = math.hypot(target[0] - position[0], target[1] - position[1]) if target else 0.0
            travel_frames = (distance / movement['speed_px_per_tick']) if movement else 0.0
            if not math.isfinite(travel_frames) or travel_frames > MAX_TICKS:
                issues.append(Issue('MOVE_DURATION', '移動距離と速度による到着時間が上限を超えています。',
                                    seq.get('id', ''), suggested_action='移動速度または目的地を確認してください。'))
                break
            movement_ticks = max(1, math.ceil(travel_frames - 1e-9)) if distance else 0
            motion_end = cursor + duration
            move_start = cursor if movement and movement.get('start_on') == 'motion_start' else motion_end
            move_end = move_start + movement_ticks
            next_start = max(motion_end, move_end) + gap
            if next_start > MAX_TICKS:
                issues.append(Issue('SEQ_OVERFLOW', '移動を含むタイムライン長が上限を超えています。'))
                break
            intervals.append({'sequence_id': seq['id'], 'actor_id': seq['actor_id'],
                              'stage_index': index, 'stage_id': ids[index], 'motion': motion,
                              'start_tick': cursor, 'end_tick': motion_end,
                              'move_start_tick': move_start, 'move_end_tick': move_end,
                              'movement_start': list(position), 'movement_target': target,
                              'movement_ticks': movement_ticks,
                              'wait_after_ticks': gap, 'next_start_tick': next_start})
            cursor = next_start
            if target is not None:
                position = list(target)
    index_by_id = {(s['sequence_id'], s['stage_id']): s for s in intervals if s['stage_id']}
    index_by_order = {(s['sequence_id'], s['stage_index']): s for s in intervals}
    for marker in project.get('markers', []):
        when = marker.get('when', {})
        if when.get('anchor') not in ('stage_start', 'stage_end'):
            issues.append(Issue('MARKER_ANCHOR', '表示イベントは必ずMotionの開始または終了を基準にしてください。', marker.get('id', ''), suggested_action='イベントの基準Motionを選択してください。'))
            continue
        stage = (index_by_id.get((when.get('sequence_id'), when.get('stage_id')))
                 if when.get('stage_id') else index_by_order.get((when.get('sequence_id'), when.get('stage_index'))))
        offset = when.get('offset_ticks')
        if stage is None or type(offset) is not int or (when.get('stage_id') and when.get('stage_index') != stage['stage_index']):
            issues.append(Issue('MARKER_STAGE', 'イベントの基準Motionがありません、または参照が一致しません。', marker.get('id', ''), suggested_action='イベントの基準Motionを再選択してください。'))
            continue
        tick = (stage['start_tick'] if when['anchor'] == 'stage_start' else stage['end_tick']) + offset
        if not 0 <= tick <= MAX_TICKS:
            issues.append(Issue('MARKER_TIME', 'イベント時刻を解決できません。', marker.get('id', ''), suggested_action='相対Offsetを確認してください。'))
            continue
        resolved.append({'id': marker['id'], 'tick': tick, 'marker': marker})
    return intervals, resolved, issues


def validate_project(project: dict, for_export=False) -> list[Issue]:
    issues: list[Issue] = []

    def add(code, msg, path='', action='', level='error'):
        issues.append(Issue(code, msg, path, True, action, level))

    if not isinstance(project, dict) or project.get('schema_version') != SCHEMA_VERSION or project.get('kind') != 'battle_motion_timing_project':
        return [Issue('SCHEMA_VERSION', 'プロジェクト形式またはschema_versionが非対応です。', suggested_action='schema_version: 1の調整プロジェクトを選択してください。')]
    if project.get('timebase') != {'ticks_per_second': TICKS_PER_SECOND}:
        add('TIMEBASE', '時間軸は60 ticks/secondでなければなりません。')
    for name, expected in [('assets', dict), ('actors', list), ('sequences', list), ('markers', list), ('stage_layout', dict)]:
        if not isinstance(project.get(name), expected):
            add('DATA_SHAPE', f'「{name}」のデータ形式が不正です。')
    if any(i.level == 'error' for i in issues):
        return issues
    seen = set()
    for name in ('actors', 'sequences', 'markers'):
        for item in project[name]:
            if not isinstance(item, dict) or not isinstance(item.get('id'), str) or not item['id'] or item['id'] in seen:
                add('DUPLICATE_ID', f'{name}にID欠落または重複があります。')
            else:
                seen.add(item['id'])
    for aid, asset in project['assets'].items():
        if not isinstance(asset, dict):
            add('ASSET_SHAPE', f'素材「{aid}」の形式が不正です。')
            continue
        if not isinstance(asset.get('sha256'), str) or len(asset['sha256']) != 64:
            add('HASH_MISSING', f'素材「{aid}」のSHA-256がありません。')
        location = asset.get('local_path')
        if not location or not Path(location).is_file():
            add('ASSET_MISSING', f'素材「{aid}」が見つかりません。', str(location), '素材の再指定を実行してください。')
        elif sha256_file(Path(location)) != asset.get('sha256'):
            add('ASSET_CHANGED', f'素材「{aid}」の内容が保存時と異なります。', location, '元の素材に戻すか再指定してください。')
        for unresolved in asset.get('unresolved_references', []):
            add('ASSET_UNRESOLVED', f'素材参照が未解決です: {unresolved}', aid, '元の素材を選択し、再読み込みしてください。')
        for dependency in asset.get('dependencies', []):
            loc = dependency.get('local_path', '')
            if not loc or not Path(loc).is_file() or sha256_file(Path(loc)) != dependency.get('sha256'):
                add('DEPENDENCY_MISSING', f'依存素材が欠落または変更されています: {dependency.get("relative_path", "不明")}', loc, '素材の再指定か再読込を実行してください。')
    for actor in project['actors']:
        if actor.get('source_ref') not in project['assets']:
            add('ACTOR_ASSET', f'Actor「{actor.get("id", "") }」の素材参照が不正です。')
        if actor.get('team') not in ('ally', 'enemy') or type(actor.get('formation_slot')) is not int or not 1 <= actor['formation_slot'] <= 9:
            add('FORMATION', '陣営またはFormation番号が不正です。')
        for v in actor.get('offset', []) + [actor.get('scale', 0)]:
            if not isinstance(v, (int, float)) or isinstance(v, bool) or not math.isfinite(v):
                add('ACTOR_COORD', 'Actor座標または倍率が非有限数です。')
        if actor.get('scale', 0) <= 0:
            add('ACTOR_SCALE', '表示倍率は0より大きい値にしてください。')
    for seq in project['sequences']:
        action = seq.get('action')
        if action in ACTIONS:
            if seq.get('stages') != list(ACTIONS[action]):
                add('STAGE_ORDER', '確定済み攻撃3段階の順序が仕様と一致しません。', seq.get('id', ''), '通常/特殊攻撃テンプレートを使ってください。')
        elif action == CUSTOM_ACTION:
            if not 1 <= len(seq.get('stages', [])) <= MAX_SEQUENCE_STAGES:
                add('STAGE_COUNT', '自由編集Sequenceには1～64件のMotionが必要です。', seq.get('id', ''))
        else:
            add('STAGE_ORDER', 'Sequenceの種類が不正です。', seq.get('id', ''))
        stage_ids = seq.get('stage_ids', [])
        if not isinstance(stage_ids, list) or len(stage_ids) != len(seq.get('stages', [])) or len(set(stage_ids)) != len(stage_ids) or not all(isinstance(sid, str) and sid for sid in stage_ids):
            add('STAGE_IDS', 'Motion識別子が欠落または重複しています。', seq.get('id',''))
        waits = seq.get('wait_after_ticks', [])
        if not isinstance(waits, list) or len(waits) != len(seq.get('stages', [])):
            add('STAGE_WAITS', 'Motion待機時間の件数が一致しません。', seq.get('id',''))
        elif any(type(v) is not int or not 0 <= v <= MAX_TICKS for v in waits) or (waits and waits[-1] != 0):
            add('STAGE_WAIT', '待機時間は次のMotionまでの0以上の整数フレームです。末尾は0です。', seq.get('id',''))
        movements = seq.get('movement_after', [None] * len(seq.get('stages', [])))
        if (not isinstance(movements, list) or len(movements) != len(seq.get('stages', [])) or
                any(not valid_movement(move) for move in movements) or (movements and movements[-1] is not None)):
            add('MOVE_INVALID', 'Motion間の移動設定が不正です。移動先と速度を確認してください。', seq.get('id', ''))
        if find_item(project['actors'], seq.get('actor_id')) is None:
            add('SEQUENCE_ACTOR', 'シーケンスのActorが存在しません。')
    intervals, resolved, time_issues = resolve_timeline(project)
    issues.extend(time_issues)
    ranges = {}
    for i in intervals:
        lo, hi = ranges.get(i['sequence_id'], (i['start_tick'], i['end_tick']))
        ranges[i['sequence_id']] = min(lo, i['start_tick']), max(hi, i['end_tick'])
    for item in resolved:
        marker = item['marker']
        if marker.get('type') not in EVENT_TYPES:
            add('EVENT_TYPE', '未対応のMarker種類が含まれています。', marker['id'])
        if marker.get('actor_id') is not None and find_item(project['actors'], marker['actor_id']) is None:
            add('MARKER_ACTOR', 'Markerの対象Actorが存在しません。', marker['id'])
        when = marker.get('when', {})
        if when.get('anchor') not in ('stage_start', 'stage_end'):
            add('MARKER_ANCHOR', 'Markerの時刻参照形式が不正です。', marker['id'])
        elif (when.get('sequence_id'), when.get('stage_index')) not in {(i['sequence_id'], i['stage_index']) for i in intervals}:
            add('MARKER_STAGE', 'Marker参照Stageがありません。', marker['id'])
        if marker.get('evidence_status') not in EVIDENCE_STATUSES:
            add('EVIDENCE_STATUS', 'Markerの根拠状態が不正です。', marker['id'])
        if ranges and not any(lo <= item['tick'] < hi for lo, hi in ranges.values()):
            if not marker.get('out_of_range_approved', False):
                add('MARKER_OUTSIDE', f'Marker「{marker.get("label", "") }」はSequence範囲外です。', marker['id'], '時刻を調整するか、明示的に例外承認してください。', 'error' if for_export else 'warning')
        if for_export and marker['type'] != 'annotation' and (not marker.get('approved') or marker.get('evidence_status') not in ('observed', 'adopted')):
            add('MARKER_UNAPPROVED', f'Marker「{marker.get("label", "") }」が未承認です。', marker['id'], '根拠状態を観測済みまたは採用済みにし、書出し承認してください。')
        if marker['type'] == 'reaction_motion' and marker.get('settings', {}).get('motion') not in MOTIONS:
            add('REACTION_MOTION', '被弾演出のMotionを明示的に選択してください。', marker['id'])
        if for_export and marker['type'] in ('voice_request', 'se_request'):
            value = marker.get('settings', {}).get('voice_identifier')
            if not isinstance(value, str) or not value.strip() or len(value) > 128:
                add('VOICE_IDENTIFIER' if marker['type'] == 'voice_request' else 'SE_IDENTIFIER',
                    'Voice/SE要求には明示的な名前または番号を指定してください。', marker['id'],
                    'タイミング調整欄の「Voice名 / 番号」を入力して表示内容を反映してください。')
    if for_export:
        layout = project['stage_layout']
        if layout.get('status') not in ('observed', 'adopted'):
            add('LAYOUT_UNVERIFIED', 'Stage配置が未確認です。', action='レイアウトの根拠を確認し、明示的に採用してください。')
        params = layout.get('parameters')
        if not isinstance(params, dict) or not all(k in params for k in ('ally_origin','enemy_origin','basis_x','basis_y','foot_anchor','global_scale')):
            add('LAYOUT_PARAMS', '書出し用Stage配置パラメータが足りません。')
        elif not all(isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v)
                     for value in params.values() for v in (value if isinstance(value, list) else [value])):
            add('LAYOUT_FINITE', 'Stage配置パラメータに不正な数値があります。')
        if not project['sequences']:
            add('SEQUENCE_EMPTY', '書出し可能な攻撃Sequenceがありません。')
        if any(not s.get('approved') for s in project['sequences']):
            add('SEQUENCE_UNAPPROVED', '攻撃Sequenceの採用確認が未完了です。', action='攻撃シーケンスの「採用する」を有効にしてください。')
        if any(len([i for i in intervals if i['sequence_id'] == s['id']]) != len(s.get('stages', [])) for s in project['sequences']):
            add('STAGES_INCOMPLETE', 'Motionを完全に解決できないSequenceがあります。')
    return issues


def make_export(project: dict) -> dict:
    issues = validate_project(project, for_export=True)
    errors = [i for i in issues if i.level == 'error']
    if errors:
        raise ValueError('書出し検証に失敗しました:\n' + '\n'.join(f'[{i.code}] {i.message_ja}' for i in errors))
    exported = {k: deepcopy(project[k]) for k in ('schema_version','timebase','actors','sequences','markers','stage_layout','source_evidence')}
    exported['kind'] = 'battle_motion_timing_export'
    exported['assets'] = {}
    for aid, asset in project['assets'].items():
        exported['assets'][aid] = {k: deepcopy(asset[k]) for k in ('type','relative_path','sha256')}
        exported['assets'][aid]['dependencies'] = [{k: x[k] for k in ('type','relative_path','sha256')}
                                                  for x in asset.get('dependencies', [])]
    # Source-origin evidence only; no local absolute paths, editor state, or preview corrections.
    for actor in exported['actors']:
        actor.pop('label', None)
        actor.pop('role', None)
    for marker in exported['markers']:
        if marker['type'] == 'annotation':
            continue
        marker.pop('note', None)  # notes are editorial, not runtime control
        # Damage amount is only a visual preview input, never a game result.
        marker.get('settings', {}).pop('preview_number', None)
    exported['markers'] = [m for m in exported['markers'] if m['type'] != 'annotation']
    intervals, resolved, _ = resolve_timeline(project)
    tick_map = {x['id']: x['tick'] for x in resolved}
    for marker in exported['markers']:
        marker['resolved_tick'] = tick_map[marker['id']]
    exported['resolved_stages'] = intervals
    return exported
