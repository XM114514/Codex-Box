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
    for _ in range(6):
        time.sleep(.8)
        # Non-interactive adb runners do not guarantee a tty for the XML stream.
        path='/sdcard/codexbox-test.xml'
        if 'dumped to' not in shell('uiautomator','dump',path):
            continue
        root=ET.fromstring(shell('cat',path))
        for node in root.iter('node'):
            attrs=node.attrib
            if label in (attrs.get('text'),attrs.get('content-desc')):
                if tap:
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
    shell('input','keyevent','KEYCODE_WAKEUP')
    shell('wm','dismiss-keyguard')
    shell('settings','put','system','screen_off_timeout',600000)
    print(shell('am','start','-W','-n','cn.elaina.codexbox/.MainActivity'))
    time.sleep(3)
    try:
        lookup('添加 Codex 账号')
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
        tap('关于 Codex Box')
        lookup('XM114514')
        lookup(os.environ['APK_VERSION'])
        tap('关闭')
        tap('遥控')
        lookup('扫码配置开机')
    finally:
        crash=shell('logcat','-b','crash','-d','-t','24')
        if 'cn.elaina.codexbox' in crash:
            print(crash)
            raise AssertionError('app crashed')
