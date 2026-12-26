"""Common WebView navigation and modal interaction regressions."""

from browser_support import chromium_path
import shutil
import pytest
from server.native_html import build_html

CHROME = chromium_path()
pytestmark = pytest.mark.skipif(not CHROME, reason='Chromiumがありません')

@pytest.fixture
def page():
    playwright = pytest.importorskip('playwright.sync_api')
    with playwright.sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True, args=['--no-sandbox'])
        try:
            page = browser.new_page()
            page.evaluate('''() => {window.__calls=[];window.pywebview={api:{request:async (path,data)=>{window.__calls.push(path);return {ok:true,data:{last_tool:'home'}}}}}}''')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.wait_for_selector('[data-open=quest]')
            yield page
        finally:
            browser.close()


@pytest.mark.browser
def test_reselect_current_tool_preserves_document_and_history(page):
    page.evaluate('''() => {state.route='quest';state.doc={path:'out/quest/101.json',data:{value:42}};state.dirty=true;state.history=[{value:1}];activeNav();}''')
    before = page.evaluate('JSON.stringify({doc:state.doc,history:state.history,dirty:state.dirty,calls:window.__calls})')
    page.locator('[data-route=quest]').click()
    assert page.evaluate('JSON.stringify({doc:state.doc,history:state.history,dirty:state.dirty,calls:window.__calls})') == before
    assert page.locator('[data-route=quest]').get_attribute('aria-current') == 'page'


@pytest.mark.browser
def test_modal_blocks_editor_shortcuts_and_restores_focus(page):
    page.locator('[data-route=home]').focus()
    page.evaluate('''() => {state.route='quest';state.doc={data:{value:42}};state.history=[{value:1}];modal('編集',field('test-field','値','初期'),()=>true,'保存');}''')
    dialog = page.get_by_role('dialog', name='編集')
    assert dialog.count() == 1
    page.keyboard.press('Control+z')
    page.keyboard.press('Control+s')
    assert page.evaluate('state.doc.data.value') == 42
    assert page.evaluate('state.history.length') == 1
    assert not page.evaluate("window.__calls.includes('/api/document/save')")
    page.keyboard.press('Tab')
    assert page.locator('#test-field').evaluate('(node)=>node===document.activeElement')
    page.keyboard.press('Shift+Tab')
    assert page.locator('[data-action=submit]').evaluate('(node)=>node===document.activeElement')
    page.keyboard.press('Escape')
    assert dialog.count() == 0
    assert page.locator('[data-route=home]').evaluate('(node)=>node===document.activeElement')


@pytest.mark.browser
def test_modal_submission_is_single_and_replacement_survives(page):
    page.evaluate('''() => {window.__submits=0;modal('処理','',async()=>{window.__submits++;await new Promise(resolve=>window.__finish=resolve);modal('次の画面','',()=>true,'閉じる');return true;});}''')
    page.locator('[data-action=submit]').click()
    assert page.locator('[data-action=submit]').is_disabled()
    assert page.locator('[data-action=cancel]').is_disabled()
    page.keyboard.press('Escape')
    page.evaluate("document.querySelector('[data-action=submit]').click()")
    assert page.evaluate('window.__submits') == 1
    page.evaluate('window.__finish()')
    page.get_by_role('dialog', name='次の画面').wait_for()
    page.locator('[data-action=submit]').click()
    assert page.get_by_role('dialog').count() == 0


@pytest.mark.browser
def test_modal_failure_keeps_input_and_allows_retry(page):
    page.evaluate('''() => modal('入力',field('test-field','値',''),async()=>{throw Error('入力を確認してください');})''')
    page.locator('#test-field').fill('保持する値')
    page.locator('[data-action=submit]').click()
    assert page.locator('#test-field').input_value() == '保持する値'
    assert page.locator('[data-action=submit]').is_enabled()
    assert page.locator('[data-action=cancel]').is_enabled()
    # Dialog errors are displayed inline; the duplicate global toast is hidden.
    assert page.locator('.dialog-error').is_visible()
    assert page.locator('.dialog-error').inner_text() == '入力を確認してください'
    assert page.locator('#notification').text_content() == '入力を確認してください'


@pytest.mark.browser
def test_workspace_search_and_shortcuts(page):
    from playwright.sync_api import expect
    expect(page.locator('[data-open]')).to_have_count(13)
    page.locator('#home-tool-search').fill('story dictionary')
    expect(page.locator('[data-open]')).to_have_count(1)
    expect(page.locator('[data-open=quest_routes]')).to_be_visible()
    page.locator('#home-tool-search').fill('報酬 wave')
    expect(page.locator('[data-open]')).to_have_count(1)
    expect(page.locator('[data-open=quest]')).to_be_visible()
    page.keyboard.press('Control+k')
    dialog=page.get_by_role('dialog',name='ツールを検索')
    expect(dialog).to_be_visible()
    query=dialog.locator('#tool-finder-query')
    expect(query).to_be_focused()
    query.fill('公開 ZIP')
    expect(dialog.locator('[data-find-tool]')).to_have_count(1)
    query.press('Enter')
    expect(page.get_by_role('dialog',name='公開データ出力')).to_be_visible()
    page.keyboard.press('Escape')
    page.keyboard.press('F1')
    expect(page.get_by_role('dialog',name='キーボード操作')).to_be_visible()
    page.keyboard.press('Escape')


@pytest.mark.browser
def test_workspace_dirty_status_and_bounded_notification_history(page):
    from playwright.sync_api import expect
    page.evaluate("state.dirty=true")
    expect(page.locator('#workspace-state')).to_have_text('未保存の変更あり')
    page.evaluate("state.dirty=false")
    expect(page.locator('#workspace-state')).to_be_hidden()
    page.evaluate("for(let i=0;i<55;i++)notice('履歴 '+i,i===54);notice('<img onerror=alert(1)>',true);dismissNotice()")
    page.locator('#notification-history-open').click()
    history=page.get_by_role('dialog',name='通知履歴')
    expect(history.locator('article')).to_have_count(50)
    expect(history.locator('article').first).to_contain_text('<img onerror=alert(1)>')
    assert history.locator('img').count()==0
    expect(history.locator('article').last).to_contain_text('履歴 6')
