"""Real local-audio playback through the Scene editor with synthetic data."""
from __future__ import annotations

import json
import math
import os
import socket
import struct
import tempfile
import unittest
import wave
from pathlib import Path

from server.native_bridge import NativeBridge
from server.native_html import build_html
from support import fixture
from browser_support import chromium_path


def audio_scene(root: Path):
    scene = fixture(root)
    tone = root / 'assets' / 'tone.wav'
    # A low-amplitude 440 Hz sine wave, not a zero-filled playback fixture.
    rate = 16000
    with wave.open(str(tone), 'wb') as output:
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(rate)
        output.writeframes(b''.join(struct.pack('<h', round(1000 * math.sin(2 * math.pi * 440 * i / rate)))
                                    for i in range(rate * 3)))
    scene['assets']['bgm'] = {'theme': {'file': './assets/tone.wav'}}
    scene['assets']['se'] = {'tap': {'file': './assets/tone.wav'}}
    scene['assets']['ui']['button']['start']['se'] = 'tap'
    (root / 'out/scene/sample.json').write_text(json.dumps(scene), encoding='utf-8')
    return tone


OBSERVE_AUDIO = '''() => {
    const NativeAudio = window.Audio;
    window.__nativeAudio = [];
    window.Audio = function(url) {
        const player = new NativeAudio(url);
        window.__nativeAudio.push(player);
        return player;
    };
}'''


def exercise_scene(page):
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.locator('[data-action=motion-play]').wait_for(timeout=30000)
    page.locator('[data-route=scene]').click()
    page.locator('[data-file="out/scene/sample.json"]').click()
    page.locator('#scene-bgm-play').wait_for()
    page.evaluate(OBSERVE_AUDIO)
    page.locator('#scene-bgm-play').click()
    page.wait_for_function('() => window.__nativeAudio.some(p => p.loop && !p.paused && !p.muted && p.currentTime > 0.05)', timeout=15000)
    page.locator('#scene-bgm-stop').click()
    page.wait_for_function('() => window.__nativeAudio.every(p => p.paused)')
    page.locator('[data-action=scene-audio]').click()
    page.locator('#scene-audio-se').click()
    page.locator('#scene-audio-preview-current').click()
    page.wait_for_function("""() => {
        const player = document.querySelector('#scene-audio-player');
        return player && player.readyState >= 2 && !player.paused && player.currentTime > 0.05;
    }""", timeout=15000)
    page.locator('#scene-audio-stop').click()
    page.wait_for_function('() => document.querySelector("#scene-audio-player").paused')
    return errors


class AudioGuiTests(unittest.TestCase):
    def test_scene_editor_plays_real_pcm_in_browser(self):
        try:
            from playwright.sync_api import sync_playwright
        except ModuleNotFoundError as error:
            if error.name != 'playwright':
                raise
            self.skipTest('Playwright is unavailable')

        executable = chromium_path()
        if executable is None:
            self.skipTest('Chromium is unavailable')
        with tempfile.TemporaryDirectory() as directory, sync_playwright() as driver:
            root = Path(directory)
            audio_scene(root)
            bridge = NativeBridge(root)
            browser = driver.chromium.launch(headless=True, executable_path=executable,
                                              args=['--autoplay-policy=no-user-gesture-required'])
            try:
                page = browser.new_page(viewport={'width': 1400, 'height': 900})
                page.expose_binding('native_request', lambda source, path, data=None: bridge.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                html = build_html()
                self.assertLess(len(html.encode('utf-8')), 2 * 1024 * 1024)
                page.set_content(html, wait_until='domcontentloaded')
                self.assertEqual(exercise_scene(page), [])
            finally:
                browser.close()
                bridge._close()

    @unittest.skipUnless(os.name == 'nt' and os.environ.get('TOOLS_TEST_WEBVIEW2') == '1',
                         'explicit Windows GUI smoke test')
    def test_scene_editor_in_native_webview2(self):
        import webview
        from playwright.sync_api import sync_playwright

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            audio_scene(root)
            bridge = NativeBridge(root)
            html = build_html()
            self.assertLess(len(html.encode('utf-8')), 2 * 1024 * 1024)
            # CDP is enabled only in this isolated test, so clicks are real
            # browser input events and playback uses the normal autoplay policy.
            with socket.socket() as reserved:
                reserved.bind(('127.0.0.1', 0))
                port = reserved.getsockname()[1]
            previous_port = webview.settings['REMOTE_DEBUGGING_PORT']
            webview.settings['REMOTE_DEBUGGING_PORT'] = port
            window = webview.create_window('Tools audio smoke', html=html, js_api=bridge,
                                           width=1400, height=900)
            bridge._attach_window(window)
            failures = []

            def exercise():
                try:
                    if not window.events.loaded.wait(30):
                        raise TimeoutError('WebView2 document did not load')
                    with sync_playwright() as driver:
                        browser = driver.chromium.connect_over_cdp(f'http://127.0.0.1:{port}', timeout=10000)
                        page = browser.contexts[0].pages[0]
                        failures.extend(exercise_scene(page))
                except Exception as error:
                    failures.append(error)
                finally:
                    window.destroy()

            try:
                webview.start(exercise, gui='edgechromium', http_server=False)
                self.assertEqual(failures, [])
            finally:
                webview.settings['REMOTE_DEBUGGING_PORT'] = previous_port
                bridge._close()


if __name__ == '__main__':
    unittest.main()
