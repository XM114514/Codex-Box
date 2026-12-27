"""Exercise the packaged offline reader with synthetic records, without accessing a user account."""
from pathlib import Path
from urllib.parse import urlparse,parse_qs
import shutil,subprocess
video=b""
if shutil.which("ffmpeg"):
    video=subprocess.check_output(["ffmpeg","-v","error","-f","lavfi","-i","color=c=navy:s=160x120:r=12:d=2","-an","-c:v","libvpx","-f","webm","pipe:1"])
from playwright.sync_api import sync_playwright
root=Path('.work/android/base/assets/reader')
out=Path('output/playwright')
out.mkdir(parents=True,exist_ok=True)
state={"rev":0}
def serve(route):
    u=urlparse(route.request.url)
    assert u.netloc=='reader.invalid'
    if u.path=='/api':
        args=parse_qs(u.query)
        op=args['op'][0]
        if op=='list':
            data=dict(chat=True,items=[dict(title='远控与隐私屏保',id='A2',project='Codex Box',time=1798251010000),dict(title='整理镜头与材质',project='Blender',id='B2',time=1798235010000)])
        elif op=='chat':
            data=dict(items=[dict(title='周末旅行清单',id='A',cloud=True,project='ChatGPT',time=1798244010000)])
        elif op=='check':
            data=({},dict(rewind=4),dict(removed=True))[state['rev']]
        elif state['rev']==1:
            data=dict(live=True,items=[dict(turn='a',key=4,ordinal=4,kind='agentMessage',text='完成回复')],next=5,more=False)
        elif args['offset'][0]=='0':
            data=dict(live=True,items=[dict(turn='a',key=1,kind='userMessage',settings=dict(model='Astra',effort='high'),duration=84000,text='帮我核对远控连接和音频传输。'),dict(turn='a',key=2,kind='commandExecution',label='cargo test --release',text='Tests passed',exit=0),dict(turn='a',key=3,kind='fileChange',changes=[dict(path='src/audio.rs',diff='+sample\n-a')])],next=4,more=True)
        else:
            data=dict(live=True,items=[dict(turn='a',key=4,kind='agentMessage',text='### 连接测试\n\n|项目|状态|\n|---|---|\n|音频|正常|\n\n采样率 $f_s=48000$ Hz。\n\n```mermaid\nflowchart LR\nA[电脑] --> B[手机]\n```\n\n<img src=x onerror=alert(1)>',media=[dict(mime='image/png',size=38000,id='pic'),dict(mime='video/webm',size=len(video),id='clip')])],next=5,more=False)
        route.fulfill(json=data)
    elif u.path=='/media/clip':
        header=route.request.headers.get("range","bytes=0-")
        left,right=header.split("=")[1].split("-")
        start=int(left or 0);end=min(int(right or len(video)-1),len(video)-1)
        route.fulfill(body=video[start:end+1],status=206,content_type="video/webm",headers={
            "accept-ranges":"bytes","content-range":f"bytes {start}-{end}/{len(video)}"})
    elif u.path=='/media/pic': route.fulfill(path='icons/icon.png',content_type='image/png')
    else:
        file=root/u.path[1:]
        if not file.is_file():route.abort()
        else:route.fulfill(path=file,content_type='text/javascript' if file.suffix=='.js' else None)
