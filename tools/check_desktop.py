"""Temporary integration run of our own EXE. No changes to the firewall, startup settings or Codex."""
import os, sys, json, socket, time, ctypes, subprocess, ssl, hashlib, tempfile
from pathlib import Path
from urllib.parse import urlsplit
import psutil
from playwright.sync_api import sync_playwright
from websockets.sync.client import connect
from websockets.exceptions import InvalidStatus

binary=Path(sys.argv[1] if len(sys.argv)>1 else 'target/release/CodexBox.exe').resolve()
assert not any(p.info['exe'] and Path(p.info['exe'])==binary for p in psutil.process_iter(['exe'])), "This build is already open"
root=Path('.work').resolve()
profile=Path(tempfile.mkdtemp(prefix="desktop-test-",dir=root))
env={**os.environ,'WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS':'--remote-debugging-port=0',
     'WEBVIEW2_USER_DATA_FOLDER':str(profile),'LOCALAPPDATA':str(profile)}
def wait(f,limit=25):
    until=time.monotonic()+limit
    while time.monotonic()<until:
        item=f()
        if item:return item
        time.sleep(.15)
    raise RuntimeError("Timeout: "+str(f))
def start():
    return subprocess.Popen([binary],env=env,creationflags=subprocess.CREATE_NO_WINDOW)
def attach(pw):
    port=wait(lambda:next(profile.rglob('DevToolsActivePort'),None))
    port=int(port.read_text().splitlines()[0])
    browser=pw.chromium.connect_over_cdp(f'http://127.0.0.1:{port}',timeout=10000)
    page=wait(lambda:next((p for ctx in browser.contexts for p in ctx.pages),None),8)
    print("WebView URL",page.url,flush=True)
    page.on('pageerror',lambda e:print('WebView error',str(e)[:300],flush=True))
    page.set_default_timeout(14000)
    try:page.locator('h1').wait_for(timeout=8000)
    except Exception:
        print('Page',page.url,page.title(),page.locator('body').inner_text()[:100],flush=True)
        raise
    return page
def windows(pid):
    ids=[]
    @ctypes.WINFUNCTYPE(ctypes.c_bool,ctypes.c_void_p,ctypes.c_void_p)
    def cb(h,_):
        n=ctypes.c_ulong()
        ctypes.windll.user32.GetWindowThreadProcessId(h,ctypes.byref(n))
        if n.value==pid and ctypes.windll.user32.IsWindowVisible(ctypes.c_void_p(h)):
            title=ctypes.create_unicode_buffer(256)
            ctypes.windll.user32.GetWindowTextW(ctypes.c_void_p(h),title,256)
            if title.value=='Codex Box':ids.append(h)
        return True
    ctypes.windll.user32.EnumWindows(cb,0)
    return ids
