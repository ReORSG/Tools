"""Asset-attached text: Scene v2 format, project-font validation and preview.

The PNG is transient; only text, local offset, original font path, size and RGBA
color are saved. No OS-font substitution, generated asset or filesystem writes.
"""
from __future__ import annotations

import base64
import io
import re
from functools import lru_cache
from itertools import islice
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from . import scene_logic
from .asset_dictionary import validate_asset_path
from .paths import checked_path, FONT_EXTENSIONS
from .storage import MAX_READ, read_bytes
from .scene_source_migration import is_generated_path

TEXT_FIELDS = frozenset({'text', 'offset_x', 'offset_y', 'font', 'font_size', 'color'})
TEXT_OWNER_GROUPS = ('image', 'button', 'toggle button', 'window', 'animation')
MAX_OWNER_TEXTS = 32
MAX_SCENE_TEXTS = 4096
MAX_TEXT_LENGTH = 2048
MAX_TEXT_LINES = 32
MAX_FONT_SIZE = 512
MAX_OFFSET = 1_000_000
MAX_SCENE_TEXT_PIXELS = 67_108_864
MAX_FONT_BYTES = MAX_READ
MAX_SHOW_DEPTH = 8
RGBA_HEX = re.compile(r'#[0-9A-Fa-f]{8}\Z')


def font_path(value: object) -> str:
    if (not isinstance(value, str) or len(value) > 4096
            or not value.startswith('./assets/') or Path(value).suffix.lower() not in FONT_EXTENSIONS
            or is_generated_path(value)):
        raise ValueError('フォントは ./assets/ 配下のTTF・OTF・TTCファイルを指定してください。')
    validate_asset_path(value[len('./assets/'):])
    return value[2:]


def text_errors(label: object) -> list[str]:
    if not isinstance(label, dict) or set(label) != TEXT_FIELDS:
        return ['テキストの設定項目が不足または過剰です。']
    issues = []
    text = label['text']
    if (not isinstance(text, str) or not text.strip()
            or len(text) > MAX_TEXT_LENGTH or text.count('\n') >= MAX_TEXT_LINES
            or any((ord(c) < 32 and c != '\n') or ord(c) == 127
                   or 0xD800 <= ord(c) <= 0xDFFF for c in text)):
        issues.append(f'文字列は空白のみを除く{MAX_TEXT_LENGTH}文字・{MAX_TEXT_LINES}行以下にしてください。')
    for key in ('offset_x', 'offset_y'):
        value = label[key]
        if type(value) not in (int, float) or not -MAX_OFFSET <= value <= MAX_OFFSET:
            issues.append(f'{key}は±{MAX_OFFSET}の範囲の有限数で指定してください。')
    size = label['font_size']
    if type(size) is not int or not 1 <= size <= MAX_FONT_SIZE:
        issues.append(f'フォントサイズは1～{MAX_FONT_SIZE}pxの整数で指定してください。')
    try:
        font_path(label['font'])
    except ValueError as error:
        issues.append(str(error))
    color = label['color']
    if not isinstance(color, str) or not RGBA_HEX.fullmatch(color):
        issues.append('色は #RRGGBBAA 形式で指定してください。')
    return issues


def iter_text_owners(document):
    if not isinstance(document, dict):
        return
    assets = document.get('assets')
    if not isinstance(assets, dict):
        return
    ui = assets.get('ui')
    if not isinstance(ui, dict):
        return
    pending = []
    for group in TEXT_OWNER_GROUPS:
        entries = assets.get('animation', {}) if group == 'animation' else ui.get(group, {})
        if isinstance(entries, dict):
            for name, record in entries.items():
                if isinstance(record, dict):
                    ref = f'animation.{name}' if group == 'animation' else f'ui.{group}.{name}'
                    pending.append((ref, group, record, 0))
    while pending:
        ref, group, record, depth = pending.pop()
        yield ref, record
        if group != 'toggle button' or depth >= MAX_SHOW_DEPTH:
            continue
        events = record.get('events')
        if not isinstance(events, list):
            continue
        for index, event in enumerate(events):
            if not isinstance(event, dict) or event.get('type') != 'show':
                continue
            spec = event.get('asset')
            if isinstance(spec, dict) and spec.get('group') in TEXT_OWNER_GROUPS and isinstance(spec.get('data'), dict):
                pending.append((f'{ref}.events[{index}].asset.data', spec['group'], spec['data'], depth+1))


