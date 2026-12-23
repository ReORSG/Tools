"""Cross-editor interaction tests, including delayed and failed bridge responses."""

from browser_support import chromium_path
import shutil
import pytest
from server.native_html import build_html

CHROME = chromium_path()
pytestmark = pytest.mark.skipif(not CHROME, reason='Chromiumがありません')

@pytest.fixture
def page():
    sync = pytest.importorskip('playwright.sync_api')
    with sync.sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True, args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width':1280,'height':800})
            errors=[]
            page.on('pageerror', lambda e:errors.append(str(e)))
            page.evaluate('''() => {
              window.calls=[];window.pending={};window.confirmations=[];
              window.confirm=(text)=>{confirmations.push(text);return window.allowDiscard===true};
              window.pywebview={api:{request:async (path,data)=>{
                calls.push({path,data});
                if(path==='/api/ui/preferences')return {ok:true,data:{last_tool:'home'}};
                if(path==='/api/files?kind=scene')return {ok:true,data:{files:[]}};
                if(path==='/api/quest/index')return {ok:true,data:{items:[],next_id:1}};
                if(path.startsWith('/api/draft?'))return {ok:true,data:{draft:null}};
                if(path==='/api/character-master/files')return {ok:true,data:{files:[]}};
                if(path==='/api/quest/item-master')return {ok:true,data:{found:false,items:{}}};
                if(path==='/api/quest/enemies'||path==='/api/quest/speed-codes')return {ok:true,data:{found:false,entries:[]}};
                if(path==='/api/gacha/master-files')return {ok:true,data:{files:[]}};
                if(path==='/api/gacha/open'&&data.kind==='rare')return {ok:true,data:{table:{R:Array.from({length:241},(_,i)=>i+1),SR:[],SSR:[],UR:[]},sha256:'a',exists:true}};
                return new Promise(resolve=>pending[path+(data?.path||'')]=resolve);
              }}};
            }''')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-open=quest]').wait_for()
            yield page
            assert not errors,errors
        finally:
            browser.close()


@pytest.mark.browser
def test_compact_navigation_and_tall_modal(page):
    page.set_viewport_size({'width':760,'height':480})
    for route in ('character','skillmaster','abilitymaster','tacticsmaster','offline_itemmaster'):
        label=page.locator(f'[data-route={route}] .nav-compact')
        assert label.is_visible()
        assert label.evaluate('n=>getComputedStyle(n).fontSize!=="0px"')
    page.locator('#exit-app').scroll_into_view_if_needed()
    assert page.locator('#exit-app').is_visible()
    page.evaluate('''() => modal('長い設定', Array.from({length:80},(_,i)=>field('f'+i,'項目 '+i,'')).join(''),()=>true,'保存')''')
    dialog=page.get_by_role('dialog')
    submit=dialog.locator('[data-action=submit]')
    box=submit.bounding_box()
    assert box and 0<=box['y']<480 and box['y']+box['height']<=480
    assert dialog.locator('.modal-content').evaluate('n=>n.scrollHeight>n.clientHeight')
    assert page.locator('.app-shell').evaluate('n=>n.inert')
    page.keyboard.press('Escape')
    assert not page.locator('.app-shell').evaluate('n=>n.inert')


@pytest.mark.browser
def test_text_dialog_enter_and_persistent_error(page):
    page.evaluate("askText('名称','名前','',()=>{throw Error('入力値を確認してください')})")
    field=page.locator('#modal-value')
    assert field.evaluate('n=>n===document.activeElement')
    field.fill('値')
    field.press('Enter')
    assert page.locator('.dialog-error').inner_text()=='入力値を確認してください'
    assert field.input_value()=='値'
    page.keyboard.press('Escape')
    page.evaluate("notice('要確認',true)")
    # A persistent error has no active timeout, unlike success.
    assert page.locator('#notification').is_visible()
    page.locator('#notification-dismiss').click()
    assert page.locator('#notification').is_hidden()


