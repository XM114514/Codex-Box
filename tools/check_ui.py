"""UI-only checks of built assets with a simulated local IPC snapshot. No LAN listener."""
from playwright.sync_api import sync_playwright
from pathlib import Path
import json
out=Path("output/playwright")
out.mkdir(parents=True,exist_ok=True)
sample=dict(name="以太网",label="Realtek PCIe GbE Family Controller",kind="以太网",ip="192.168.10.20",mac="02:10:20:30:40:50",prefix=24)
state=dict(light=True,selected=sample,adapters=[sample],link=dict(running=True,discovering=True,online=False,fingerprint="13DA712C5F19002A"*4,pin="13DA 712C 5F19 002A",code="48219536",seconds=287,address="wss://192.168.10.20:48521",note="连接服务已启动，等待手机搜索"))
with sync_playwright() as p:
    b=p.chromium.launch(channel="msedge",headless=True)
    pg=b.new_page(viewport={"width":964,"height":676})
    pg.route("**/*",lambda route: route.fulfill(path=Path('dist')/(route.request.url.split('test/')[-1] or 'index.html')))
    pg.add_init_script("""window.testState="""+json.dumps(state)+""";window.__TAURI_INTERNALS__={invoke:async (key,args)=>{
        if(key==='status') return JSON.stringify(window.testState);
        if(args.action.startsWith('light-'))window.testState.light=args.action==='light-on';
        if(args.action==='desktop-on 9') window.testState.link.desktopAllowed=true;
        if(args.action==='desktop-off') Object.assign(window.testState.link,{desktopAllowed:false,streaming:false});
        if(args.action==='toggle') window.testState.link.running=!window.testState.link.running;
    }}""")
    pg.goto('https://box.test/')
    pg.get_by_text("等待手机连接").wait_for()
    print(pg.locator('body').aria_snapshot())
    pg.screenshot(path=out/"panel.png")
    pg.locator('.qr svg').first.screenshot(path=out/"qr.png")
    pg.get_by_title('放大配对二维码').click()
    pg.locator('.zoom svg').screenshot(path=out/"zoom.png")
    pg.keyboard.press("Escape")
    pg.get_by_title("连接帮助").click()
    pg.get_by_text("手机搜不到电脑").wait_for()
    pg.keyboard.press("Escape")
    pg.get_by_role("switch").click()
    pg.locator('[role=switch][aria-checked=false]').wait_for()
    pg.get_by_text("暂停服务").click()
    pg.get_by_text("连接已暂停").wait_for()
    pg.get_by_text("开启服务",exact=True).click()
    pg.get_by_text("等待手机连接").wait_for()
    pg.get_by_title("切换外观").click()
    pg.set_viewport_size({"width":790,"height":590})
    pg.evaluate("Object.assign(window.testState.link,{online:true,connectionId:'9',code:'',bound:'192.168.10.35',checks:9,uptime:97,latency:3,note:'已验证 192.168.10.35，连接已加密'})")
    pg.get_by_text("手机已连接").wait_for()
    pg.screenshot(path=out/"connected.png")
    assert not pg.locator('.qr').count()
    pg.get_by_text("允许电脑控制",exact=True).click()
    pg.get_by_text("信任并允许控制").click()
    pg.get_by_text("停止并撤销控制").wait_for()
    pg.evaluate("window.testState.link.streaming=true")
    pg.get_by_text("正在共享电脑屏幕").wait_for()
    pg.get_by_text("停止并撤销控制").click()
    pg.get_by_text("允许电脑控制",exact=True).wait_for()
    pg.get_by_text("解除配对").click()
    pg.get_by_text("断开当前手机？").wait_for()
    assert pg.evaluate("document.documentElement.scrollWidth<=innerWidth")
    b.close()
    print("UI OK")
