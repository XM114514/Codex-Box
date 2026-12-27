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
dist=root/'release'/'0.10.0'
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
    ('<application ', '<uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES"/><uses-permission android:name="android.permission.CAMERA"/>\n    <uses-feature android:name="android.hardware.camera" android:required="false"/>\n    <uses-feature android:name="android.hardware.camera.autofocus" android:required="false"/>\n    <application '),
    ('</application>','<provider android:name="box.mobile.PackageFile" android:authorities="cn.elaina.codexbox.update" android:exported="false" android:grantUriPermissions="true"/><activity android:name="box.mobile.ScanActivity" android:screenOrientation="portrait" android:exported="false"/>\n    </application>')])
edit(work/'apktool.yml',[('versionCode: 11','versionCode: 27'),('versionName: 1.6.4','versionName: 1.18.0')])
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
# The old client only knew PC versions that restore the monitor on disconnect.
edit(smali/'HostAction.smali',[
    ('const-string v0, "restoreOnDisconnect"', """const-string v0, "retained"
    invoke-virtual {p1, v0}, Lorg/json/JSONObject;->optBoolean(Ljava/lang/String;)Z
    move-result v0
    if-nez v0, :cond_1
    const-string v0, "restoreOnDisconnect" """.rstrip())])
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
    edit(smali/name,[('"1.6.4"','"1.18.0"')])
edit(smali/'ConsoleActivity.smali',[
    before('invoke-virtual {v0}, Lcn/elaina/codexbox/AppServer;->resume()V',
        'invoke-static {p0, v0}, Lbox/mobile/Link;->start(Landroid/app/Activity;Ljava/lang/Object;)V'),
    before('.line 1432\n    :goto_13',''),
    (':goto_13\n    iget-object v0, v10, Lcn/elaina/codexbox/ConsoleActivity;->redrawManager',':goto_13\n    invoke-static/range {p0 .. p1}, Lbox/mobile/Options;->remote(Landroid/widget/LinearLayout;Landroid/app/Activity;)V\n\n    iget-object v0, v10, Lcn/elaina/codexbox/ConsoleActivity;->redrawManager'),
    before('invoke-virtual {v0}, Lcn/elaina/codexbox/AppServer;->disconnect()V','invoke-static {}, Lbox/mobile/Link;->disconnect()V')])
edit(smali/'MainActivity.smali',[
    before('.line 369\n    new-instance v15, Lcn/elaina/codexbox/MainActivity$$ExternalSyntheticLambda46;',
        'move-object/from16 v0, p1\n    iget-boolean v1, v9, Lcn/elaina/codexbox/MainActivity;->demo:Z\n    invoke-static {v9, v8, v0, v1}, Lbox/mobile/Options;->reset(Landroid/app/Activity;Landroid/widget/LinearLayout;Ljava/lang/Object;Z)V')])
# Keep the original developer-mode exit, remove the scanner entry in both locations.
main=smali/'MainActivity.smali'
# The original session-capability flag does not measure process presence.
edit(smali/'ConsoleActivity.smali', [
    ('const-string v0, "'+escape("未启动")+'"','invoke-static {}, Lbox/mobile/Link;->currentStatus()Ljava/lang/String;\n\n    move-result-object v0')])
edit(main,[
    (escape('剩余额度'),"重置预测"),
    before('.line 209\n    sget-object p0, Lkotlin/Unit;->INSTANCE:Lkotlin/Unit;',
           'invoke-static {p0, p1}, Lbox/mobile/Forecast;->bind(Landroid/app/Activity;Landroid/widget/TextView;)V'),
    before('.line 224\n    move-object v12, v1',
           'invoke-static {v8, v1, v9}, Lbox/mobile/Avatar;->bind(Landroid/app/Activity;Landroid/widget/TextView;Ljava/lang/Object;)V')])
edit(smali/'Importer.smali',[
    before('return-object v1\n.end method\n\n.method public final expiry$main',
           'invoke-static {v1}, Lbox/mobile/Avatar;->remember(Lorg/json/JSONObject;)V')])
