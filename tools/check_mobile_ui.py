"""Run only on a clean disposable emulator. Never supply real credentials."""
import os
import re
import subprocess
import time
from xml.etree import ElementTree as ET


def shell(*args):
    return subprocess.check_output(['adb','shell',*map(str,args)],text=True,timeout=25).strip()


def lookup(label, *, tap=False):
    root=None
    previous=None
    for _ in range(10):
        time.sleep(.8)
        # The account countdown emits an accessibility event every second. Do not wait for idle.
        root=ET.fromstring(device.dump_hierarchy(compressed=False))
        # A freshly booted cloud Pixel can report a launcher ANR above the app.
        # Only acknowledge that specific system dialog. Never hide app crashes.
        labels={n.get('text','') for n in root.iter('node')}
        if any(t.startswith('Pixel Launcher') and 'responding' in t for t in labels):
            close_launcher=next((n for n in root.iter('node') if n.get('text')=='Close app' and n.get('package')=='android'),None)
            if close_launcher is not None:
                x,y,x2,y2=map(int,re.findall(r'\d+',close_launcher.get('bounds')))
                shell('input','tap',(x+x2)//2,(y+y2)//2)
                print('Closed hung Pixel Launcher on disposable emulator',flush=True)
                time.sleep(2)
                if label=='添加 Codex 账号':
                    shell('am','start','-W','-n','cn.elaina.codexbox/.MainActivity')
                continue
        for node in root.iter('node'):
            attrs=node.attrib
            if label in ('隐藏邮箱',) and attrs.get('checkable')!='true':
                continue
            if label in (attrs.get('text'),attrs.get('content-desc')):
                if tap:
                    # Wait for the sheet's slide animation, including slow software rendering.
                    if previous!=attrs['bounds']:
                        previous=attrs['bounds']
                        break
                    x,y,x2,y2=map(int,re.findall(r'\d+',attrs['bounds']))
                    shell('input','tap',(x+x2)//2,(y+y2)//2)
                print('OK',label,flush=True)
                return attrs
    print('Focus', [s for s in shell('dumpsys','window','windows').splitlines() if 'mCurrentFocus' in s])
    if root is not None:
        print('Visible controls',[(v.get('text') or v.get('content-desc'))[:38] for v in root.iter('node')
              if v.get('text') or v.get('content-desc')][:25])
    raise AssertionError('Missing control: '+label)


def tap(label):
    return lookup(label,tap=True)


if __name__=='__main__':
    assert shell('getprop','ro.kernel.qemu')=='1'
    import uiautomator2 as u2
    device=u2.connect()
    device.jsonrpc.setConfigurator({"waitForIdleTimeout":0,"waitForSelectorTimeout":0})
    shell('input','keyevent','KEYCODE_WAKEUP')
    shell('wm','dismiss-keyguard')
    shell('settings','put','system','screen_off_timeout',600000)
    # The CI AVD may advertise a physical keyboard. Explicitly enable the on-screen IME.
    shell('settings','put','secure','show_ime_with_hard_keyboard',1)
    # New emulator's first full-screen tutorial owns IME focus until acknowledged.
    shell('settings','put','secure','immersive_mode_confirmations','confirmed')
    print(shell('am','start','-W','-n','cn.elaina.codexbox/.MainActivity'))
    time.sleep(3)
    try:
        lookup('添加 Codex 账号')
        tap('预览账号卡片')
        pid=shell('pidof','cn.elaina.codexbox')
        refresh=tap('刷新全部账号')
        x,y,x2,y2=map(int,re.findall(r'\d+',refresh['bounds']))
        for _ in range(3):
            shell('input','tap',(x+x2)//2,(y+y2)//2)
        shell('input','swipe',500,1620,500,610,450)
        assert lookup('刷新全部账号')['bounds']==refresh['bounds']
        assert pid and shell('pidof','cn.elaina.codexbox')==pid
        print("Same process after 4 taps and scrolling",flush=True)
        tap('退出示例')
        tap('设置')
        lookup('账号管理')
        tap('刷新间隔')
        tap('15 秒')
        lookup('15 秒')
        tap('刷新间隔')
        assert lookup('15 秒')['selected']=='true'
        assert lookup('1 秒')['selected']=='false'
        tap('取消')
        tap('颜色模式')
        tap('莫奈取色')
        lookup('莫奈取色')
        tap('玻璃效果')
        tap('液态玻璃')
        lookup('底栏通透度')
        tap('完成')
        tap('隐藏邮箱')
        assert lookup('隐藏邮箱')['checked']=='true'
        tap('隐藏邮箱')
        assert lookup('隐藏邮箱')['checked']=='false'
        tap('关于 Codex Box')
        tap('Codex Box 图标')
        lookup('XM114514')
        lookup(os.environ['APK_VERSION'])
        # Resolve coordinates once. Calling lookup between taps exceeds the 1.4 s gesture window.
        title=lookup('Codex Box')
        x,y,x2,y2=map(int,re.findall(r'\d+',title['bounds']))
        for _ in range(5):
            shell('input','tap',(x+x2)//2,(y+y2)//2)
            time.sleep(.13)
        lookup('局域网直连')
        lookup('启动电脑上的 UU 远程')
        lookup('同步剪贴板')
        tap('GitHub Token')
        lookup('自定义 GitHub Token')
        tap('取消')
        tap('遥控')
        lookup('扫码配置开机')
        # This device has no credentials and no LAN pairing. Exercise only its offline preview.
        tap('体验遥控示例')
        time.sleep(1.2)
        shell('input','swipe',500,1500,500,530,380)
        tap('隐私模式')
        tap('关闭显示器')
        assert lookup('关闭显示器')['selected']=='true'
        tap('隐私屏保')
        assert lookup('关闭显示器')['selected']=='false'
        assert lookup('隐私屏保')['selected']=='true'
        tap('隐私屏保')
        assert lookup('隐私屏保')['selected']=='false'
        shell('input','swipe',520,1610,520,930,360)
        tap('受控端静音')
        assert lookup('受控端静音')['selected']=='true'
        tap('锁定受控端')
        assert lookup('锁定受控端')['selected']=='true'
        tap('取消')
        tap('远程关机')
        lookup('确认关闭电脑？')
        tap('继续')
        lookup('确定要关机吗？')
        lookup('确认关机')
        tap('返回')
        lookup('远程关机')
        shell('input','swipe',510,520,510,1700,420)
        tap('电脑控制')
        lookup('远程桌面画面')
        if 'ImmersiveModeConfirmation$ClingWindowView' in shell('dumpsys','input_method'):
            tap('Got it')
            time.sleep(1)
        assert 'ImmersiveModeConfirmation$ClingWindowView' not in shell('dumpsys','input_method')
        tap('键盘')
        for _ in range(16):
            time.sleep(.5)
            ime=shell('dumpsys','input_method')
            if 'mInputShown=true' in ime:
                break
        else:
            # Only the isolated demo is running. Print field names and state, never user text.
            for line in ime.splitlines():
                if any(k in line for k in ('mInputShown','mServedView','mNextServedView','mShowRequested',
                                           'mCurFocusedWindow','inputType=','mImeWindowVis','mCurId=')):
                    print(line[:300])
            windows=shell('dumpsys','window','windows')
            print([s[:250] for s in windows.splitlines() if 'ime ' in s.lower() or 'InputMethod' in s][-10:])
            print([s[:220] for s in shell('logcat','-d','-s','InputMethodManager','ImeTracker').splitlines()][-20:])
            raise AssertionError('IME not visible')
        shell('input','text','hello')
        shell('input','keyevent','KEYCODE_BACK')
        lookup('远程桌面画面')
        print('Native IME opened and dismissed in offline preview',flush=True)
    finally:
        crash=shell('logcat','-b','crash','-d','-t','24')
        if 'cn.elaina.codexbox' in crash:
            print(crash)
            raise AssertionError('app crashed')