@pytest.mark.browser
def test_dirty_scene_and_same_file_preserve_edit(page):
    page.locator('[data-route=scene]').click()
    page.evaluate("setDocument('scene',{data:{value:42},path:'out/scene/a.json',sha256:'a'});state.dirty=true")
    page.evaluate("openExplorerFile('scene','out/scene/a.json')")
    page.evaluate("openExplorerFile('scene','out/scene/b.json')")
    assert page.evaluate('state.doc.data.value')==42
    assert page.evaluate('state.dirty')
    assert page.evaluate('confirmations.length')==1
    assert not page.evaluate("calls.some(x=>x.path==='/api/document/open')")
    page.evaluate("state.doc.findings=Array.from({length:30},(_,i)=>({severity:'error',message:'診断 '+(i+1)}));renderScene()")
    page.locator('#scene-diagnostic').click()
    dialog=page.get_by_role('dialog')
    assert dialog.get_by_text('診断 30',exact=False).count()==1
    assert dialog.locator('.actions button').count()==1
    dialog.get_by_role('button',name='閉じる').click()


@pytest.mark.browser
def test_quest_new_and_sample_require_discard_confirmation(page):
    page.locator('[data-route=quest]').click()
    page.evaluate("setDocument('quest',{data:{wave1:{placement:{mode:'fixed',slots:{}}}},path:'out/quest/1.json',sha256:'a'});state.dirty=true")
    page.locator('[data-action=new-quest]').click()
    page.locator('[data-action=demo-quest]').click()
    assert page.evaluate('confirmations.length')==2
    assert page.evaluate('state.doc.hash')=='a'
    assert page.evaluate('state.dirty')
    assert not page.evaluate("calls.some(x=>x.path==='/api/demo/quest')")


@pytest.mark.browser
def test_latest_file_request_wins_and_inflight_edit_is_retained(page):
    page.locator('[data-route=scene]').click()
    page.evaluate('''() => {window.applied=[];
      replaceDocument('scene',()=>api('/test/slow'),v=>applied.push(v));
      replaceDocument('scene',()=>api('/test/fast'),v=>applied.push(v));
    }''')
    page.evaluate("pending['/test/fast']({ok:true,data:'fast'})")
    page.wait_for_function("applied.length===1")
    page.evaluate("pending['/test/slow']({ok:true,data:'slow'})")
    assert page.evaluate('applied')==['fast']
    page.evaluate('''() => {state.doc={data:{value:1}};
      replaceDocument('scene',()=>api('/test/edit'),v=>applied.push(v));
      state.doc.data.value=2;state.dirty=true;
    }''')
    page.evaluate("pending['/test/edit']({ok:true,data:'replacement'})")
    page.wait_for_function("document.querySelector('#notification').textContent.includes('現在の編集を保持')")
    assert page.evaluate('applied')==['fast']
    assert page.evaluate('state.doc.data.value')==2


@pytest.mark.browser
def test_late_motion_and_character_load_cannot_replace_home(page):
    page.locator('[data-route=motion]').click()
    page.locator('[data-route=home]').click()
    page.evaluate("pending['/api/motion?key=normal_attack&character_id=']({ok:true,data:{}})")
    page.locator('[data-open=quest]').wait_for()
    page.locator('[data-route=character]').click()
    page.locator('#character-master-path').fill('out/assets/data/character/test.csv')
    page.locator('[data-action=character-open]').click()
    page.locator('[data-route=home]').click()
    page.evaluate("pending['/api/character-master/openout/assets/data/character/test.csv']({ok:true,data:{path:'test.csv',sha256:'x',rows:[[1]],issues:['警告']}})")
    page.locator('[data-open=quest]').wait_for()
    assert page.get_by_role('dialog').count()==0
    assert page.evaluate('state.route')=='home'


@pytest.mark.browser
def test_gacha_pages_reach_every_candidate_and_failed_switch_preserves_data(page):
    page.locator('[data-route=gacha]').click()
    rows=page.locator('#gacha-rows-R tr')
    from playwright.sync_api import expect
    expect(rows).to_have_count(120)
    natural=rows.first.bounding_box()['height']
    listing=rows.first.locator('xpath=ancestor::div[contains(@class,"gacha-list")]')
    assert listing.evaluate('el=>el.scrollHeight>el.clientHeight>0')
    listing.evaluate('el=>el.scrollTop=el.scrollHeight')
    expect(rows.last).to_be_in_viewport()
    assert rows.last.bounding_box()['height']==pytest.approx(natural,abs=1)
    page.locator('[data-gacha-next=R]').click()
    expect(rows.first).to_contain_text('121')
    page.locator('[data-gacha-next=R]').click()
    expect(rows).to_have_count(1)
    assert rows.first.bounding_box()['height']==pytest.approx(natural,abs=1)
    expect(rows.first).to_contain_text('241')
    page.locator('[data-gacha-remove="R:240"]').click()
    expect(rows).to_have_count(120)
    assert page.evaluate('state.dirty')
    page.evaluate('window.allowDiscard=true')
    page.locator('#gacha-kind').select_option('normal')
    page.evaluate("pending['/api/gacha/open']({ok:false,detail:'読込エラー'})")
    page.wait_for_function("document.querySelector('#notification').textContent==='読込エラー'")
    assert page.locator('#gacha-kind').input_value()=='rare'
    assert page.evaluate('state.dirty')
    expect(page.locator('#gacha-count-R')).to_have_text('240件')


