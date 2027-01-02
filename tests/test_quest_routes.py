"""Story route mapping tests; all identifiers and scenes are synthetic."""
import json
import pytest
from engines.quest.quest_core import QuestError, serialize_quest
from server import quest_routes as routes, quest_index, storage
from server.native_bridge import NativeBridge
from server.native_html import build_html
from browser_support import chromium_path


def put(root, relative, raw):
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw)
    return path


def scene(keys, toggles=None):
    return json.dumps({'version':2, 'scene':'quest/quest_select', 'assets':{'ui':{
        'button':{key:{} for key in keys}, 'toggle button':toggles or {}}}}, ensure_ascii=False).encode()


def quest():
    return serialize_quest({'clear_rewards': [], 'enemy_status': {'5': {'objecttype':0,'animationeffect':0,
        'attribute':0,'hp':10,'attack':1,'defense':1,'speed':0,'skill1':0,'skill2':0,'gold':0}},
        'wave1':{'placement':{'mode':'fixed','slots':{'1':{'bosstype':0,'id':5,'multi':[],'drop':{}}}}}})


@pytest.mark.unit
@pytest.mark.parametrize('episode_sid,expected',[(11101,('オルタンシア伝',1,'111',1)),(12299,('オルタンシア伝',1,'122',99)),
    (12300,('オルタンシア伝',2,'123',0)),(15099,('オルタンシア伝',3,'150',99)),(19501,('オルタンシア伝',3,'195',1)),
    (19799,('オルタンシア伝',3,'197',99)),(25102,('外伝',1,'251',2)),(26301,('外伝',2,'263',1)),
    (28999,('外伝',3,'289',99)),(110001,('ゼロ',1,'00',1)),(111599,('ゼロ',1,'15',99)),
    (111601,('リローデッド',1,'16',1)),(112699,('リローデッド',1,'26',99)),(15101,None),(19499,None),(112700,None),(42949672,None)])
def test_sid_arithmetic_is_candidate_only(episode_sid, expected):
    result=routes.classify(episode_sid * 100 + 2)
    assert (tuple(result[k] for k in ('kind','part','incremental','episode','section')) if result else None)==(
        (*expected, 2) if expected else None
    )


@pytest.mark.unit
@pytest.mark.parametrize('raw',[b'{"a":1,"a":2}',b'{"":1}',b'{" ":1}',b'{"a":null}',b'{"a":true}',
    b'{"a":"1"}',b'{"a":1.0}',b'{"a":-1}',b'{"a":4294967296}',b'[]',b'{"a":NaN}'])
def test_invalid_route_types(raw):
    with pytest.raises((ValueError,QuestError)):
        routes.parse(raw)


@pytest.mark.unit
def test_exact_keys_and_bulk_import():
    assert routes.parse(b'{"__proto__":0,"a":4294967295,"b":4294967295}')=={'__proto__':0,'a':4294967295,'b':4294967295}
    assert routes.import_rows('button_key,quest_id\r\n"a,b",11101\r\n','csv')==[['a,b',11101]]
    assert routes.import_rows('button_key\tquest_id\n日本語\t110001','tsv')==[['日本語',110001]]
    for text in ('button_key,quest_id\na,001','button_key,quest_id\na,1.0','button_key,quest_id\na,1\na,2','name,id\na,1'):
        with pytest.raises(ValueError):
            routes.import_rows(text,'csv')


@pytest.mark.unit
def test_nested_scene_candidates_and_ambiguous_key():
    escaped = '日本語\nbutton'
    raw=scene(['a','same',escaped],{'toggle':{'events':[{'type':'show_existing','target':'ui.button.a'},
        {'type':'show','asset':{'group':'button','name':'same','data':{}}},
        {'type':'show','asset':{'group':'toggle button','name':'nested','data':{'events':[{'type':'show','asset':{'group':'button','name':'b','data':{}}}]}}}]}})
    assert routes.scene_buttons(raw)==(['a','b',escaped],['same'])
    with pytest.raises(ValueError,match='重複'):
        routes.scene_buttons(b'{"scene":"quest/quest_select","scene":"quest/quest_select"}')


@pytest.mark.unit
def test_reference_check_reports_ambiguous_button_and_missing_quest_on_same_row():
    routes.check_references({'日本語\nbutton': 1}, ['日本語\nbutton'], {1})
    with pytest.raises(storage.StorageError) as error:
        routes.check_references({'same': 2, 'missing': 1}, [], {1}, ['same'])
    assert str(error.value).splitlines()[1:] == [
        "'same': 実Sceneに一意な同名ボタンがありません。",
        "'same': Quest 2.json がありません。",
        "'missing': 実Sceneに一意な同名ボタンがありません。",
    ]