def document_text_errors(document) -> list[str]:
    issues = []
    count = 0
    for ref, record in iter_text_owners(document):
        if 'texts' not in record:
            continue
        labels = record['texts']
        if not isinstance(labels, list) or len(labels) > MAX_OWNER_TEXTS:
            issues.append(f'{ref}.texts: テキストはアセットごとに{MAX_OWNER_TEXTS}個以下の配列で指定してください。')
            continue
        count += len(labels)
        if count > MAX_SCENE_TEXTS:
            issues.append(f'テキストはシーン全体で{MAX_SCENE_TEXTS}個以下にしてください。')
            break
        for index, label in enumerate(labels):
            issues.extend(f'{ref}.texts[{index}]: {msg}' for msg in text_errors(label))
    return issues


def _load_font(root: Path, reference: str, size: int):
    relative = font_path(reference)
    checked_path(root, 'font', relative, must_exist=True)
    raw = read_bytes(root, relative, MAX_FONT_BYTES)
    try:
        # TTC uses the first face; same explicit asset and face in all previews.
        return ImageFont.truetype(io.BytesIO(raw), size=size, index=0)
    except (OSError, ValueError) as error:
        raise ValueError('フォントファイルを読み込めません。TTF・OTF・TTCの内容を確認してください。') from error


def _measure_text(label: dict, font):
    spacing = max(1, label['font_size'] // 5)
    with Image.new('RGBA', (1, 1)) as pixel:
        bounds = ImageDraw.Draw(pixel).multiline_textbbox(
            (0, 0), label['text'], font=font, spacing=spacing, align='center')
    return bounds, spacing


def _checked_raster(raster):
    if raster is None:
        raise ValueError('テキストの描画範囲が上限（8192px・16,777,216画素）を超えています。')
    return raster


def document_text_resource_errors(root: Path, document) -> list[str]:
    # Structural errors are reported by document_text_errors first.
    if document_text_errors(document):
        return []
    issues = []
    seen = set()
    total_pixels = 0
    # Bound the number of simultaneously retained font byte buffers.
    @lru_cache(maxsize=4)
    def get_font(reference, size):
        return _load_font(root, reference, size)

    def measurements():
        for ref, record in iter_text_owners(document):
            for index, label in enumerate(record.get('texts', [])):
                key = (label['text'], label['font'], label['font_size'], label['color'].upper())
                if key in seen:
                    continue
                reference = f'{ref}.texts[{index}]'
                try:
                    bounds, _ = _measure_text(label, get_font(label['font'], label['font_size']))
                except (OSError, ValueError, TypeError, OverflowError) as error:
                    yield reference, None, str(error)
                else:
                    seen.add(key)
                    yield reference, bounds, None

    pending = measurements()
    while batch := list(islice(pending, MAX_OWNER_TEXTS)):
        bounds = [entry[1] for entry in batch if entry[1] is not None]
        rasters = iter(scene_logic.call('text-raster-bounds', bounds)) if bounds else iter(())
        for reference, _, error in batch:
            if error is not None:
                issues.append(f'{reference}: {error}')
                continue
            try:
                (width, height), _ = _checked_raster(next(rasters))
            except ValueError as error:
                issues.append(f'{reference}: {error}')
                continue
            total_pixels += width * height
            if total_pixels > MAX_SCENE_TEXT_PIXELS:
                issues.append(f'{reference}: シーンのテキスト描画合計が{MAX_SCENE_TEXT_PIXELS}画素を超えています。')
                return issues
    return issues


def text_raster(root: Path, label: dict) -> dict:
    errors = text_errors(label)
    if errors:
        raise ValueError(errors[0])
    font = _load_font(root, label['font'], label['font_size'])
    bounds, spacing = _measure_text(label, font)
    (width, height), (x, y) = _checked_raster(scene_logic.call('text-raster-bounds', [bounds])[0])
    rgba = tuple(int(label['color'][i:i+2], 16) for i in (1, 3, 5, 7))
    image = Image.new('RGBA', (width, height))
    ImageDraw.Draw(image).multiline_text((x, y), label['text'], fill=rgba,
                                        font=font, spacing=spacing, align='center')
    output = io.BytesIO()
    image.save(output, 'PNG')
    return {'image': 'data:image/png;base64,' + base64.b64encode(output.getvalue()).decode('ascii'),
            'width': width, 'height': height}
