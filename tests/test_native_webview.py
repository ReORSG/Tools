"""No HTTP server is required: in-process bridge + self-contained UI checks."""
from __future__ import annotations

import base64
import json
from pathlib import Path
from types import SimpleNamespace

import pytest

from launch import main
from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT = Path(__file__).resolve().parents[1]


@pytest.fixture
def native(tmp_path):
    session = NativeBridge(tmp_path)
    yield session, tmp_path
    session._close()


@pytest.mark.integration
def test_browser_bridge_read_and_fixed_directories(native):
    b,root=native
    health=b.request('/api/health')
    assert health['ok']
    assert health['data']['paths']['scene']=='./out/scene/'
    assert (root/'out/scene').is_dir()
    assert b.request('/api/files?kind=quest')['data']['files']==[]
    assert b.request('/api/motion')['ok']


@pytest.mark.integration
def test_bridge_rejects_remote_url_unknown_api_and_excessive_data(native):
    b,root=native
    for target in ('https://example.com/api/files', '/web/index.html',
                   '/api/unknown', '/api/health#other'):
        assert b.request(target)['ok'] is False
    assert b.request('/api/motion/edit', {'text':'x'*13_000_000})['ok'] is False
    assert b.request('/api/document/open', {'tool':'quest','path':'../outside.json'})['ok'] is False
    assert b.request('/api/dictionary/preview')['ok'] is False  # POST required


@pytest.mark.integration
def test_native_quest_write_read_and_draft(native):
    b,root=native
    content={'clear_rewards': [], 'enemy_status':{'9001':{'objecttype':0,'animationeffect':0,'attribute':0,'hp':100,'attack':20,'defense':10,'speed':4,'skill1':1,'skill2':2,'gold':10}},'wave1':{'placement':{'mode':'fixed','slots':{'1':{'bosstype':0,'id':9001,'multi':[],'drop':{}}}}}}
    pathname='out/quest/sample.json'
    saved=b.request('/api/document/save',{'tool':'quest','path':pathname,'data':content})
    assert saved['ok'], saved
    opened=b.request('/api/document/open',{'tool':'quest','path':pathname})
    assert opened['ok']
    assert 'wave1' in opened['data']['data']
    backup=b.request('/api/draft/save',{'tool':'quest','path':pathname,'data':content,
                                        'source_sha256':opened['data']['sha256']})
    assert backup['ok']
    assert b.request('/api/draft?tool=quest&path='+pathname)['data']['draft'] is not None
    assert b.request('/api/draft/remove', {'tool':'quest','path':pathname})['ok']
    assert b.request('/api/document/save', {'tool':'quest','path':'assets/invalid.json',
                                             'data':content})['ok'] is False


@pytest.mark.integration
def test_native_png_returned_only_as_data_uri(native):
    b,root=native
    examples=ROOT/'tests/fixtures/motion'
    for name in ('synthetic.ExportJson','synthetic.plist','synthetic.png'):
        (root/'assets'/name).write_bytes((examples/name).read_bytes())
    atlas=b.request('/api/atlas/open',{'path':'assets/synthetic.plist'})
    assert atlas['ok'], atlas
    sprite=atlas['data']['frames'][0]['name']
    result=b.request('/api/atlas/sprite?path=assets%2Fsynthetic.plist&name='+sprite)
    assert result['ok'],result
    assert base64.b64decode(result['data'].split(',',1)[1]).startswith(b'\x89PNG\r\n\x1a\n')
    asset=b.request('/api/motion/asset', {'path':'assets/synthetic.ExportJson'})
    assert asset['ok']
    armature=next(iter(asset['data']['armatures']))
    movement=next(iter(asset['data']['armatures'][armature]))
    frame=b.request('/api/motion/frame?armature='+armature+'&motion='+movement+'&frame=0')
    assert frame['ok'],frame
    assert frame['data'].startswith('data:image/png;base64,')


@pytest.mark.integration
def test_native_dictionary_generation_preserves_assets(native):
    b,root=native
    image=root/'assets/picture.png'
    image.write_bytes(b'synthetic image for path enumeration')
    before=image.read_bytes()
    preview=b.request('/api/dictionary/preview',{})
    assert preview['ok'], preview
    generated=b.request('/api/dictionary/generate',{
        'confirmation':'replace_generated_dictionaries',
        'expected_sha256':preview['data']['expected_sha256'],
    })
    assert generated['ok'],generated
    assert image.read_bytes()==before
    assert (root/'out/dict/png/assets_dict.json').is_file()


@pytest.mark.integration
def test_exit_closes_only_webview(native,monkeypatch):
    b,_=native
    from server import native_bridge
    calls=[]
    class FakeTimer:
        def __init__(self, delay,callback):calls.append(('timer',delay));self.callback=callback
        def start(self):self.callback()
    monkeypatch.setattr(native_bridge.threading,'Timer',FakeTimer)
    class Window:
        def destroy(self):calls.append(('destroy',))
    b._attach_window(Window())
    result=b.request('/api/system/stop',{})
    assert result['ok'] and ('destroy',) in calls


@pytest.mark.integration
def test_launcher_loads_embedded_html_without_http_server(monkeypatch):
    import launch
    calls=[]
    class Window:
        def destroy(self):pass
    fake=SimpleNamespace(
        create_window=lambda *args,**kwargs:(calls.append(('create',args,kwargs)) or Window()),
        start=lambda **kwargs:calls.append(('start',kwargs)),
    )
    class Bridge:
        def __init__(self,directory):calls.append(('bridge',str(directory)))
        def _attach_window(self,w):calls.append(('attach',))
        def _close(self):calls.append(('close',))
    monkeypatch.setattr(launch,'load_runtime',lambda:(fake,Bridge,lambda:'<html>ok</html>'))
    main()
    create=next(x for x in calls if x[0]=='create')
    start=next(x for x in calls if x[0]=='start')
    assert create[2]['html']=='<html>ok</html>'
    assert 'url' not in create[2]
    assert start[1]['http_server'] is False
    assert calls[-1]==('close',)


@pytest.mark.integration
def test_formation_recovery_uses_python_file_not_browser_storage(native):
    session,root=native
    assert session.request('/api/formation/autosave')['data']['state'] is None
    payload={'version':8,'formations':[{'id':1,'name':'試験','description':'  説明：改行\n引用符"・\\・タブ\t  ','positions':[]}],
             'activeId':1,'selectedGrid':None}
    saved=session.request('/api/formation/autosave',payload)
    assert saved['ok'],saved
    draft=root/'out/.development_tool_suite/formation_state.json'
    assert draft.is_file()
    recovered=session.request('/api/formation/autosave')
    assert recovered['ok'] and recovered['data']['state']==payload
    assert session.request('/api/formation/autosave',{'formations':'invalid','version':8})['ok'] is False
    assert session.request('/api/formation/autosave',{'version':8,'formations':['x'*5_000_000]})['ok'] is False
    assert json.loads(draft.read_text(encoding='utf-8'))==payload
    raw_json = draft.read_bytes()
    assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')


@pytest.mark.integration
def test_last_opened_tool_is_persisted_without_localstorage(native):
    session,root=native
    assert session.request('/api/ui/preferences')['data']['last_tool']=='motion'
    assert session.request('/api/ui/preferences',{'last_tool':'quest'})['ok']
    assert session.request('/api/ui/preferences')['data']['last_tool']=='quest'
    assert (root/'out/.development_tool_suite/ui_preferences.json').is_file()
    assert session.request('/api/ui/preferences',{'last_tool':'unknown'})['ok'] is False
