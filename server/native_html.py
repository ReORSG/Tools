"""Bundle static UI and Formation Studio into one in-memory HTML document.

pywebview receives html= instead of a local path or URL. This intentionally
avoids pywebview's optional built-in static HTTP server and the file:// origin.
"""
from __future__ import annotations

import base64
import json
from pathlib import Path

WEB_ROOT = Path(__file__).resolve().parent.parent / 'web'


def build_html(web_root: Path = WEB_ROOT) -> str:
    html = (web_root / 'index.html').read_text(encoding='utf-8')
    css = (web_root / 'styles.css').read_text(encoding='utf-8')
    # Only packaged scripts are allowed. Keep the bootstrap after all feature definitions.
    scripts = (
        'runtime/wasm.js',
        'app.js',
        'publishing/export.js',
        'workspace/files.js',
        'quest/files.js',
        'scene/filename.js',
        'workspace/documents.js',
        'quest/rewards.js',
        'formation/host.js',
        'quest/status.js',
        'quest/placement/metadata.js',
        'quest/generator.js',
        'quest/placement/waves.js',
        'quest/placement/sprite.js',
        'quest/items.js',
        'quest/placement/enemies.js',
        'motion/editor.js',
        'scene/runtime/wasm.js',
        'scene/canvas/placement.js',
        'scene/canvas/window.js',
        'scene/forms/transition.js',
        'scene/forms/folders.js',
        'scene/audio/playback.js',
        'scene/audio/dialog.js',
        'scene/text/raster_cache.js',
        'scene/canvas/uv.js',
        'scene/animation/playback.js',
        'scene/animation/sheets.js',
        'scene/editor.js',
        'viewer/atlas_viewer.js',
        'motion/stage.js',
        'masters/character.js',
        'masters/additional.js',
        'gacha/filter.js',
        'gacha/editor.js',
        'quest/routes.js',
        'runtime/start.js',
    )
    formation = (web_root / 'formation/studio.html').read_bytes()
    formation_b64 = base64.b64encode(formation).decode('ascii')
    inline_setup = ('<script>window.__FORMATION_HTML_B64__='
                    + json.dumps(formation_b64) + ';</script>')
    stylesheet = '<link rel="stylesheet" href="/web/styles.css">'
    assert stylesheet in html
    html = html.replace(stylesheet, '<style>' + css + '</style>')
    inline = []
    for name in scripts:
        tag = f'<script defer src="/web/{name}"></script>'
        assert tag in html
        html = html.replace(tag, inline_setup if name == 'app.js' else '')
        source = (web_root / name).read_text(encoding='utf-8')
        inline.append('<script>' + source.replace('</script', '<\\/script') + '</script>')
    html = html.replace('</body>', '\n'.join(inline) + '\n</body>', 1)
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
