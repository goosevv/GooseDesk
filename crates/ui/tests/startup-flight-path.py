"""Exercise the production-bundled GooseDesk entry, local Axum, and real WASM.
Set GOOSEDESK_TEST_EXE, GOOSEDESK_TEST_WEB and optionally CHROME_BIN, GOOSE_STARTUP_PROOF.
No dependencies added to GooseDesk: this optional test harness uses Python Playwright.
"""
import json, os, re, subprocess, tempfile, urllib.request
from pathlib import Path
from datetime import datetime, timezone, timedelta
from playwright.sync_api import sync_playwright

def main():
    exe, dist = os.environ['GOOSEDESK_TEST_EXE'], os.environ['GOOSEDESK_TEST_WEB']
    out = Path(os.environ['GOOSE_STARTUP_PROOF']) if os.getenv('GOOSE_STARTUP_PROOF') else None
    if out: out.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory() as temp:
        env = dict(os.environ, GOOSEDESK_DB_PATH=str(Path(temp)/'test.sqlite3'),
                   GOOSEDESK_PORT='0', GOOSEDESK_WEB_DIR=dist, GOOSEDESK_SEED_DEMO='0')
        srv=subprocess.Popen([exe],env=env,stdout=subprocess.PIPE,text=True)
        try:
            origin=None
            for line in srv.stdout:
                hit=re.search(r'http://127\.0\.0\.1:\d+',line)
                if hit: origin=hit.group();break
            assert origin, 'local fixture service did not start'
            fixture={'revision':0,'projects':[{'id':'p','title':'Goose studio','trees':[
                {'id':'t','title':'Release plan','nodes':[{'id':'review','title':'Review the release',
                'parent_id':None,'kind':'task','status':'doing','notes':'','next_step':'','comments':[]}]}]}]}
            req=urllib.request.Request(origin+'/api/workspace',data=json.dumps(fixture).encode(),
                method='PUT',headers={'content-type':'application/json'})
            assert urllib.request.urlopen(req, timeout=6).status==200
            with sync_playwright() as play:
                b=play.chromium.launch(executable_path=os.getenv('CHROME_BIN'),args=['--disable-gpu','--disable-dev-shm-usage','--js-flags=--liftoff-only'])
                t=datetime(2026,12,22,9,30,0,tzinfo=timezone.utc)
                def make(pref=None,reduced=False):
                    c=b.new_context(viewport={'width':1280,'height':800},color_scheme='dark',
                        reduced_motion='reduce' if reduced else 'no-preference')
                    p=c.new_page();p.set_default_timeout(6000)
                    p.add_init_script('localStorage.setItem("goosedesk.lang","en");localStorage.setItem("goosedesk.theme","dark");'+
                        ('localStorage.setItem("goosedesk.motion.v1",'+json.dumps(json.dumps(pref))+');' if pref else ''))
                    p.clock.install(time=t);p.clock.pause_at(t+timedelta(seconds=1))
                    return c,p
                def goto(p): p.goto(origin,wait_until='domcontentloaded')
                def closed(p):return p.locator('#goose-launch').count()==0
                def ready(p):p.locator('#canvas-node-review').wait_for(state='attached')
                c,p=make(); remotes=[]; p.on('request',lambda r:remotes.append(r.url) if not r.url.startswith(origin) else None)
                goto(p);ready(p); cover=p.locator('#goose-launch')
                assert cover.is_visible() and p.locator('.desk').count()==1, 'WASM must start behind reveal'
                assert cover.bounding_box() == {'x':0,'y':0,'width':1280,'height':800}
                assert cover.get_attribute('aria-hidden') == 'true'
                assert p.locator('#launch-stage').get_attribute('viewBox') == '0 0 1920 1080'
                for i in range(57):
                    now=round(i*1000/30);last=round((i-1)*1000/30) if i else 0
                    if i:p.clock.run_for(now-last)
                    if out: p.screenshot(path=out/('boot-%03d.png'%i),timeout=4000)
                    if i==41:
                        rect=p.locator('#launch-brush-area').bounding_box()
                        assert abs(rect['x']+rect['width']/2-640)<1 and abs(rect['y']+rect['height']/2-400)<1
                    if i==25:
                        assert p.locator('#launch-main-stroke').get_attribute('stroke-dasharray') not in ('0.000000 205','100.000000 205')
                assert closed(p) and p.locator('#goose-boot-state').count()==0
                assert p.locator('#canvas-node-review').is_visible() and not remotes
                p.evaluate("window.dispatchEvent(new PageTransitionEvent('pageshow',{persisted:true}))");assert closed(p)
                p.locator('.search-trigger').click();assert closed(p);p.keyboard.press('Escape')
                p.reload();ready(p);assert closed(p);c.close()
                print('PASS real entry, full-viewport centered geometry, concurrent startup, soft nav, pageshow and warm reload; zero remote requests')
                for pref,reduce in [({'mode':'off'},False),({'panels':False},False),({'mode':'on'},True)]:
                    c,p=make(pref,reduce);goto(p);ready(p);assert closed(p);c.close()
                c,p=make({'mode':'on','speed':'slow'});goto(p);assert not closed(p)
                p.emulate_media(reduced_motion='reduce');p.wait_for_timeout(30);assert closed(p);c.close()
                print('PASS stored off, panels off, OS reduced + app on, live change')
                c,p=make();goto(p);p.keyboard.press('Tab');assert closed(p);c.close()
                c,p=make();goto(p);p.locator('#goose-launch').dispatch_event('click');assert closed(p);c.close()
                c,p=make();goto(p);p.evaluate('dispatchEvent(new PageTransitionEvent("pagehide",{persisted:true}))');assert closed(p);c.close()
                print('PASS first keyboard input, pointer, pagehide/back-forward')
                c,p=make();p.route('**/api/workspace',lambda r:r.fulfill(status=503,content_type='application/json',body='{"message":"start fixture error"}'))
                goto(p);alert=p.locator('.desk [role="alert"]');alert.wait_for();assert closed(p) and alert.is_visible()
                c.close(); print('PASS backend 503 immediately exposes the real application alert')
                c,p=make();pending=[]
                p.route('**/*.wasm',lambda r:pending.append(r));p.goto(origin,wait_until='commit')
                p.locator('#goose-launch').wait_for();assert p.locator('.desk').count()==0
                p.clock.run_for(2100); assert closed(p) and 'Opening GooseDesk' in p.locator('#goose-boot-state').inner_text()
                p.clock.run_for(11000);retry=p.get_by_role('button',name='Retry');assert retry.is_visible()
                assert pending;pending[0].continue_();ready(p);assert p.locator('#goose-boot-state').count()==0
                c.close(); print('PASS slow bootstrap bounded, retry restores visible state; delayed real WASM mounts')
                c,p=make();p.route('**/*.wasm',lambda r:r.abort());p.goto(origin,wait_until='commit')
                p.get_by_role('button',name='Retry').wait_for();assert closed(p)
                p.unroute('**/*.wasm');p.get_by_role('button',name='Retry').click();ready(p);assert closed(p);c.close()
                print('PASS bootstrap failure and real Retry (no reveal replay)');b.close()
        finally:
            srv.terminate();srv.wait(timeout=8)
if __name__=='__main__':main()