# Preserve the grant ID on the exact parsed object, including duplicate timestamps.
edit(smali/'Coupon.smali',[before('.field private final description:Ljava/lang/String;', '.field public boxCredit:Ljava/lang/String;')])
edit(smali/'ResetList$Companion.smali',[
    ('const/16 v12, 0x258\n\n    invoke-static {v7, v12}', 'const/16 v14, 0x258\n\n    invoke-static {v7, v14}'),
    before('invoke-interface {v13, v7}, Ljava/util/Collection;->add(Ljava/lang/Object;)Z',
           'invoke-static {v12}, Lbox/mobile/Redeem;->creditId(Lorg/json/JSONObject;)Ljava/lang/String;\n    move-result-object v12\n    iput-object v12, v7, Lcn/elaina/codexbox/Coupon;->boxCredit:Ljava/lang/String;')])
edit(smali/'MainActivity$coupons$tick$1.smali',[
    before('.line 406\n    move-object v9, v11',
           'iget-object v6, v0, Lcn/elaina/codexbox/MainActivity$coupons$tick$1;->$c:Lcn/elaina/codexbox/Card;\n    invoke-static {v3, v4, v6, v7}, Lbox/mobile/Redeem;->choice(Landroid/app/Activity;Landroid/widget/LinearLayout;Ljava/lang/Object;Ljava/lang/Object;)V')])
data=main.read_text(encoding='utf-8')
dev=data.split('.method private final developerTools()V')[1].split('.end method')[0]
short=dev[:dev.index('    new-instance v2,')] + dev[dev.index('    .line 577'):]
short=short.replace('const/4 v1, 0x2','const/4 v1, 0x1').replace('const/4 v3, 0x1','const/4 v3, 0x0')
short=re.sub(r'const-string v2, ".*WOL.*"', 'const-string v2, "调试选项"',short)
assert escape("扫描局域网电脑") not in short
edit(main,[(dev,short)])
edit(smali/'ConsoleActivity.smali',[
    ('.line 775\n    invoke-virtual/range {p0 .. p0}, Lcn/elaina/codexbox/ConsoleActivity;->getDeveloperMode()Z\n\n    move-result v0', '.line 775\n    const/4 v0, 0x0'),
    (escape('电脑端的 Codex 尚未启动'),'请先连接电脑'),
    ('.method private final openManager()V\n    .locals 18',
     """.method private final openManager()V
    .locals 18
    invoke-static/range {p0 .. p0}, Lbox/mobile/Options;->manager(Landroid/app/Activity;)Z
    move-result v0
    if-eqz v0, :box_legacy_manager
    return-void
    :box_legacy_manager""")])
edit(smali/'ConsoleActivity.smali',[
    (escape('只更改电脑端的显示，手机可继续操作。离线时由电脑恢复显示，未确认前请留意实体屏幕。'),
     '请先进入电脑控制。关闭显示器需要支持 DDC/CI 的单台外接屏。退出控制自动恢复，也可在电脑按 Ctrl + Alt + F11。'),
    (escape('显示器已关闭'),'已发送显示器待机指令'),
    ('iput-object p1, p0, Lcn/elaina/codexbox/ConsoleActivity;->panelMode:Ljava/lang/String;\n\n    :cond_0\n    if-nez p3, :cond_1',
     'iput-object p1, p0, Lcn/elaina/codexbox/ConsoleActivity;->panelMode:Ljava/lang/String;\n    invoke-static {p0, p1}, Lbox/mobile/Link;->watchDisplay(Landroid/app/Activity;Ljava/lang/String;)V\n\n    :cond_0\n    if-nez p3, :cond_1')])
edit(smali/'DesktopPane.smali',[
    (escape('手机画面继续显示。电脑需支持断线恢复，未确认前请留意实体屏幕。'),
     '关闭显示器通过 DDC/CI 让单台外接屏待机。隐私屏保显示蓝黑色品牌画面。退出控制或断线会恢复显示。电脑上可按 Ctrl + Alt + F11 恢复。'),
    before('iget-object v0, v10, Lcn/elaina/codexbox/DesktopPane;->drawer:Landroid/widget/ScrollView;\n\n    check-cast v15, Landroid/view/View;',
        'iget-object v0, v10, Lcn/elaina/codexbox/DesktopPane;->panel:Ljava/lang/String;\n    invoke-static {v15, v10, v0}, Lbox/mobile/Options;->controls(Landroid/view/View;Ljava/lang/Object;Ljava/lang/String;)V')])
