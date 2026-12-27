"""Use an isolated Windows profile and simulated Android client, never a real desktop stream."""
import json, ssl, sys, time, hashlib
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright
from websockets.sync.client import connect
from websockets.exceptions import InvalidStatus
from check_desktop import start, attach, profile, env

# Exercise all login modes without reading or writing an actual Codex profile.
fixture=profile/'synthetic-codex'
if '--check-login' in sys.argv or '--check-library' in sys.argv:
    fixture.mkdir()
    env['CODEX_HOME']=str(fixture)

def library_checks(c,page):
    import sqlite3, base64
    from pathlib import Path
    ids=['aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa','bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb']
    sessions=fixture/'sessions'
    sessions.mkdir(exist_ok=True)
    for key in ids:(sessions/(key+'.jsonl')).write_bytes(b'{}\n')
    with sqlite3.connect(fixture/'state_5.sqlite') as db:
        db.execute("create table threads(id,name,title,first_user_message,updated_at_ms,cwd,archived,is_pinned,project_id,source,thread_source,rollout_path,attached_thread_parent_id)")
        db.execute("create table projects(id,name)")
        for index,key in enumerate(ids):
            db.execute("insert into threads values(?,?,?,?,?,?,?,?,?,?,?,?,?)",(key,'local'+str(index),'','',index,str(Path.cwd()),0,0,None,'vscode','user',str(sessions/(key+'.jsonl')),None))
    with sqlite3.connect(fixture/'thread_history_1.sqlite') as db:
        db.execute("create table thread_items(thread_id,turn_id,item_id,rollout_ordinal,created_at_ms,item_type,item_json,updated_at_ordinal)")
        db.execute("create table thread_turns(thread_id,turn_id,duration_ms,rollout_byte_offset,status,started_at)")
        db.execute("create table thread_history_projection_state(thread_id,next_rollout_byte_offset)")
        db.executemany("insert into thread_history_projection_state values(?,?)",[(ids[0],3),(ids[1],10000)])
        for n in range(40):
            item={'type':'agentMessage','text':str(n)} if n else {'type':'imageView','path':'icons/icon.png'}
            db.execute("insert into thread_items values(?,?,?,?,?,?,?,0)",(ids[0],'turn',str(n),n,n,item['type'],json.dumps(item)))
        db.execute("insert into thread_items values(?,?,?,?,?,?,?,0)",(ids[0],'turn','hidden',42,42,'reasoning','{}'))
    def rpc(op='list',method='box/library',**fields):
        c.send(json.dumps(dict(method=method,id=133,params=dict(op=op,**fields))))
        return json.loads(c.recv(6))['result']
    assert 'error' in rpc()
    assert 'error' in rpc('start',method='box/sound')
    page.get_by_title('设置',exact=True).click()
    switch=page.get_by_role('switch',name='允许读取对话')
    switch.click()
    page.locator('[aria-label="允许读取对话"][aria-checked="true"]').wait_for()
    for account in ['A','B',None]:
        claims=base64.urlsafe_b64encode(json.dumps(dict(email='test@example.org')).encode()).rstrip(b'=').decode()
        login=dict(auth_mode='chatgpt',tokens=dict(id_token='test.'+claims+'.example',account_id=account)) if account else dict(auth_mode='apikey')
        (fixture/'auth.json').write_text(json.dumps(login))
        data=rpc()
        assert {i['id'] for i in data['items']}==set(ids)
        assert data['account']==(dict(email='test@example.org',id=account) if account else None)
    p=rpc('open',id=ids[0])
    assert len(p['items'])==32 and p['more']
    media=p['items'][0]['media'][0]
    assert base64.b64decode(rpc('media',id=media['id'])['data'])==Path('icons/icon.png').read_bytes()
    rest=rpc('open',id=ids[0],offset=p['next'])
    assert len(rest['items'])==8 and rest['items'][-1]['text']=='39' and not rest['more']
    assert rpc('check',id=ids[0])['rewind'] is None
    with sqlite3.connect(fixture/'thread_history_1.sqlite') as db:
        db.execute("update thread_items set item_json=?, updated_at_ordinal=100 where rollout_ordinal=39",(json.dumps(dict(type='agentMessage',text='updated')),))
    assert rpc('check',id=ids[0])['rewind']==0
    assert rpc('open',id=ids[0],offset=39)['items'][0]['text']=='updated'
    entry=sessions/(ids[1]+'.jsonl')
    entry.write_text(json.dumps(dict(type='event_msg',payload=dict(type='item_completed',item=dict(type='AgentMessage',content=[dict(text='current')])))))
    assert rpc('open',id=ids[1])['items'][0]['text']=='current'
    entry.unlink()
    assert rpc('check',id=ids[1])['removed']
    assert {i['id'] for i in rpc()['items']}=={ids[0]}
    assert 'error' in rpc('media',id='icons/icon.png')
    switch.click()
    page.locator('[aria-label="允许读取对话"][aria-checked="false"]').wait_for()
    assert 'error' in rpc('media',id=media['id'])
    page.get_by_title('返回首页',exact=True).click()
    print('Library grants / identities / 40 items / attachment / audio gate OK',flush=True)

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
    c.send(json.dumps({'id':1,'method':'initialize','params':{'clientInfo':{'name':'codex_box','version':'1.18.0'}}}))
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
            if "--check-library" in sys.argv:library_checks(c,page)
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
