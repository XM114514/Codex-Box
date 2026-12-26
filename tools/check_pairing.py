"""Use an isolated Windows profile and simulated Android client, never a real desktop stream."""
import json, ssl, sys, time, hashlib
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright
from websockets.sync.client import connect
from websockets.exceptions import InvalidStatus
from check_desktop import start, attach, profile, env

# Exercise all login modes without reading or writing an actual Codex profile.
fixture=profile/'synthetic-codex'
if '--check-login' in sys.argv:
    fixture.mkdir()
    env['CODEX_HOME']=str(fixture)

def login_changes(c):
    import base64
    address='codex-box-test@example.org'
    claims=base64.urlsafe_b64encode(json.dumps({'email':address}).encode()).rstrip(b'=').decode()
    login={'auth_mode':'chatgpt','tokens':{'id_token':'fixture.'+claims+'.example'}}
    relay='model_provider="custom"\n[model_providers.custom]\nbase_url="https://relay.example/v1"'
    for mode,config,auth,route in [
            ('chatgpt','',login,'official'),
            ('openai','',{'auth_mode':'apikey'},'official'),
            ('chatgpt','model_provider="custom"',login,'unknown'),
            ('chatgpt',relay,login,'thirdParty'),
            ('custom',relay,{'auth_mode':'apikey'},'thirdParty'),
            ('unknown','model_provider="custom"',{},'unknown'),
            ('unknown','',{},'official')]:
        (fixture/'config.toml').write_text(config,encoding='utf8')
        (fixture/'auth.json').write_text(json.dumps(auth),encoding='utf8')
        time.sleep(3.2)
        c.send('{"id":12,"method":"box/status","params":{"identity":true}}')
        actual=json.loads(c.recv(8))['result']
        expected={'codexRunning':True,'login':mode,'route':route}
        if mode=='chatgpt':expected['email']=address
        assert expected==actual,mode
    print('Login switching and response field limits OK',flush=True)

def end(page,proc):
    page.evaluate("window.__TAURI_INTERNALS__.invoke('control',{action:'quit'})")
    proc.wait(20)

def client(url,context,password,ticket=None):
    headers={'Authorization':'Bearer '+password}
    if ticket is not None:
        headers['X-Box-Desktop']=ticket
        url=url.rstrip('/')+'/box/v1/desktop'
    for attempt in range(3):
        try:
            return connect(url,ssl=context,additional_headers=headers,open_timeout=30,close_timeout=2)
        except (TimeoutError,EOFError,ConnectionResetError):
            if attempt==2:raise
            print('retry interrupted handshake',flush=True)
            time.sleep(2)

def initialize(c,page):
    c.send(json.dumps({'id':1,'method':'initialize','params':{'clientInfo':{'name':'codex_box','version':'1.10.2'}}}))
    info=json.loads(c.recv(20))['result']['codexBox']
    assert info['desktop']=='jpeg-v1'
    assert set(('keys','lock','shutdown','normal','displayOff','privacyScreen'))<=set(info['controls'])
    assert info['hardware'].get('os') and info['name'] and not info['codex']
    c.send('{"method":"initialized"}')
    page.get_by_text('手机已连接',exact=True).wait_for()
    assert c.ping().wait(5)
    c.send('{"id":3,"method":"box/status"}')
    status=json.loads(c.recv(5))['result']
    assert set(status)=={'codexRunning'} and isinstance(status['codexRunning'],bool)
    c.send('{"id":51,"method":"box/display"}')
    assert json.loads(c.recv(5))['result']=={'displayMode':'normal','streaming':False}
    if '--check-codex' in sys.argv:
        assert info['codexRunning'] is True and status['codexRunning'] is True
        c.send('{"id":4,"method":"box/status","params":{"identity":true}}')
        detail=json.loads(c.recv(8))['result']
        assert detail['codexRunning'] is True
        assert set(detail) <= {'codexRunning','login','email','route'}
        assert detail['login'] in ('chatgpt','custom','openai','api','unknown')
        print('Codex active · login type:',detail['login'],'· route:',detail['route'],'· email available:',bool(detail.get('email')),flush=True)
    return info

