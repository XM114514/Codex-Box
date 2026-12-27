"""Compile the Kotlin View layer with the host's existing Kotlin runtime."""
import hashlib
import io
import os
from pathlib import Path
import re
import shutil
import urllib.request
import zipfile


def hooks(smali, edit, escape):
    main = smali / 'MainActivity.smali'
    console = smali / 'ConsoleActivity.smali'

    def method(file, signature, name):
        data = file.read_text(encoding='utf8')
        start = '.method private final ' + signature + '\n'
        assert data.count(start) == 1, signature
        body = data.split(start)[1].split('.end method')[0]
        edit(file, [(start + body, start + '    .locals 0\n'
            '    invoke-static/range {p0 .. p0}, Lbox/mobile/Mobile;->' + name +
            '(Landroid/app/Activity;)V\n    return-void\n')])

    method(main, 'settings()V', 'settings')
    method(main, 'showAbout(Ljava/lang/String;)V', 'about')
    method(console, 'displayDialog()V', 'privacy')
    for line, extra in (
        ('invoke-static {p0, v0, v1, v0}, Lcn/elaina/codexbox/AccountsActivity;->refresh$default',
         'invoke-static {p0}, Lbox/mobile/Mobile;->spin(Landroid/app/Activity;)V'),
        ('invoke-virtual {p0, v0}, Lcn/elaina/codexbox/MainActivity;->setPal',
         'invoke-static {p0, v0}, Lbox/mobile/Mobile;->palette(Landroid/app/Activity;Ljava/lang/Object;)V')):
        edit(main, [(line, extra + '\n    ' + line)])
    home = main.read_text(encoding='utf8').split('.method private final home()V')[1].split('.end method')[0]
    footer = home.split(escape('＋  添加账号'))[1]
    assert footer.count('const/16 v20, 0x8') == 1
    edit(main, [(footer, footer.replace('const/16 v20, 0x8', 'const/16 v20, 0x12'))])
    accounts = smali / 'AccountsActivity.smali'
    toast = 'const-string p1, "' + escape('已在同步、刚更新或需要重新授权') + '"\n\n    invoke-virtual {p0, p1}, Lcn/elaina/codexbox/AccountsActivity;->toast(Ljava/lang/String;)V'
    edit(accounts, [(toast, 'nop')])
    for file in (console, smali / 'DesktopPane.smali', smali / 'HostAction.smali'):
        data = file.read_text(encoding='utf8')
        for source, dest in [('被控端防窥模式','隐私模式'),('防窥','隐私'),('手机端','控制端'),
                             ('横屏启动 · 虚拟鼠标与键盘','远程桌面、鼠标与键盘'),('WRRY','My PC')]:
            data = data.replace(escape(source), dest).replace(source, dest)
        file.write_text(data, encoding='utf8')
    def insert_after(path,signature,line,addition):
        text=path.read_text(encoding="utf8")
        body=text.split(signature+'\n')[1].split('.end method')[0]
        assert body.count(line)==1, (path,signature,line)
        edit(path,[(body,body.replace(line,line+'\n    '+addition))])
    insert_after(main,'.method private final content()V',
        'invoke-virtual {v3, v2}, Landroid/widget/ScrollView;->post(Ljava/lang/Runnable;)Z',
        'invoke-static/range {p0 .. p0}, Lbox/mobile/Bar;->attach(Landroid/app/Activity;)V')
    insert_after(smali/'GlassContent.smali','.method protected dispatchDraw(Landroid/graphics/Canvas;)V',
        'iget-object v2, v1, Lcn/elaina/codexbox/GlassContent;->source:Landroid/graphics/RenderNode;\n\n    invoke-virtual {v0, v2}, Landroid/graphics/Canvas;->drawRenderNode(Landroid/graphics/RenderNode;)V',
        'invoke-static {v1, v0, v2}, Lbox/mobile/Bar;->backdrop(Landroid/view/View;Landroid/graphics/Canvas;Ljava/lang/Object;)V')
    insert_after(console,'.method private final openDesktop()V',
        'iput-boolean v0, p0, Lcn/elaina/codexbox/ConsoleActivity;->landscape:Z',
        'invoke-static {}, Lbox/mobile/Link;->beginControl()V')
    insert_after(console,'.method private final closeDesktop()V',
        'iput-object v1, p0, Lcn/elaina/codexbox/ConsoleActivity;->desk:Lcn/elaina/codexbox/DesktopPane;',
        'invoke-static {}, Lbox/mobile/Link;->endControl()V')
    insert_after(console,'.method private final openDesktop()V',
        'invoke-virtual {v2, v3, v4}, Landroid/widget/FrameLayout;->addView(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V',
        'invoke-static {p0, v3}, Lbox/mobile/ClipboardSync;->start(Landroid/app/Activity;Landroid/view/View;)V')
    for file,request in [('AppServer','v0'),('DesktopPipe','v1')]:
        send='invoke-virtual {v2, '+request+', v3}, Lokhttp3/OkHttpClient;->newWebSocket(Lokhttp3/Request;Lokhttp3/WebSocketListener;)Lokhttp3/WebSocket;'
        edit(smali/(file+'.smali'),[(send,'invoke-static {v2}, Lbox/mobile/LocalRoute;->client(Ljava/lang/Object;)Ljava/lang/Object;\n    move-result-object v2\n    check-cast v2, Lokhttp3/OkHttpClient;\n    '+send)])
    insert_after(console,'.method private final setDeskImmersive(Z)V','.locals 2',
        'invoke-static {p0, p1}, Lbox/mobile/LocalRoute;->immersive(Landroid/app/Activity;Z)V')
    insert_after(main,'.method private static final render$lambda$3(Landroid/view/View;Landroid/view/WindowInsets;)Landroid/view/WindowInsets;','.locals 4',
        'invoke-static {p0, p1}, Lbox/mobile/LocalRoute;->desktopInsets(Landroid/view/View;Landroid/view/WindowInsets;)Z\n    move-result v0\n    if-eqz v0, :regular_insets\n    return-object p1\n    :regular_insets')
    edit(smali/'DesktopSurface.smali',[('const v12, -0xf2e8d7','const v12, -0x1000000')])
    pane = smali/'DesktopPane.smali'
    raw = pane.read_text(encoding='utf8')
    hook = ('iget-object p0, p0, Lcn/elaina/codexbox/DesktopPane;->typeText:Lkotlin/jvm/functions/Function0;\n\n'
            '    invoke-interface {p0}, Lkotlin/jvm/functions/Function0;->invoke()Ljava/lang/Object;')
    assert raw.count(hook)==2
    raw = raw.replace(hook,'invoke-static {p0}, Lbox/mobile/RemoteIme;->open(Landroid/view/View;)V')
    rail=raw.split('.method private static final _init_$lambda$49(')[1].split('.end method')[0]
    switch=('const-string v0, "shortcuts"\n\n'
            '    invoke-direct {p0, v0}, Lcn/elaina/codexbox/DesktopPane;->showPanel(Ljava/lang/String;)V')
    assert rail.count(switch)==1
    raw=raw.replace(rail,rail.replace(switch,
        'invoke-static {p0}, Lcn/elaina/codexbox/DesktopPane;->_init_$lambda$46(Lcn/elaina/codexbox/DesktopPane;)Lkotlin/Unit;'))
    pane.write_text(raw,encoding='utf8')
    insert_after(pane,'.method public final resume(Lcn/elaina/codexbox/AppServer;)V',
        '.locals 2','invoke-static/range {p0 .. p1}, Lbox/mobile/ClipboardSync;->resumed(Landroid/view/View;Ljava/lang/Object;)V')
    edit(console,[
        ('invoke-static {p1, p2, p3, p4}, Lcn/elaina/codexbox/ConsoleActivity;->doControl$submit(ZLcn/elaina/codexbox/ConsoleActivity;Lcn/elaina/codexbox/Computer;Lcn/elaina/codexbox/HostAction;)V',
         'invoke-static {p1, p2, p3, p4}, Lbox/mobile/Mobile;->shutdown(ZLandroid/app/Activity;Ljava/lang/Object;Ljava/lang/Object;)V'),
        (escape('确认关机'),'继续'),
    ])
    colors = smali / 'Colors.smali'
    colors.write_text(re.sub(r'\.field private final (blue|primary|ice|control|line|surface|card|text|second):I',
                             r'.field private \1:I', colors.read_text(encoding='utf8')), encoding='utf8')


