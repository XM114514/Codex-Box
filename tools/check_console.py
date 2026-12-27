"""Drive the bundled viewer with a synthetic RFB server. No network or real input."""
import base64
from pathlib import Path
import struct
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright

root = Path('.work/android/base/assets/console')
out = Path('output/playwright')
out.mkdir(parents=True, exist_ok=True)


def serve(route):
    url = urlsplit(route.request.url)
    assert url.hostname == 'console.invalid' and url.path in ('/index.html', '/console.js')
    route.fulfill(path=root / url.path[1:])


def send(data):
    page.evaluate("data => window.sim.postMessage('b' + data)", base64.b64encode(data).decode())


def until(condition,timeout=5000):
    for _ in range(timeout//40):
        if page.evaluate(condition):
            return
        page.wait_for_timeout(40)
    raise AssertionError((condition,errors,page.locator("h2").text_content()))


def read():
    until("window.responses.length>0", timeout=5000)
    return bytes(page.evaluate("window.responses.shift()"))


with sync_playwright() as p:
    browser = p.chromium.launch(channel='msedge', headless=True)
    page = browser.new_page(viewport={'width': 412, 'height': 860}, has_touch=True)
    page.set_default_timeout(6000)
    errors = []
    page.on('pageerror', lambda err: errors.append(str(err)))
    page.route('**/*', serve)
    page.goto('https://console.invalid/index.html')
    page.evaluate("""()=>{
        const pair=new MessageChannel()
        window.responses=[]
        window.sim=pair.port1
        sim.onmessage=({data})=>{
            if(data.startsWith("b"))responses.push(Array.from(atob(data.slice(1)),x=>x.charCodeAt(0)))
            if(data==="exit")window.exited=true
        }
        window.postMessage("console",location.origin,[pair.port2])
    }""")
    send(b'RFB 003.008\n')
    assert read()==b'RFB 003.008\n'
    send(b'\x01\x02')
    assert read()==b'\x02'
    send(bytes(range(16)))
    page.locator('#access').fill('demo')
    page.screenshot(path=out/'console-access.png')
    page.locator('#connect').click()
    assert len(read())==16
    assert not page.locator('#access').input_value()
    send(bytes(4))
    assert read()==b'\x01'
    size=struct.pack('>HH',160,90)
    fmt=struct.pack('>BBBBHHHBBBxxx',32,24,0,1,255,255,255,16,8,0)
    send(size+fmt+struct.pack('>I',4)+b'Demo')
    page.locator('footer').wait_for()
    assert read()[0]==0
    assert read()[0]==2
    assert read()[0]==3
    send(bytes([0,0,0,1])+bytes(4)+size+bytes(4)+bytes([25,48,80,0])*160*90)
    until("""()=>{
        let c=document.querySelector('canvas')
        return c&&c.width===160&&c.getContext("2d").getImageData(2,2,1,1).data[2]===80
    }""")
    page.evaluate('window.responses=[]')
    page.locator('#toggle').click()
    page.get_by_role('button', name='a', exact=True).click()
    assert read() == bytes([4,1,0,0,0,0,0,97])
    assert read() == bytes([4,0,0,0,0,0,0,97])
    page.locator('#enter').click()
    assert read()[-2:]==bytes([255,13])
    assert read()[1]==0
    page.locator('#zoom').click()
    page.locator('#zoom').click()
    page.locator('#screen canvas').first.tap()
    until('window.responses.some(p=>p[0]===5&&p[1]===1)')
    page.screenshot(path=out/'console-controls.png')
    page.set_viewport_size({'width':860,'height':412})
    page.wait_for_timeout(350)
    assert page.locator('#screen').bounding_box()['height']>80
    page.evaluate("window.sim.postMessage('end')")
    page.locator('#leave').click()
    until('window.exited')
    assert not errors, errors
    browser.close()
    print('Console OK: discovery-independent viewer, access challenge, canvas pixels, pointer, key down/up, zoom, exit')