with sync_playwright() as p:
    b=p.chromium.launch(channel='msedge',headless=True)
    page=b.new_page(viewport={'width':393,'height':852})
    errors=[]
    page.on('pageerror',lambda e:errors.append(str(e)))
    page.route('**/*',serve)
    page.goto('https://reader.invalid/index.html?dark=false&host=Desktop')
    page.locator('.row').nth(2).wait_for(timeout=8000)
    assert page.locator('#tabs,#home,#grid,#chat').count()==0
    page.screenshot(path=out/'conversations.png')
    page.locator("nav button[data-filter=local]").click()
    page.locator("#find").click()
    assert page.locator('.row').count()==2
    page.locator('#search').fill('屏保')
    assert page.locator('.row').count()==1
    page.locator('.row').first.click()
    page.locator('.diagram svg').first.wait_for(timeout=15000)
    assert page.locator('.katex').count() and page.locator('table').count()==1
    assert page.locator('article img').count()==0
    page.screenshot(path=out/'thread.png')
    page.locator('.changes').click()
    assert '+sample' in page.locator('#menu').inner_text()
    page.locator('#menu .done').click()
    page.locator('.media').first.click()
    page.locator("#viewer img").wait_for()
    assert page.locator("#viewer img").evaluate("el=>el.decode().then(()=>el.naturalWidth>0)")
    assert page.locator('#download').get_attribute('href')=='/save/pic'
    page.locator('#dismiss').click()
    if video:
        page.locator('.media').last.click()
        page.locator('#viewer video').wait_for()
        assert page.locator('#viewer video').evaluate("""async el=>{
            await el.play();el.pause()
            return new Promise(ok=>{el.onseeked=()=>ok(el.currentTime>=0.45);el.currentTime=0.5;setTimeout(()=>ok(false),6000)})
        }""")
        assert page.locator('#download').get_attribute('href')=='/save/clip'
        print('Video playback, seek and save targets OK')
        page.locator('#dismiss').click()
    state['rev']=1
    page.get_by_text('完成回复',exact=True).first.wait_for(timeout=10000)
    assert page.locator('article.agent').count()==1 and not page.locator('table').count()
    state['rev']=2
    page.locator('#inbox').wait_for(timeout=10000)
    assert page.locator('#history').inner_text()==''
    print('Updated same item in place and closed a deleted thread')
    state['rev']=0
    page.evaluate("""()=>{
        const pair=new MessageChannel()
        let value={models:[{id:'alpha',name:'Alpha',default:true,levels:['low']},
                           {id:'beta',name:'Beta',levels:['low','high']}],running:false}
        pair.port2.onmessage=e=>{
            let m=JSON.parse(e.data)
            if(m.op==='send'){
                window.sent=m
                if(m.id==='C2'&&!m.originalRoute){
                    value={...value,nonce:m.nonce,requested:m.id,differentRoute:true,error:'本会话的原模型渠道与当前渠道不同'}
                }else value={...value,error:null,differentRoute:false,nonce:m.nonce,id:'C2',running:true,stage:'agentMessage',draft:'正在整理'}
            }
            if(m.op==='stop'){
                window.stopped=m
                value={...value,nonce:m.nonce,running:false,stage:'interrupted'}
            }
            pair.port2.postMessage(JSON.stringify({serial:m.serial,value}))
        }
        window.postMessage('codex-control','*',[pair.port1])
    }""")
    page.locator('#create').click()
    page.locator('#intelligence:enabled').wait_for(timeout=6000)
    page.locator('#intelligence').click()
    page.locator('#menu button').filter(has_text="模型").click()
    page.locator('#menu button').filter(has_text="Beta").click()
    page.locator('#intelligence').click()
    page.wait_for_timeout(240)
    page.screenshot(path=out/'intelligence.png')
    page.locator('#menu button').filter(has_text='高').click()
    assert page.locator('#policy').input_value()=='read-only'
    page.locator('#permissions').click()
    page.locator('#menu button').filter(has_text='项目内编辑').click()
    page.locator('#rootLabel').click()
    page.locator('.projects button').filter(has_text='Blender').click()
    page.wait_for_timeout(240)
    page.screenshot(path=out/'environment.png')
    page.locator('#menu .done').click()
    page.locator('#input').fill('检查项目中的动画时长。')
    page.locator('#send:enabled').wait_for()
    page.wait_for_timeout(240)
    page.screenshot(path=out/'compose.png')
    assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
    page.locator('#send').click()
    page.wait_for_timeout(420)
    assert page.evaluate("!!window.sent"), (page.locator('body').inner_text()[-200:],errors)
    page.get_by_text('正在整理',exact=True).wait_for(timeout=5000)
    assert page.evaluate("window.sent?.model==='beta' && window.sent?.project==='B2' && window.sent?.permission==='workspace-write' && window.sent?.effort==='high' && window.sent?.id===''")
    assert page.locator('#model').input_value()=='beta'
    assert page.locator('#policy').input_value()=='workspace-write'
    assert page.locator('#effort').input_value()=='high'
    page.get_by_label('停止生成').click()
    page.get_by_text('已停止',exact=True).wait_for(timeout=5000)
    assert page.evaluate("window.stopped?.id==='C2'")
    page.locator('#input').fill('确认原渠道')
    page.locator('#send').click()
    page.get_by_text('本会话的原模型渠道与当前渠道不同',exact=True).wait_for(timeout=5000)
    page.locator('#send').click()
    page.locator('#menu button').filter(has_text='使用原渠道发送').click()
    page.get_by_text('正在整理',exact=True).wait_for(timeout=5000)
    assert page.evaluate("window.sent.originalRoute===true")
    page.locator('#back').click()
    page.locator('#search').fill('')
    page.locator('nav button[data-filter=cloud]').click()
    page.locator('.row').first.click()
    assert page.locator('#compose').is_hidden()
    print('Typed channel, project, permission, model, effort, send, stream, stop and read-only cloud OK')
    page.goto('https://reader.invalid/index.html?dark=true&host=Desktop')
    page.locator('.row').nth(2).wait_for(timeout=8000)
    page.set_viewport_size({'width':342,'height':723})
    page.screenshot(path=out/'conversations-dark.png')
    assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
    page.locator('#pick').click()
    page.locator('#menu .cancel').click()
    assert page.locator('#menu').is_hidden()
    assert not errors,errors
    print("reader OK: 3 rows, filters, pagination, math, diagrams, table, image, sanitization")
    b.close()
