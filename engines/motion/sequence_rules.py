"""Shared identifiers, stage vocabulary and movement constraints for motion sequences."""
from __future__ import annotations

import math
import uuid

MOTIONS = ('attack', 'attack2', 'attack_in', 'attack_out', 'damage', 'dead',
           'def_damage', 'def_wait', 'entry', 'escape', 'flatline', 'landing',
           'run', 'skill_all', 'skill_in', 'skill_out', 'wait', 'win')
EVENT_TYPES = ('hit_visual', 'damage_number', 'reaction_motion',
               'movement_start', 'movement_end', 'cutin_show', 'cutin_hide',
               'particle_show', 'particle_hide', 'voice_request', 'se_request',
               'camera_shake', 'annotation')
ACTIONS = {'normal_attack': ('attack_in', 'attack', 'attack_out'),
           'special_attack': ('attack_in', 'attack2', 'attack_out')}
CUSTOM_ACTION = 'custom_sequence'
MAX_SEQUENCE_STAGES = 64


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


def uid(prefix: str) -> str:
    return f'{prefix}_{uuid.uuid4().hex[:12]}'