@pytest.mark.browser
def test_explorer_can_reach_files_after_first_batch(page):
    page.locator('[data-route=scene]').click()
    from playwright.sync_api import expect
    rows=page.locator('#file-list [data-file]')
    listbox=page.locator('#file-list')
    # Compare natural row height with a short list before adding many files.
    page.evaluate('''() => {state.files=Array.from({length:2},(_,i)=>({path:`out/scene/scene_${i}.json`,size:1}));drawFileList('scene');}''')
    expect(rows).to_have_count(2)
    natural_height=rows.first.bounding_box()['height']
    page.evaluate('''() => {state.files=Array.from({length:601},(_,i)=>({path:`out/scene/scene_${i}.json`,size:1}));drawFileList('scene');}''')
    expect(rows).to_have_count(300)
    def assert_rows_uncompressed():
        geometry=listbox.evaluate('''el=>({height:el.clientHeight,scroll:el.scrollHeight,
          rows:[...el.querySelectorAll('[data-file]')].map(row=>({height:row.getBoundingClientRect().height,
          bottom:row.getBoundingClientRect().bottom,subtitle:row.querySelector('small').getBoundingClientRect().bottom}))})''')
        assert geometry['scroll']>geometry['height']>0
        assert all(r['height']>=natural_height-1 and r['subtitle']<=r['bottom'] for r in geometry['rows']), geometry['rows'][:2]
    assert_rows_uncompressed()
    page.locator('[data-action=explorer-more]').click()
    expect(rows).to_have_count(600)
    page.locator('[data-action=explorer-more]').click()
    expect(rows).to_have_count(601)
    assert_rows_uncompressed()
    page.set_viewport_size({'width':760,'height':550})
    assert_rows_uncompressed()
    # The last row can be reached without moving the search or editor.
    listbox.evaluate('el=>el.scrollTop=el.scrollHeight')
    last=page.locator('[data-file="out/scene/scene_600.json"]')
    expect(last).to_be_in_viewport()
    search=page.locator('#file-filter')
    before=search.bounding_box()
    editor_before=page.locator('#editor').bounding_box()
    listbox.hover()
    page.mouse.wheel(0,900)
    page.wait_for_timeout(100)
    assert search.bounding_box()==before
    assert page.locator('#editor').bounding_box()==editor_before
    top=listbox.evaluate('el=>el.scrollTop')
    page.evaluate("drawFileList('scene')")
    assert listbox.evaluate('el=>el.scrollTop')==top
    search.fill('scene_600.json')
    expect(rows).to_have_count(1)
    assert listbox.evaluate('el=>el.scrollTop')==0



@pytest.mark.browser
def test_quest_selection_lists_keep_rows_and_scroll_locally(page):
    from playwright.sync_api import expect
    page.locator('[data-route=quest]').click()
    page.evaluate("""() => {
      setDocument('quest',{data:{wave1:{placement:{mode:'fixed',slots:{}}},
        enemy_status:Object.fromEntries(Array.from({length:200},(_,i)=>[String(1000+i),{gold:0}]))},path:'out/quest/1.json',sha256:'a'});
      state.questEnemies={entries:Array.from({length:200},(_,i)=>({id:1000+i,name:'enemy_'+(1000+i)}))};
      state.questItemMaster={found:true,items:Object.fromEntries(Array.from({length:200},(_,i)=>[String(1000+i),'素材 '+(1000+i)]))};
    }""")
    for width,height in ((1280,800),(760,550)):
        page.set_viewport_size({'width':width,'height':height})
        for opener,listing_selector,search_selector,row_selector in (
            ("openQuestEnemySelection('fixed','1',true)", '#quest-pick-list','#quest-pick-search','[data-pick-enemy]'),
            ("openQuestItemPicker('fixed','1')", '#quest-master-list','#quest-search-item','[data-item-id]'),
            ("openQuestStatusIndex()", '.quest-status-index','#quest-status-search','[data-status-entry]:not([hidden])'),
        ):
            page.evaluate(opener)
            dialog=page.get_by_role('dialog')
            listing=dialog.locator(listing_selector)
            rows=listing.locator(row_selector)
            search=dialog.locator(search_selector)
            search.fill('1000')
            expect(rows).to_have_count(1)
            natural=rows.first.bounding_box()['height']
            search.fill('')
            expect(rows).to_have_count(200)
            assert listing.evaluate('el=>el.scrollHeight>el.clientHeight>0')
            assert rows.first.bounding_box()['height'] == pytest.approx(natural,abs=1)
            assert rows.last.bounding_box()['height'] == pytest.approx(natural,abs=1)
            before=search.bounding_box()
            footer=dialog.get_by_role('button',name='閉じる')
            footer_before=footer.bounding_box()
            listing.evaluate('el=>el.scrollTop=el.scrollHeight')
            expect(rows.last).to_be_in_viewport()
            listing.hover()
            page.mouse.wheel(0,1000)
            page.wait_for_timeout(100)
            assert search.bounding_box()==before
            assert footer.bounding_box()==footer_before
            footer.click()