# Retry delays remain internal to the existing exponential backoff scheduler.
server=smali/'AppServer.smali'
old=server.read_text(encoding='utf-8').split('.method private final failed(Ljava/lang/String;Z)V')[1].split('.end method')[0]
pos=old.rindex('iput-object p1, p0, Lcn/elaina/codexbox/AppServer;->state:')
edit(server,[(old,old[:pos]+'const-string p1, "等待电脑上线"\n    '+old[pos:])])
edit(smali/'AppServer.smali',[
    before('.line 159\n    :cond_1\n    iget v1, p0, Lcn/elaina/codexbox/AppServer;->epoch:I',''),
    (':cond_1\n    iget v1, p0, Lcn/elaina/codexbox/AppServer;->epoch:I',''':cond_1
    invoke-static {}, Lbox/mobile/Link;->token()Ljava/lang/String;
    move-result-object v1
    invoke-virtual {v1}, Ljava/lang/String;->isEmpty()Z
    move-result v2
    if-nez v2, :box_ready
    const-string v2, "Bearer "
    invoke-virtual {v2, v1}, Ljava/lang/String;->concat(Ljava/lang/String;)Ljava/lang/String;
    move-result-object v1
    invoke-virtual {v0}, Lokhttp3/Request;->newBuilder()Lokhttp3/Request$Builder;
    move-result-object v0
    const-string v2, "Authorization"
    invoke-virtual {v0, v2, v1}, Lokhttp3/Request$Builder;->header(Ljava/lang/String;Ljava/lang/String;)Lokhttp3/Request$Builder;
    move-result-object v0
    invoke-virtual {v0}, Lokhttp3/Request$Builder;->build()Lokhttp3/Request;
    move-result-object v0
    iput-object v0, p0, Lcn/elaina/codexbox/AppServer;->request:Lokhttp3/Request;
    :box_ready
    iget v1, p0, Lcn/elaina/codexbox/AppServer;->epoch:I''')])
edit(smali/'DesktopPipe$start$1.smali',[
    ('const/16 v1, 0x780','invoke-static {}, Lbox/mobile/Options;->width()I\n    move-result v1'),
    ('const/16 v1, 0x1e\n\n    invoke-static {v1}, Ljava/lang/Integer;->valueOf(I)Ljava/lang/Integer;','invoke-static {}, Lbox/mobile/Options;->fps()I\n    move-result v1\n\n    invoke-static {v1}, Ljava/lang/Integer;->valueOf(I)Ljava/lang/Integer;'),
    ('const-string v2, "client"','const-string v2, "server"')])
edit(smali/'DesktopPane.smali',[('const-wide/32 v6, 0x400000','const-wide/32 v6, 0x800000')])
edit(smali/'DesktopSurface.smali',[('if-eqz v17, :cond_d\n\n    .line 703','goto :cond_d\n\n    .line 703')])
# Both the picker and the persisted preference use the same allow-list.
for path,regs in [(main,"v1, v2, v3, v4"),(smali/"Vault.smali","v8, v9, v10, v11")]:
    edit(path,[("filled-new-array {"+regs+"}, [Ljava/lang/Integer;",
                "invoke-static {}, Lbox/mobile/Remote;->intervals()[Ljava/lang/Integer;")])
edit(main,[
    before("if-eqz v5, :cond_e\n\n    .line 355",
           """if-eqz v5, :box_meter
    invoke-virtual {v5}, Lcn/elaina/codexbox/Window;->getUsed()Ljava/lang/Double;
    move-result-object v0
    invoke-static {v0}, Lbox/mobile/Remote;->full(Ljava/lang/Double;)Z
    move-result v0
    if-eqz v0, :box_meter
    const-string v0, ""
    move-object/from16 v1, p7
    invoke-virtual {v2, v1, v0}, Lcn/elaina/codexbox/MainActivity;->refreshText(Landroid/widget/TextView;Ljava/lang/String;)V
    goto :goto_9
    :box_meter""")])