@pytest.mark.integration
def test_save_validation_conflicts_and_renumber_guard(tmp_path):
    bridge=NativeBridge(tmp_path)
    try:
        assert bridge.request('/api/quest-routes/open')['data']['scene_sha256'] is None
        source=put(tmp_path,routes.SCENE_PATH,scene(['a','b','c']))
        q=put(tmp_path,'out/quest/11101.json',quest())
        put(tmp_path,'out/quest/110001.json',quest())
        catalog=bridge.request('/api/quest-routes/open')['data']
        data={'rows':[['a',11101],['b',11101]],'expected_sha256':None,'scene_sha256':catalog['scene_sha256'],'confirmed':True}
        for patch in ({'confirmed':False},{'rows':[['A',11101]]},{'rows':[['a',11102]]},{'rows':[['a',11101],['a',110001]]},{'scene_sha256':'old'}):
            assert not bridge.request('/api/quest-routes/save',dict(data,**patch))['ok']
        assert not (tmp_path/routes.ROUTE_PATH).exists()
        q.write_bytes(b'{}')
        assert not bridge.request('/api/quest-routes/save',data)['ok']
        q.write_bytes(quest())
        result=bridge.request('/api/quest-routes/save',data)
        assert result['ok'],result
        target=tmp_path/routes.ROUTE_PATH
        assert target.read_bytes()==b'{"a":11101,"b":11101}'
        assert not (tmp_path/'out/assets').exists()
        assert not bridge.request('/api/quest-routes/save',data)['ok']
        data['expected_sha256']=result['data']['sha256']
        source.write_bytes(scene(['a','b','c','d']))
        assert not bridge.request('/api/quest-routes/save',data)['ok']
        data['scene_sha256']=storage.sha256(source.read_bytes());data['rows']=[['c',110001]]
        result=bridge.request('/api/quest-routes/save',data)
        assert result['ok'],result
        assert result['data']['backup'] is None
        assert target.read_bytes()==b'{"c":110001}'
        index=quest_index.quest_index(tmp_path)
        assert index['reorder_locked']
        with pytest.raises(ValueError,match='再採番'):
            quest_index.reorder_quests(tmp_path,ordered_paths=[x['path'] for x in reversed(index['items'])],revision=index['revision'])
        target.write_bytes(b'{"a":1,"a":2}')
        assert quest_index.quest_index(tmp_path)['reorder_locked']
        assert not bridge.request('/api/quest-routes/open')['ok']
    finally:
        bridge._close()


@pytest.mark.integration
def test_large_catalog_and_routes(tmp_path):
    count=10_001
    ids=range(1,count+1)
    keys=[f'button_{i}' for i in ids]
    put(tmp_path,routes.SCENE_PATH,scene(keys))
    raw=quest()
    for ident in ids:
        put(tmp_path,f'out/quest/{ident}.json',raw)
    model=routes.open_editor(tmp_path)
    assert len(model['buttons'])==len(model['quests'])==count
    payload={'rows':[[key,ident] for key,ident in zip(keys,ids)],'expected_sha256':None,'scene_sha256':model['scene_sha256'],'confirmed':True}
    result=routes.save(tmp_path,payload)
    assert result['sha256']==storage.sha256((tmp_path/routes.ROUTE_PATH).read_bytes())
    assert len(routes.open_editor(tmp_path)['rows'])==count
    assert len(quest_index.quest_index(tmp_path)['items'])==count


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromiumがありません')
def test_dictionary_editor_full_flow(tmp_path):
    sync=pytest.importorskip('playwright.sync_api')
    bridge=NativeBridge(tmp_path)
    keys=[f'button_{i:03}' for i in range(55)]
    put(tmp_path,routes.SCENE_PATH,scene(keys))
    put(tmp_path,'out/quest/11101.json',quest())
    put(tmp_path,'out/quest/110001.json',quest())
    try:
        with sync.sync_playwright() as pw:
            browser=pw.chromium.launch(executable_path=chromium_path(),headless=True,args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1280,'height':800}); errors=[]; requests=[]
                page.on('pageerror',lambda e:errors.append(str(e)));page.on('request',lambda r:requests.append(r.url))
                page.expose_binding('native_request',lambda src,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=quest_routes]').click()
                page.locator('[data-action=route-add]').click()
                page.locator('#route-key').fill(keys[0]);page.locator('#route-id').fill('11101')
                page.locator('[data-action=submit]').click()
                sync.expect(page.locator('#route-rows')).to_contain_text('オルタンシア伝')
                sync.expect(page.locator('#workspace-state')).to_be_visible()
                page.locator('[data-action=route-import]').click()
                page.locator('#route-import-text').fill(json.dumps({key:110001 for key in keys[1:]}))
                page.locator('[data-action=submit]').click()
                sync.expect(page.locator('#route-page')).to_contain_text('1/2')
                page.locator('#route-next').click();sync.expect(page.locator('#route-page')).to_contain_text('2/2')
                sync.expect(page.locator('#route-rows tr')).to_have_count(5)
                page.locator('#route-search').fill('button_054');sync.expect(page.locator('#route-rows tr')).to_have_count(1)
                page.keyboard.press('Control+s')
                page.locator('[data-action=submit]').click();sync.expect(page.locator('.dialog-error')).to_be_visible()
                page.locator('#route-confirm').check();page.locator('[data-action=submit]').click()
                sync.expect(page.locator('#workspace-state')).to_be_hidden()
                assert len(json.loads((tmp_path/routes.ROUTE_PATH).read_bytes()))==55
                page.locator('[data-route=quest]').click()
                page.locator('[data-action=new-quest-id]').click()
                page.locator('#new-quest-id-value').fill('11101');page.locator('[data-action=submit]').click()
                sync.expect(page.locator('.dialog-error')).to_contain_text('同じQuestID')
                page.locator('#new-quest-id-value').fill('11102');page.locator('[data-action=submit]').click()
                sync.expect(page.locator('#editor')).to_contain_text('out/quest/11102.json')
                assert not (tmp_path/'out/quest/11102.json').exists()
                assert not errors,errors
                assert not requests,requests
            finally:
                browser.close()
    finally:
        bridge._close()
