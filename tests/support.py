"""Shared synthetic fixtures and browser helpers (not collected as tests)."""
from __future__ import annotations
import base64
import io
import json
import math
import wave
from pathlib import Path

import pytest
from PIL import Image
from server.native_bridge import NativeBridge
from server.native_html import build_html
from browser_support import chromium_path

CHROME = chromium_path()
MOTION = Path(__file__).resolve().parent / 'fixtures' / 'motion'

def fixture(root: Path):
    root.mkdir(parents=True,exist_ok=True)
    (root/'assets').mkdir(exist_ok=True)
    path=root/'assets/ui.png'
    im=Image.new('RGBA',(120,60),(40,210,100,255))
    for x in range(60,120):
        for y in range(60): im.putpixel((x,y),(230,60,60,255))
    im.save(path)
    window=Image.new('RGBA',(24,24),(30,30,220,255))
    for x in range(7,17):
        for y in range(7,17): window.putpixel((x,y),(255,200,30,180))
    window.save(root/'assets/window.png')
    uv_left={'u0':0,'v0':0,'u1':.5,'v1':1}
    uv_right={'u0':.5,'v0':0,'u1':1,'v1':1}
    result={'version':2,'scene':'sample','assets':{'background':{'main':{'file':'./assets/ui.png'}},
      'bgm':{},'se':{},'ui':{'image':{'left':{'file':'./assets/ui.png','uv':uv_left,'px':-300,'py':20,'sx':2,'sy':2,'rotate':math.pi/8}},
       'button':{'start':{'state':{'idle':{'file':'./assets/ui.png','uv':uv_left},'on push':{'file':'./assets/ui.png','uv':uv_right}},'px':300,'py':0,'sx':2,'sy':2,'rotate':0}},
       'toggle button':{'switch':{'state':{'off':{'file':'./assets/ui.png','uv':uv_left},'on':{'file':'./assets/ui.png','uv':uv_right}},'default':'off','px':50,'py':200}},
       'window':{'frame':{'file':'./assets/window.png','size':{'width':220,'height':100},'slice':{'left':7,'right':7,'top':7,'bottom':7},'fill':'stretch','alpha':'source','px':0,'py':-220}}},'animation':{}},
       'asset_order':['ui.image.left','ui.button.start','ui.toggle button.switch','ui.window.frame'],
       'critical':['ui.image.left'],'prefetch':[]}
    out=root/'out/scene';out.mkdir(parents=True,exist_ok=True)
    (out/'sample.json').write_text(json.dumps(result,ensure_ascii=False),encoding='utf-8')
    return result


def unpack_image(value):
    assert value['image'].startswith('data:image/png;base64,')
    with Image.open(io.BytesIO(base64.b64decode(value['image'].split(',',1)[1]))) as img:
        return img.copy()


def copy_motion(root):
    (root/'assets').mkdir(exist_ok=True)
    for filename in ('synthetic.ExportJson','synthetic.plist','synthetic.png'):
        (root/'assets'/filename).write_bytes((MOTION/filename).read_bytes())


def create_scene(tmp_path):
    d=tmp_path/'assets';d.mkdir(exist_ok=True)
    for name,color in [('one.png',(230,90,70,255)),('two.png',(80,160,230,255))]:
        Image.new('RGBA',(120,80),color).save(d/name)
    with wave.open(str(d/'button.wav'),'wb') as w:
        w.setnchannels(1);w.setsampwidth(2);w.setframerate(8000);w.writeframes(b'\x00\x00'*800)
    default=lambda image,x,y:{'file':'./assets/'+image,'px':x,'py':y,'sx':1,'sy':1,'rotate':0}
    state=lambda path:{'file':'./assets/'+path,'uv':{'u0':0,'v0':0,'u1':1,'v1':1}}
    return {'version':2,'scene':'test','assets':{
      'background':{},'bgm':{},'se':{'click':{'file':'./assets/button.wav'}},
      'ui':{'image':{
         'under':default('one.png',0,0),'over':default('two.png',400,0),
         'scrolled':default('one.png',0,200),'scrolled_far':default('two.png',0,80)
      },'button':{'sound':{'px':0,'py':-200,'sx':1,'sy':1,'rotate':0,'state':{'idle':state('one.png'),'on push':state('two.png')},'se':'click'}},
        'toggle button':{
          'left':{'px':-250,'py':0,'default':'on','group':'switch', 'state':{'off':state('one.png'),'on':state('two.png')}},
          'right':{'px':-100,'py':0,'default':'off','group':'switch','state':{'off':state('one.png'),'on':state('two.png')}}
        },'window':{}},'animation':{}
      },'asset_order':['ui.image.under','ui.image.scrolled','ui.image.over','ui.toggle button.left','ui.toggle button.right','ui.button.sound'],
      'scroll_groups':{'list':{'px':0,'py':200,'width':260,'height':120,'scroll_x':False,'scroll_y':True,'members':['ui.image.scrolled','ui.image.scrolled_far']}},
      'critical':[],'prefetch':[]}


def open_browser(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import sync_playwright
    native=NativeBridge(tmp_path)
    playwright_inst=sync_playwright().start()
    browser=playwright_inst.chromium.launch(headless=True, executable_path=CHROME, args=['--no-sandbox','--autoplay-policy=no-user-gesture-required'])
    page=browser.new_page(viewport={'width':1500,'height':900})
    errors=[];requests=[]
    page.on('pageerror', lambda e: errors.append(str(e)))
    page.on('request',lambda req:requests.append(req.url))
    page.expose_binding('native_request', lambda source,path,data=None:native.request(path,data))
    page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
    page.set_content(build_html(), wait_until='domcontentloaded')
    return native,playwright_inst,browser,page,errors,requests


def canvas_xy(page,px,py):
    r=page.locator('#scene-preview').bounding_box()
    assert r
    return r['x'] + r['width'] * (640+px)/1280, r['y'] + r['height'] * (360-py)/720

