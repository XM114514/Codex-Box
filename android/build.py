"""Rebuild only the user's 1.6.4 APK, retaining its application ID."""
import os,hashlib,subprocess,sys,zipfile, pathlib, re, secrets
from pathlib import Path
root = Path(__file__).resolve().parents[1]
os.chdir(root)
source = Path(sys.argv[1])
if hashlib.sha256(source.read_bytes()).hexdigest() != '007f989b2a864878eb1d6775cb0aae7a04ab770db6a02bed67078647c5e79ca9':
    sys.exit("Expected the original 1.6.4 APK for this build.")
sdk = Path(os.environ.get("ANDROID_HOME",r"D:\Program\Code\AndroidSDK"))
tools = sdk/'build-tools/35.0.0'
android = sdk/'platforms/android-35/android.jar'
apktool=os.environ.get('APKTOOL_JAR',r'D:\Program\Code\reverse\apktool\apktool.jar')
build=root/'.work/android'
build.mkdir(parents=True,exist_ok=True)
dist=root/'release'/'0.2.0'
dist.parent.mkdir(exist_ok=True)
dist.mkdir(exist_ok=True)
zxing=root/'.work/deps/zxing.jar'
if not zxing.exists():
    import urllib.request
    zxing.parent.mkdir(parents=True,exist_ok=True)
    urllib.request.urlretrieve("https://repo.maven.apache.org/maven2/com/google/zxing/core/3.5.3/core-3.5.3.jar",zxing)
if hashlib.sha256(zxing.read_bytes()).hexdigest()!='8d8064c1636fdaef7189dd9055c7d59950a8940a12f2293956446ec3c109fd82':
    sys.exit("ZXing 3.5.3 checksum mismatch")
def run(*args):
    subprocess.run(list(map(str,args)),check=True)
def tool(*args): run('java','-jar',apktool,*args,'-p',build/'framework')
apk=build/'original.apk'
apk.write_bytes(source.read_bytes())
work=build/'base'
tool('d','-f','-o',work,apk)
def edit(path,pairs):
    data=path.read_text(encoding='utf-8')
    for old,new in pairs:
        if data.count(old)!=1:raise ValueError((path,old,data.count(old)))
        data=data.replace(old,new)
    path.write_text(data,encoding='utf-8')
edit(work/'AndroidManifest.xml',[
    ('<application ', '<uses-permission android:name="android.permission.CAMERA"/>\n    <uses-feature android:name="android.hardware.camera" android:required="false"/>\n    <uses-feature android:name="android.hardware.camera.autofocus" android:required="false"/>\n    <application '),
    ('</application>','<activity android:name="box.mobile.ScanActivity" android:screenOrientation="portrait" android:exported="false"/>\n    </application>')])
edit(work/'apktool.yml',[('versionCode: 11','versionCode: 12'),('versionName: 1.6.4','versionName: 1.7.0')])
smali=work/'smali/cn/elaina/codexbox'
def before(old,new):return (old,new+'\n\n    '+old)
def escape(text):return text.encode('unicode_escape').decode('ascii')
edit(smali/'ConsoleActivity.smali',[
    before('.line 811\n    invoke-virtual {p0}, Lcn/elaina/codexbox/ConsoleActivity;->getPal()Lcn/elaina/codexbox/Colors;',
    'invoke-static {p0, v11, v13, v12}, Lbox/mobile/Link;->attach(Landroid/app/Activity;Landroid/widget/LinearLayout;Landroid/widget/EditText;Landroid/widget/EditText;)V'),
    before('.line 826\n    new-instance v4, Lcn/elaina/codexbox/ConsoleActivity$$ExternalSyntheticLambda11;',
        'invoke-static {v11}, Lbox/mobile/Link;->submitView(Landroid/widget/LinearLayout;)V'),
    before('.line 2139\n    invoke-super {p0, p1, p2, p3}, Lcn/elaina/codexbox/AccountsActivity;->onActivityResult(IILandroid/content/Intent;)V',
        'invoke-static {p0, p1, p2, p3}, Lbox/mobile/Link;->scanResult(Landroid/app/Activity;IILandroid/content/Intent;)V'),
    before('invoke-virtual {v1, p0, v0}, Lcn/elaina/codexbox/AppServer;->configure(Ljava/lang/String;Ljava/lang/String;)V',
        'invoke-static {p0, v0}, Lbox/mobile/Link;->before(Ljava/lang/String;Ljava/lang/String;)V'),
    (escape("填写电脑提供的 Box 或 Codex App Server 安全地址和专用连接口令。请勿填写 ChatGPT 凭据或 API Key。"),'扫描电脑上的二维码，或搜索电脑后输入口令。'),
    (escape('使用受信任的 TLS 证书。仅记住地址，口令只在本次运行中保留。'),'扫码会自动校验证书，手动连接请核对电脑上的指纹。'),
    (escape("wss://主机名:端口"),"wss://电脑IP:48521")])
