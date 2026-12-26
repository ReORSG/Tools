"""Editor-side Scene limits and diagnostic shape."""
import re

SCENE_NAME = re.compile(r"^[\w.-]{1,128}$", re.UNICODE)
SHOW_EXISTING_EVENT = 'show_existing'
SCROLL_EVENTS = frozenset({'show_scroll_group', 'hide_scroll_group', 'toggle_scroll_group'})
VALID_WIDGETS = ('image', 'button', 'toggle button', 'window')
WIDGET_RECORD_GROUPS = ('image', 'button', 'toggle button', 'window', 'animation')
MAX_EVENTS = 500
MAX_SHOW_DEPTH = 8
MAX_SCROLL_GROUPS = 128
SCROLL_CENTER_LIMIT = 1_000_000


def issue(items: list[dict], message: str) -> None:
    items.append({'severity': 'error', 'message': message})