edit(smali/'ConsoleActivity.smali',[
    ('.method private final doControl(Lcn/elaina/codexbox/HostAction;)V\n    .locals 17',
     """.method private final doControl(Lcn/elaina/codexbox/HostAction;)V
    .locals 17
    invoke-static/range {p0 .. p1}, Lbox/mobile/Remote;->control(Landroid/app/Activity;Ljava/lang/Object;)Z
    move-result v0
    if-eqz v0, :box_original
    return-void
    :box_original"""),
    (escape("状态未确认"),"等待电脑状态")])
import mobile_build
mobile_build.hooks(smali, edit, escape)
run("node","android/pack.mjs",work/"assets"/"reader")
(work/'assets'/'THIRD-PARTY.txt').write_bytes((root/'THIRD-PARTY.txt').read_bytes())
classes=mobile_build.compile_ui(root,android,zxing,build,run)
dex=build/'dex1180'
dex.mkdir(exist_ok=True)
run('java','-cp',tools/'lib/d8.jar','com.android.tools.r8.D8','--min-api','26','--lib',android,'--output',dex,zxing,*sorted(classes.rglob('*.class')))
tool('b',work,'-o',build/'unsigned.apk')
with zipfile.ZipFile(build/'unsigned.apk','a') as z:z.write(dex/'classes.dex','classes2.dex')
run(tools/'zipalign.exe','-f','-p','4',build/'unsigned.apk',build/'aligned.apk')
key=build/'alpha.jks'
pw=build/'local-password'
if not key.exists():
    pw.write_text(secrets.token_hex(32))
    run('keytool','-genkeypair','-keyalg','RSA','-keysize',3072,'-alias','alpha','-keystore',key,'-storepass:file',pw,'-dname','CN=Codex Box local alpha','-validity',3650)
out=dist/'CodexBox-1.18.0.apk'
sign=['java','-jar',tools/'lib/apksigner.jar']
run(*sign,'sign','--v4-signing-enabled','false','--ks',key,'--ks-pass','file:'+str(pw),'--out',out,build/'aligned.apk')
run(*sign,'verify','--verbose',out)
meta=subprocess.check_output([str(tools/'aapt.exe'),'dump','badging',str(out)]).decode('utf-8','replace')
assert "name='cn.elaina.codexbox' versionCode='27' versionName='1.18.0'" in meta and "name='cn.elaina.codexbox.MainActivity'" in meta and "application-label:'Codex Box'" in meta,meta[:800]
assert "name='android.permission.CAMERA'" in meta
with zipfile.ZipFile(out) as apkfile:
    assert b'Lbox/mobile/Link;' in apkfile.read('classes.dex')
    assert b'Lbox/mobile/Remote;' in apkfile.read('classes.dex')
    for file in ['index.html','reader.js','reader.css']:assert apkfile.getinfo('assets/reader/'+file).file_size>0
    for file in ['index.html','console.js']:assert apkfile.getinfo('assets/console/'+file).file_size>0
    extension=apkfile.read('classes2.dex')
    assert b'Lbox/mobile/ConsoleView;' in extension and b'CodexBox/console/v2' in extension
    for hook in [b'Lbox/mobile/Bar;',b'Lbox/mobile/ClipboardSync;',b'Lbox/mobile/Mobile;']:
        assert hook in extension and hook in apkfile.read('classes.dex'),hook
    assert b'Landroid/app/AlertDialog;' not in extension
    assert b'Lbox/mobile/Mobile;' in extension and b'DecelerateEasing;' in extension
    assert b'Lbox/mobile/RemoteIme;' in extension and b'Lbox/mobile/RemoteIme;' in apkfile.read('classes.dex')
    assert b'codex-control' in extension and b'box/agent' in extension
    assert b'github_pat_' not in extension and b'Lbox/mobile/Mobile;' in apkfile.read('classes.dex')
    for part in [b'Lbox/mobile/ScanActivity;',b'Lbox/mobile/Sheet;',b'Lbox/mobile/DeviceCard;',b'pauseBox',b'box/unpair',b'CBW1',b'Lbox/mobile/Forecast;',b'Lbox/mobile/Avatar;',b'Lbox/mobile/Portraits;',b'https://chatgpt.com/backend-api/me',b'boxCredit',b'initialHomeSummary',b'box/display']:
        assert part in extension,part
print(meta.splitlines()[0])
