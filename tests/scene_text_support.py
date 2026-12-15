"""Shared real-font and Scene fixtures for asset text tests."""
from pathlib import Path
import shutil
from PIL import ImageFont

def find_font():
    candidates = (
        '/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc',
        'DejaVuSans.ttf', 'arial.ttf', 'YuGothR.ttc',
    )
    for candidate in candidates:
        try:
            font = ImageFont.truetype(candidate, 24)
            path = Path(font.path)
            if path.is_file():
                return path
        except (OSError, ValueError, TypeError):
            pass
    return None


def make_label(font='./assets/fonts/ui.ttf', **overrides):
    result = {'text': 'Start\nQuest', 'offset_x': 12.5, 'offset_y': -20,
              'font': font, 'font_size': 32, 'color': '#33AA77CC'}
    result.update(overrides)
    return result


def make_scene(label):
    image = {'file': './assets/ui.png', 'px': 200, 'py': 40,
             'sx': 1, 'sy': 1, 'rotate': 0, 'texts': [label]}
    return {'version': 2, 'scene': 'text_test',
            'assets': {'background': {}, 'bgm': {}, 'se': {}, 'animation': {},
                       'ui': {'image': {'panel': image}, 'button': {}, 'toggle button': {}, 'window': {}}},
            'asset_order': ['ui.image.panel'], 'critical': ['ui.image.panel'], 'prefetch': []}


def install_font(root, font):
    folder = root/'assets/fonts'
    folder.mkdir(parents=True)
    target = folder/('ui'+font.suffix.lower())
    shutil.copyfile(font, target)
    return './'+target.relative_to(root).as_posix()


