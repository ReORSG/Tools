"""Bundle static UI and Formation Studio into one in-memory HTML document.

pywebview receives html= instead of a local path or URL. This intentionally
avoids pywebview's optional built-in static HTTP server and the file:// origin.
"""
from __future__ import annotations

import base64
import json
from pathlib import Path

from .preview_wasm import preview_wasm_bytes

WEB_ROOT = Path(__file__).resolve().parent.parent / 'web'


def build_html(web_root: Path = WEB_ROOT) -> str:
    html = (web_root / 'index.html').read_text(encoding='utf-8')
    css = (web_root / 'styles.css').read_text(encoding='utf-8')
    js = (web_root / 'app.js').read_text(encoding='utf-8')
    scene_js = (web_root / 'scene_editor.js').read_text(encoding='utf-8')
    motion_js = (web_root / 'motion_stage.js').read_text(encoding='utf-8')
    atlas_js = (web_root / 'atlas_viewer.js').read_text(encoding='utf-8')
    gacha_js = (web_root / 'gacha_editor.js').read_text(encoding='utf-8')
    character_js = (web_root / 'character_master_editor.js').read_text(encoding='utf-8')
    extra_master_js = (web_root / 'extra_master_editors.js').read_text(encoding='utf-8')
    description_parser_js = (web_root / 'master_description_parser.js').read_text(encoding='utf-8')
    quest_routes_js = (web_root / 'quest_route_editor.js').read_text(encoding='utf-8')
    formation = (web_root / 'formation_studio.html').read_bytes()
    formation_b64 = base64.b64encode(formation).decode('ascii')
    preview_b64 = base64.b64encode(preview_wasm_bytes()).decode('ascii')
    inline_setup = ('<script>window.__FORMATION_HTML_B64__='
                    + json.dumps(formation_b64) + ';window.__SCENE_PREVIEW_WASM_B64__='
                    + json.dumps(preview_b64) + ';</script>')
    inline_app = '<script>' + js.replace('</script', '<\\/script') + '</script>'
    inline_scene = '<script>' + scene_js.replace('</script', '<\\/script') + '</script>'
    inline_motion = '<script>' + motion_js.replace('</script', '<\\/script') + '</script>'
    inline_atlas = '<script>' + atlas_js.replace('</script', '<\\/script') + '</script>'
    inline_gacha = '<script>' + gacha_js.replace('</script', '<\\/script') + '</script>'
    inline_character = '<script>' + character_js.replace('</script', '<\\/script') + '</script>'
    inline_extra_master = '<script>' + extra_master_js.replace('</script', '<\\/script') + '</script>'
    inline_description_parser = '<script>' + description_parser_js.replace('</script', '<\\/script') + '</script>'

    inline_quest_routes = '<script>' + quest_routes_js.replace('</script', '<\\/script') + '</script>'
    assert '<link rel="stylesheet" href="/web/styles.css">' in html
    assert '<script defer src="/web/app.js"></script>' in html
    assert '<script defer src="/web/gacha_editor.js"></script>' in html
    assert '<script defer src="/web/character_master_editor.js"></script>' in html
    assert '<script defer src="/web/extra_master_editors.js"></script>' in html
    assert '<script defer src="/web/master_description_parser.js"></script>' in html
    assert '<script defer src="/web/scene_editor.js"></script>' in html
    assert '<script defer src="/web/motion_stage.js"></script>' in html
    assert '<script defer src="/web/atlas_viewer.js"></script>' in html
    html = html.replace('<link rel="stylesheet" href="/web/styles.css">', '<style>' + css + '</style>')
    html = html.replace('<script defer src="/web/app.js"></script>', inline_setup)
    html = html.replace('<script defer src="/web/gacha_editor.js"></script>', '')
    html = html.replace('<script defer src="/web/quest_route_editor.js"></script>', '')
    html = html.replace('<script defer src="/web/character_master_editor.js"></script>', '')
    html = html.replace('<script defer src="/web/extra_master_editors.js"></script>', '')
    html = html.replace('<script defer src="/web/master_description_parser.js"></script>', '')
    html = html.replace('<script defer src="/web/scene_editor.js"></script>', '')
    html = html.replace('<script defer src="/web/motion_stage.js"></script>', '')
    html = html.replace('<script defer src="/web/atlas_viewer.js"></script>', '')
    html = html.replace('</body>', inline_app + '\n' + inline_scene + '\n' + inline_motion + '\n' + inline_atlas + '\n' + inline_gacha + '\n' + inline_character + '\n' + inline_description_parser + '\n' + inline_extra_master + '\n' + inline_quest_routes + '\n</body>', 1)
    # All images are supplied by the validated Python bridge as data URIs.
    # Neither external connections nor local filesystem URLs are required.
    csp = ('<meta http-equiv="Content-Security-Policy" content="'
           "default-src 'none'; img-src data:; media-src data:; "
           "script-src 'unsafe-inline' 'wasm-unsafe-eval'; "
           "style-src 'unsafe-inline'; frame-src 'self' about:; "
           "connect-src 'none'; object-src 'none'; base-uri 'none'; "
           "form-action 'none'\">")
    html = html.replace('<meta charset="UTF-8">', '<meta charset="UTF-8">\n' + csp, 1)
    return html