def compile_ui(root, android, zxing, build, run):
    # Only two interpolators and their SAM interface. The View host has no Compose runtime.
    aar = [
        ('miuix', 'https://repo.maven.apache.org/maven2/top/yukonga/miuix/kmp/miuix-ui-android/0.9.5-rc06/miuix-ui-android-0.9.5-rc06.aar',
         'bcf3bcf26ed4dd8c6730b0463f08bbcb8cc67d2f950913e294edea65d9a5f2c4',
         ['top/yukonga/miuix/kmp/anim/' + t + 'Easing.class' for t in ('Decelerate','Accelerate')]),
        ('easing','https://dl.google.com/dl/android/maven2/androidx/compose/animation/animation-core-android/1.8.3/animation-core-android-1.8.3.aar',
         '24a964ca12d87a5e0cb15a084ec80a7da5588e49ed2a7195c4a640916bc08917',
         ['androidx/compose/animation/core/Easing.class'])]
    classes = build / 'java1160'
    if classes.exists():
        if classes.resolve().parent != build.resolve() or classes.is_symlink():
            raise ValueError('Unexpected class output path')
        shutil.rmtree(classes)
    classes.mkdir()
    for name, url, sha, wanted in aar:
        path = zxing.parent / (name + '.aar')
        if not path.exists():
            urllib.request.urlretrieve(url, path)
        if hashlib.sha256(path.read_bytes()).hexdigest() != sha:
            raise ValueError(name + ' checksum mismatch')
        with zipfile.ZipFile(path) as bundle, zipfile.ZipFile(io.BytesIO(bundle.read('classes.jar'))) as jar:
            for file in wanted:
                jar.extract(file, classes)
    jars = list(Path.home().glob('.gradle/wrapper/dists/gradle-9.2.1-bin/*/gradle-9.2.1/lib/kotlin-compiler-embeddable-2.2.20.jar'))
    lib = Path(os.environ.get('KOTLIN_COMPILER_LIB', str(jars[0].parent) if jars else ''))
    stdlib = lib / 'kotlin-stdlib-2.2.20.jar'
    if not stdlib.is_file():
        raise RuntimeError('Set KOTLIN_COMPILER_LIB to Gradle 9.2.1 lib/')
    cp = os.pathsep.join(map(str, [android, zxing, classes, stdlib]))
    java = sorted((root/'android').glob('*.java'))
    run('java','-cp',lib/'*','org.jetbrains.kotlin.cli.jvm.K2JVMCompiler',
        '-no-stdlib','-no-reflect','-language-version','2.0','-api-version','2.0','-jvm-target','1.8',
        '-classpath',cp,'-d',classes,*sorted((root/'android').glob('*.kt')),*java)
    run('javac','--release','8','-encoding','UTF-8','-classpath',cp,'-d',classes,*java)
    return classes