def denied(url,ctx,key,ticket=None):
    try:
        with client(url,ctx,key,ticket):
            raise AssertionError('Invalid credential accepted')
    except InvalidStatus as e:
        assert e.response.status_code in (401,403)

def check(pw):
    proc=start()
    try:
        page=attach(pw)
        time.sleep(6)
        if '--check-update' in sys.argv[2:]:
            page.locator('button.version').click()
            page.get_by_text('已是最新版本',exact=True).wait_for(timeout=30000)
            page.get_by_role('button',name='关闭',exact=True).last.click()
            print('automatic update check OK',flush=True)
        if '--check-wake' in sys.argv[2:]:
            page.get_by_title('设置',exact=True).click()
            page.get_by_role('switch',name='允许控制').wait_for()
            assert page.get_by_role('switch',name='允许控制').is_disabled()
            page.get_by_text('检测网卡',exact=True).click()
            page.locator('.wolqr svg').wait_for(timeout=45000)
            assert page.locator('.flag').count()==4
            print('physical NIC wake check and QR OK',flush=True)
            page.get_by_text('返回设备',exact=True).click()
        url=page.locator('.netdata .row b').first.inner_text()
        dest=urlsplit(url)
        cert=ssl.get_server_certificate((dest.hostname,dest.port),timeout=5)
        fingerprint=hashlib.sha256(ssl.PEM_cert_to_DER_cert(cert)).hexdigest().upper()
        assert fingerprint.startswith(page.locator('.cert b').inner_text().replace(' ',''))
        ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        ctx.load_verify_locations(cadata=cert)
        code=''.join(page.locator('.digits span').all_text_contents())
        with client(url,ctx,code) as c:
            result=initialize(c,page)
            token=result['resumeToken']
            assert len(token)==64
            page.get_by_text('允许电脑控制',exact=True).click()
            page.get_by_text('信任并允许控制',exact=True).click()
            page.get_by_text('停止并撤销控制',exact=True).wait_for()
            denied(url,ctx,code)
            assert token.encode() not in (profile/'CodexBox/pair-v1.dat').read_bytes()
            print('one-time pairing, key protection, host info OK',flush=True)
        page.get_by_text('等待手机重连',exact=True).wait_for()
        with client(url,ctx,token) as c:
            fresh=initialize(c,page)['desktopTicket']
            assert fresh!=result['desktopTicket']
            page.get_by_text('停止并撤销控制',exact=True).wait_for()
            denied(url,ctx,token,result['desktopTicket'])
            # Complete the desktop handshake, without requesting frames or inputs.
            with client(url,ctx,token,fresh):
                pass
            if '--check-login' in sys.argv:login_changes(c)
            print('phone process reconnect OK',flush=True)
        end(page,proc)
        time.sleep(1)
        proc=start()
        time.sleep(6)
        page=attach(pw)
        page.get_by_text('等待手机重连',exact=True).wait_for()
        with client(url,ctx,token) as c:
            info=initialize(c,page)
            page.get_by_text('停止并撤销控制',exact=True).wait_for()
            assert 'resumeToken' not in info
            assert 'cpu' in info['hardware'] and 'gpu' in info['hardware'], 'Host inventory incomplete'
            print('PC restart, same cert, persistent consent and inventory OK',flush=True)
            page.get_by_text('停止并撤销控制').click()
            page.get_by_text('允许电脑控制',exact=True).wait_for()
            denied(url,ctx,token,info['desktopTicket'])
            c.send('{"id":2,"method":"box/control","params":{"action":"normal"}}')
            assert json.loads(c.recv(4))['error']['code']==-32003
            page.get_by_text('设备设置',exact=True).click()
            page.get_by_text('解除配对',exact=True).click()
            page.get_by_text('确认解除配对',exact=True).click()
            page.get_by_text('等待手机连接',exact=True).wait_for()
            assert not (profile/'CodexBox/pair-v1.dat').exists()
            print('revocation and forget OK',flush=True)
        end(page,proc)
    finally:
        if proc.poll() is None:proc.terminate()

if __name__=='__main__':
    with sync_playwright() as pw:
        check(pw)