edit(smali/'AppServer.smali',[
    before('invoke-virtual {p4}, Lokhttp3/OkHttpClient$Builder;->build()Lokhttp3/OkHttpClient;',
           'invoke-static {p4}, Lbox/mobile/Link;->secure(Ljava/lang/Object;)V'),
    ('const-wide/16 p5, 0x9','const-wide/16 p5, 0x32')])
edit(smali/'AppServer$connect$1.smali',[
    before('invoke-static {p1, p2}, Lcn/elaina/codexbox/AppServer;->access$setCapabilities$p(Lcn/elaina/codexbox/AppServer;Lorg/json/JSONObject;)V',
    'invoke-static {p2}, Lbox/mobile/Link;->connected(Lorg/json/JSONObject;)V')])
edit(smali/'DesktopPipe.smali',[
    (escape("桌面授权或服务不可用"),"请先在电脑允许控制，再重新进入"),
    before('invoke-virtual {v1}, Lokhttp3/Request$Builder;->build()Lokhttp3/Request;',
           'invoke-static {v1}, Lbox/mobile/Link;->desktop(Ljava/lang/Object;)V')])
for name in ['MainActivity.smali','AppServer$connect$1.smali']:
    edit(smali/name,[('"1.6.4"','"1.7.0"')])
classes=build/'java170'
dex=build/'dex170'
for d in (classes,dex):d.mkdir(exist_ok=True)
run('javac','--release','8','-encoding','UTF-8','-classpath',str(android)+os.pathsep+str(zxing),'-d',classes,*sorted((root/'android').glob('*.java')))
run('java','-cp',tools/'lib/d8.jar','com.android.tools.r8.D8','--min-api','26','--lib',android,'--output',dex,zxing,*sorted(classes.rglob('*.class')))
tool('b',work,'-o',build/'unsigned.apk')
with zipfile.ZipFile(build/'unsigned.apk','a') as z:z.write(dex/'classes.dex','classes2.dex')
run(tools/'zipalign.exe','-f','-p','4',build/'unsigned.apk',build/'aligned.apk')
key=build/'alpha.jks'
pw=build/'local-password'
if not key.exists():
    pw.write_text(secrets.token_hex(32))
    run('keytool','-genkeypair','-keyalg','RSA','-keysize',3072,'-alias','alpha','-keystore',key,'-storepass:file',pw,'-dname','CN=Codex Box local alpha','-validity',3650)
out=dist/'CodexBox-1.7.0.apk'
sign=['java','-jar',tools/'lib/apksigner.jar']
run(*sign,'sign','--v4-signing-enabled','false','--ks',key,'--ks-pass','file:'+str(pw),'--out',out,build/'aligned.apk')
run(*sign,'verify','--verbose',out)
meta=subprocess.check_output([str(tools/'aapt.exe'),'dump','badging',str(out)]).decode('utf-8','replace')
assert "name='cn.elaina.codexbox' versionCode='12' versionName='1.7.0'" in meta and "name='cn.elaina.codexbox.MainActivity'" in meta and "application-label:'Codex Box'" in meta,meta[:800]
assert "name='android.permission.CAMERA'" in meta
with zipfile.ZipFile(out) as apkfile:
    assert b'Lbox/mobile/Link;' in apkfile.read('classes.dex')
    assert b'Lbox/mobile/ScanActivity;' in apkfile.read('classes2.dex')
print(meta.splitlines()[0])