@pytest.mark.browser
def test_formation_failed_autosave_retains_latest_pending_data(page):
    page.evaluate("() => {formationPendingData={value:1};window.flushResult=flushFormationAutosave().catch(()=>false);}")
    page.evaluate("pending['/api/formation/autosave']({ok:false,detail:'書き込み失敗'})")
    page.wait_for_function('formationAutosaveInFlight===null')
    assert page.evaluate('formationPendingData.value')==1
    page.evaluate("() => {formationPendingData={value:2};window.flushResult=flushFormationAutosave();}")
    page.evaluate("formationPendingData={value:3};pending['/api/formation/autosave']({ok:true,data:{}})")
    page.wait_for_function("calls.filter(x=>x.path==='/api/formation/autosave').length===3")
    assert page.evaluate("calls.filter(x=>x.path==='/api/formation/autosave').at(-1).data.value")==3
    page.evaluate("pending['/api/formation/autosave']({ok:true,data:{}})")
    page.wait_for_function('formationAutosaveInFlight===null && formationPendingData===null')


@pytest.mark.browser
def test_validation_keeps_focused_uncommitted_quest_input(page):
    page.locator('[data-route=quest]').click()
    page.evaluate('''() => {
      setDocument('quest',{data:{clear_rewards:[],enemy_status:{},wave1:{placement:{mode:'auto',min_count:1,max_count:4,candidates:[]}}},path:'out/quest/a.json',sha256:'a'});
      renderQuest();void validateDoc();
    }''')
    field=page.locator('#auto-min')
    field.fill('3')
    page.evaluate("pending['/api/document/validateout/quest/a.json']({ok:true,data:{findings:[],valid:true}})")
    page.wait_for_function("document.querySelector('#notification').textContent.includes('検証完了')")
    assert field.input_value()=='3'
    assert field.evaluate('n=>n===document.activeElement')
    field.dispatch_event('change')
    assert page.evaluate('state.doc.data.wave1.placement.min_count')==3
    assert page.evaluate('state.dirty')


@pytest.mark.browser
def test_new_quest_undo_to_initial_template_is_still_unsaved(page):
    page.locator('[data-route=quest]').click()
    page.locator('[data-action=new-quest]').click()
    page.locator('[data-action=quest-add-wave]').click()
    page.locator('[data-action=doc-undo]').click()
    assert page.evaluate('state.doc.hash===null && state.dirty')
    assert page.locator('[data-action=doc-save]').is_enabled()
    assert page.evaluate("!Object.hasOwn(state.doc.data,'wave2')")


@pytest.mark.browser
def test_file_search_keyboard_count_and_focus(page):
    from playwright.sync_api import expect
    page.locator('[data-route=scene]').click()
    page.evaluate("state.files=[{path:'out/scene/alpha.json',size:10},{path:'out/scene/beta.json',size:10}];drawFileList('scene')")
    expect(page.locator('#file-count')).to_have_text('2 / 2件')
    search=page.locator('#file-filter')
    search.focus();search.press('ArrowDown')
    first=page.locator('[data-file="out/scene/alpha.json"]');second=page.locator('[data-file="out/scene/beta.json"]')
    expect(first).to_be_focused();first.press('End');expect(second).to_be_focused()
    page.evaluate("drawFileList('scene')");expect(second).to_be_focused()
    search.fill('alpha');expect(page.locator('#file-count')).to_have_text('1 / 1件')
    page.locator('#file-filter-clear').click();expect(search).to_be_focused();expect(page.locator('#file-count')).to_have_text('2 / 2件')