def test(pw,proc):
    process=psutil.Process(proc.pid)
    page=attach(pw)
    print("panel booted",page.locator("h1").inner_text(),flush=True)
    assert page.locator('.digits span').count()==8
    address=page.locator('.netdata .row b').first.inner_text()
    dest=urlsplit(address)
    ip=dest.hostname
    assert dest.port in (48521,48522) and ip
    if len(sys.argv)>2:assert dest.port==48522
    print("listening on",dest.port,flush=True)
    assert page.locator('.qr svg').count()>=1
    secret=lambda: ''.join(page.locator('.digits span').all_text_contents())
    pin=lambda: page.locator('.cert b').inner_text().replace(" ","")
    old=pin()
    page.get_by_text("刷新口令",exact=True).click()
    wait(lambda: pin()!=old)
    code=secret()
    anchor=pin()
    assert len(code)==8 and code.isdigit() and len(anchor)==16
    print("credential refresh OK",flush=True)
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.settimeout(4)
        s.sendto(b'CODEXBOX/2 FIND 7654321012345678',(ip,dest.port))
        payload,origin=s.recvfrom(256)
        assert origin==(ip,dest.port) and payload==b'CODEXBOX/2 HERE 7654321012345678'
        print('UDP reply from selected IP OK',flush=True)
    # Give the service time to finish the credential rotation requested above.
    time.sleep(2)
    pem=ssl.get_server_certificate((ip,dest.port),timeout=10)
    der=ssl.PEM_cert_to_DER_cert(pem)
    assert hashlib.sha256(der).hexdigest().upper().startswith(anchor)
    ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.load_verify_locations(cadata=pem)
    def handshake(*args,**kwargs):
        for attempt in range(3):
            try:return connect(*args,**kwargs)
            except (TimeoutError,EOFError,ConnectionResetError):
                if attempt==2:raise
                print("retry interrupted handshake",flush=True)
                time.sleep(2)
    def client(key):
        return handshake(address,ssl=ctx,additional_headers={'Authorization':'Bearer '+key},open_timeout=15,close_timeout=2)
    try:
        with client("invalid"):raise RuntimeError("bad password accepted")
    except InvalidStatus as e:
        assert e.response.status_code==401
    def call(c,i,method,params={}):
        c.send(json.dumps({'id':i,'method':method,'params':params}))
        response=json.loads(c.recv(15))
        assert response['id']==i
        return response
    def init(c):
        r=call(c,1,'initialize',{'clientInfo':{'name':'codex_box','title':'Codex Box','version':'1.7.0'},'capabilities':{'experimentalApi':True}})
        box=r['result']['codexBox']
        assert box["ipv4"]==ip and box["mac"]==page.locator('.netdata .row b').nth(1).inner_text()
        assert box["name"] and box["codex"]==False
        c.send('{"method":"initialized"}')
        page.get_by_text('手机已连接',exact=True).wait_for()
        assert c.ping().wait(4)
        assert call(c,2,'box/ping')['result']['ok']
        assert box['desktop']=='jpeg-v1' and 'keys' in box['controls']
        return box['desktopTicket']
    def stream(ticket):
        return handshake(address+'/box/v1/desktop',ssl=ctx,additional_headers={'Authorization':'Bearer '+code,'X-Box-Desktop':ticket},open_timeout=15,close_timeout=1)
    def denied(ticket):
        try:
            with stream(ticket):raise RuntimeError("Unauthorized desktop accepted")
        except InvalidStatus as e:
            assert e.response.status_code==403
    def allow():
        page.get_by_text('允许电脑控制',exact=True).click()
        page.get_by_text('信任并允许控制').click()
        page.get_by_text('停止并撤销控制').wait_for()
    def reopen():
        start().wait(5)
        wait(lambda:len(process.children()))
        time.sleep(2)
        return attach(pw)
    with client(code) as c:
        ticket=init(c)
        denied(ticket)
        allow()
        denied('0'*32)
        # Don't request a start frame or send any input to the user's active desktop.
        with stream(ticket):
            page.get_by_text('停止并撤销控制').click()
            page.get_by_text('允许电脑控制',exact=True).wait_for()
        denied(ticket)
        allow()
        print('TLS pin, Bearer, RPC, MAC and bidirectional heartbeats OK',flush=True)
    page.get_by_text('等待手机重连',exact=True).wait_for()
    with client(code) as c:
        fresh=init(c)
        assert ticket!=fresh
        denied(fresh)
        print('reconnect and desktop permission reset OK',flush=True)
        page.get_by_role("switch").click()
        page.locator('[role=switch][aria-checked=false]').wait_for()
        wait(lambda:(profile/'CodexBox/mode').read_text()=='normal')
        panel=next(p for p in process.children() if p.name().lower()=='codexbox.exe')
        hwnd=windows(panel.pid)[0]
        ctypes.windll.user32.PostMessageW(ctypes.c_void_p(hwnd),0x10,0,0)
        time.sleep(.75)
        print("normal after close", panel.is_running(), windows(panel.pid),flush=True)
        wait(lambda:not windows(panel.pid),10)
        assert panel.is_running()
        print("normal mode hides panel OK",flush=True)
        page.evaluate("window.__TAURI_INTERNALS__.invoke('control',{action:'light-on'})")
        wait(lambda:not panel.is_running(),12)
        assert (profile/'CodexBox/mode').read_text()=='light'
        time.sleep(1)
        assert c.ping().wait(5)
        assert call(c,3,'box/ping')['result']['ok']
        children=process.children(recursive=True)
        assert not children
        print('light mode, zero child processes, retained WSS. Working set MiB', round(process.memory_info().rss/1048576,1),flush=True)
        page=reopen()
        page.get_by_text('手机已连接',exact=True).wait_for()
        for action in ['close','minimize','switch','collapse']:
            panel=next(p for p in process.children() if p.name().lower()=='codexbox.exe')
            hwnd=windows(panel.pid)[0]
            if action=='minimize':
                ctypes.windll.user32.PostMessageW(ctypes.c_void_p(hwnd),0x112,0xF020,0)
            elif action=='switch':
                page.get_by_role('switch').click()
                page.locator('[role=switch][aria-checked=false]').wait_for()
                page.get_by_role('switch').click()
            elif action=='collapse':
                page.get_by_text('收起到托盘',exact=True).click()
            else:
                ctypes.windll.user32.PostMessageW(ctypes.c_void_p(hwnd),0x10,0,0)
            wait(lambda:not panel.is_running(),12)
            assert not process.children(recursive=True)
            assert c.ping().wait(3)
            print("light "+action+" OK",flush=True)
            page=reopen()
            page.get_by_text('手机已连接',exact=True).wait_for()
        page.get_by_text('设备设置',exact=True).click()
        page.get_by_text('解除配对',exact=True).click()
        page.get_by_text('确认解除配对',exact=True).click()
        page.get_by_text('等待手机连接',exact=True).wait_for()
        assert pin()!=anchor and len(secret())==8
    page.get_by_text('暂停服务',exact=True).click()
    page.get_by_text('连接已暂停',exact=True).wait_for()
    print("restore, revoke and pause OK",flush=True)
    page.evaluate("window.__TAURI_INTERNALS__.invoke('control',{action:'quit'})")
    proc.wait(8)
    print("exit OK",flush=True)

# Optional second argument reserves the adapter's primary port to test port fallback.
if __name__=='__main__':
    with sync_playwright() as pw, socket.socket(socket.AF_INET,socket.SOCK_STREAM) as reserved:
        if len(sys.argv)>2:reserved.bind((sys.argv[2],48521))
        proc=start()
        try:test(pw,proc)
        finally:
            if proc.poll() is None:proc.terminate()