@pytest.mark.browser
def test_quest_large_picker_has_no_unreachable_candidates(page):
    from playwright.sync_api import expect
    page.locator('[data-route=quest]').click()
    page.evaluate("""() => {
      setDocument('quest',{data:{wave1:{placement:{mode:'fixed',slots:{}}}},path:'out/quest/1.json',sha256:'a'});
      state.questEnemies={entries:Array.from({length:701},(_,i)=>({id:1000+i,name:'enemy '+(i+1)}))};
      state.questItemMaster={found:true,items:Object.fromEntries(Array.from({length:501},(_,i)=>[String(2000+i),'素材 '+(i+1)]))};
      openQuestEnemySelection('fixed','1',true);
    }""")
    expect(page.locator('[data-pick-enemy]')).to_have_count(350)
    page.locator('[data-action=picker-next]').click();page.locator('[data-action=picker-next]').click()
    expect(page.locator('[data-picker-count]')).to_have_text('701～701 / 701件')
    expect(page.locator('[data-pick-enemy="1700"]')).to_be_visible()
    page.keyboard.press('Escape')
    page.evaluate("openQuestItemPicker('fixed','1')")
    expect(page.locator('[data-item-id]')).to_have_count(250)
    page.locator('[data-action=picker-next]').click();page.locator('[data-action=picker-next]').click()
    expect(page.locator('[data-item-id="2500"]')).to_be_visible()
    page.locator('#quest-search-item').fill('素材 501')
    expect(page.locator('[data-picker-count]')).to_have_text('1～1 / 1件')


@pytest.mark.browser
def test_initial_motion_failure_can_retry(page):
    from playwright.sync_api import expect
    page.locator('[data-route=motion]').click()
    page.evaluate("pending['/api/motion?key=normal_attack&character_id=']({ok:false,detail:'読み込みエラー'})")
    retry=page.locator('[data-action=retry-initial-load]')
    expect(retry).to_be_visible()
    retry.click()
    expect(page.locator('#view')).to_contain_text('モーション設定を読み込んでいます')
    assert page.evaluate("calls.filter(c=>c.path==='/api/motion?key=normal_attack&character_id=').length")==2


@pytest.mark.browser
def test_finder_cancel_navigation_retains_unsaved_document(page):
    from playwright.sync_api import expect
    page.locator('[data-route=scene]').click()
    page.evaluate("setDocument('scene',{data:{value:42},path:'out/scene/a.json',sha256:'a'});state.dirty=true")
    page.keyboard.press('Control+k')
    page.locator('#tool-finder-query').fill('quest')
    page.locator('[data-find-tool=quest]').click()
    assert page.evaluate("state.route==='scene'&&state.doc.data.value===42&&state.dirty")
    expect(page.locator('#workspace-state')).to_have_text('未保存の変更あり')
    assert page.evaluate('confirmations.length')==1


@pytest.mark.browser
def test_successful_save_is_reported_even_if_file_refresh_fails(page):
    from playwright.sync_api import expect
    page.locator('[data-route=quest]').click()
    page.evaluate("""() => {
      const doc={clear_rewards:[],enemy_status:{},wave1:{placement:{mode:'fixed',slots:{}}}};
      setDocument('quest',{data:doc,path:'out/quest/1.json',sha256:'old'});
      state.dirty=true;renderQuest();
      const original=window.pywebview.api.request;
      window.pywebview.api.request=async(path,data)=>{
        if(path==='/api/document/save')return {ok:true,data:{path:'out/quest/1.json',sha256:'new'}};
        if(path==='/api/draft/remove')return {ok:true,data:{}};
        if(path==='/api/quest/index')return {ok:false,detail:'一覧エラー'};
        return original(path,data);
      };
    }""")
    page.locator('[data-action=doc-save]').click()
    expect(page.locator('#notification')).to_contain_text('保存しました: out/quest/1.json')
    expect(page.locator('#notification')).to_contain_text('ファイル一覧の更新に失敗')
    expect(page.locator('#workspace-state')).to_be_hidden()
    expect(page.locator('[data-action=doc-save]')).to_be_disabled()
    assert page.evaluate("state.doc.hash==='new'&&!state.dirty")
