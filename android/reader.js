import {marked} from 'marked'
import DOMPurify from 'dompurify'
import renderMath from 'katex/contrib/auto-render'
import 'katex/dist/katex.min.css'
import './reader.css'
import {$,el,icon,button,host,title,item,menu,closeMenu,menuBack,paintComposer,environment} from './remote-ui.js'
const dark=new URLSearchParams(location.search).get('dark')==='true'
document.documentElement.classList.toggle('dark',dark)
let seq=0,filter='all',rows=[],opened=null,lastSettings={},turn='',seen=new Set(),latest=0,diagram=0,interval
function when(ms,long=false){
 if(!ms)return ''
 const d=new Date(ms)
 return (long||d.toDateString()!==new Date().toDateString()?d.toLocaleDateString('zh-CN')+' ':'')+d.toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit',hour12:false})
}
function duration(ms){
 const s=Math.round(ms/1000)
 return (s>=3600?Math.floor(s/3600)+' 小时 ':'')+(s>=60?Math.floor(s/60)%60+' 分 ':'')+(s%60)+' 秒'
}
async function api(op,id='',offset=0){
 const r=await fetch('/api?'+new URLSearchParams({op,id,offset}),{cache:'no-store'})
 if(!r.ok)throw Error('连接已中断')
 const d=await r.json()
 if(d.error)throw Error(d.error)
 return d
}
const collapsed=new Set()
const truncate=(t,n=60)=>t.length>n?t.slice(0,n)+'…':t
function draw(){
 const q=$('search').value.trim().toLowerCase(),project=$('projects').value
 const matching=rows.filter(r=>(filter==='archive'?r.archived:!r.archived&&(filter==='all'||!!r.cloud===(filter==='cloud')))&&(!project||project===r.project)&&[r.title,r.project].join(' ').toLowerCase().includes(q))
 const list=$('list');list.replaceChildren()
 const groups=new Map(),recent=[],pinned=[]
 for(const r of matching.sort((a,b)=>b.time-a.time)){
  if(r.pin){pinned.push(r);continue}
  if(r.cloud||!r.project||r.inProject===false){recent.push(r);continue}
  if(!groups.has(r.project))groups.set(r.project,[])
  groups.get(r.project).push(r)
 }
 function thread(r){
  const b=button(r.title||'未命名对话',r.cloud?'cloud':null,()=>openThread(r),'row')
  b.title=[r.project,when(r.time,true)].filter(Boolean).join(' · ')
  return b
 }
 if(pinned.length)list.append(el('h2','置顶'),...pinned.map(thread))
 if(groups.size)list.append(el('h2','项目'))
 for(const [name,entries] of groups){
  const head=el('div',null,'folder'),body=el('div',null,'nested')
  const toggle=button(name,'folder',()=>{if(collapsed.has(name))collapsed.delete(name);else collapsed.add(name);paint()})
  toggle.append(icon('expand'))
  const create=el('button');create.append(icon('edit'));create.setAttribute('aria-label','在 '+name+' 新建')
  create.onclick=()=>fresh(name)
  function paint(){
   body.hidden=collapsed.has(name)&&!q
   toggle.setAttribute('aria-expanded',String(!body.hidden))
  }
  if(filter==='archive')create.hidden=true
  head.append(toggle,create);body.append(...entries.map(thread));paint()
  list.append(head,body)
 }
 if(recent.length)list.append(el('h2',filter==='archive'?'已归档':'最近'),...recent.map(thread))
 if(!matching.length)list.append(el('p','没有符合条件的对话','meta'))
}
async function load(){
 detachComposer();const serial=++seq;clearTimeout(interval);rows=[];opened=null
 title(null);closeMenu();scrollTo(0,0);$('detail').hidden=true;$('inbox').hidden=false;$('history').replaceChildren()
 $('notice').textContent='正在同步电脑…';$('list').replaceChildren()
 const project=$('projects').value
 let chat=false
 try{
 for(const op of ['list','chat']){
   if(op==='chat'&&!chat)break
   let off=0
   do{
     const data=await api(op,'',off)
     if(serial!==seq)return
     if(op==='list')chat=data.chat
     for(const r of data.items)if(!rows.some(x=>!!x.cloud===!!r.cloud&&x.id===r.id))rows.push(r)
     $('projects').replaceChildren(new Option('全部项目',''))
     for(const p of new Set(rows.map(x=>x.project).filter(Boolean)))$('projects').add(new Option(p,p))
     $('projects').value=project
     draw()
     $('notice').textContent=op==='list'&&chat?'正在读取当前账号的 Chat…':''
     if(!data.more||data.next<=off)break
     off=data.next
   }while(serial===seq)
 }
 if(serial===seq)interval=setTimeout(async function refreshList(){
   if(serial!==seq)return
   try{
    if(!document.hidden){
     const fresh=new Map()
     let off=0
     do{
      const page=await api('list','',off)
      if(serial!==seq)return
      for(const r of page.items)fresh.set(r.id,r)
      if(!page.more||page.next<=off)break
      off=page.next
     }while(true)
     rows=[...fresh.values(),...rows.filter(r=>r.cloud)]
     const project=$('projects').value
     $('projects').replaceChildren(new Option('全部项目',''))
     for(const p of new Set(rows.map(x=>x.project).filter(Boolean)))$('projects').add(new Option(p,p))
     $('projects').value=project
     draw()
    }
   }catch(e){if(serial===seq)$('notice').textContent=e.message}
   if(serial===seq)interval=setTimeout(refreshList,10000)
 },10000)
 if(serial===seq)$('notice').textContent=chat?'':'当前仅显示本机 Codex 对话'
 }catch(e){if(serial===seq)$('notice').textContent=e.message}
}
const safeHref=s=>{try{return new URL(s).protocol==='https:'}catch{return false}}
let mermaid
async function chart(node){
 try{
  const source=node.textContent
  if(source.length>50000||/%%\s*\{|^\s*---|(?:^|\n)\s*click\s/i.test(source))return
  if(!mermaid){
   mermaid=(await import('mermaid')).default
   mermaid.initialize({startOnLoad:false,securityLevel:'strict',htmlLabels:false,theme:dark?'dark':'default',suppressErrorRendering:true})
  }
  const {svg}=await mermaid.render('plot'+(++diagram),source)
  const box=el('div',null,'diagram')
  box.innerHTML=DOMPurify.sanitize(svg,{USE_PROFILES:{svg:true,svgFilters:true},FORBID_TAGS:['foreignObject','a','image','script']})
  node.parentNode.replaceWith(box)
 }catch{}
}
const lazy=new IntersectionObserver(entries=>{for(const e of entries)if(e.isIntersecting){lazy.unobserve(e.target);chart(e.target)}},{rootMargin:'200px'})
function markdown(e,source){
 // Preserve TeX delimiters and avoid Markdown interpreting operators as emphasis.
 const math=[]
 const raw=source.replace(/```[\s\S]*?```|`[^`\n]*`|\$\$[\s\S]+?\$\$|\\\[[\s\S]+?\\\]|\\\(.+?\\\)|\$[^\s$][^$\n]*?\$/g,m=>m.startsWith('`')?m:'\uE000'+(math.push(m)-1)+'\uE001')
 e.innerHTML=DOMPurify.sanitize(marked.parse(raw,{breaks:true}),{ALLOWED_TAGS:'p div span strong em del s sup sub hr br blockquote ul ol li table thead tbody tr th td h1 h2 h3 h4 h5 h6 pre code a details summary'.split(' '),ALLOWED_ATTR:['href','class','start'],ALLOW_DATA_ATTR:false})
 for(const a of e.querySelectorAll('a'))if(!safeHref(a.getAttribute('href')))a.removeAttribute('href')
 if(math.length){
  const walker=document.createTreeWalker(e,NodeFilter.SHOW_TEXT)
  while(walker.nextNode())walker.currentNode.textContent=walker.currentNode.textContent.replace(/\uE000(\d+)\uE001/g,(_,n)=>math[n]||'')
  renderMath(e,{trust:false,throwOnError:false,maxSize:12,maxExpand:500,delimiters:[
   {left:'$$',right:'$$',display:true},{left:'\\[',right:'\\]',display:true},{left:'\\(',right:'\\)',display:false},{left:'$',right:'$',display:false}]})
 }
 for(const c of e.querySelectorAll('pre code.language-mermaid'))lazy.observe(c)
}
async function view(m){
 const serial=seq
 if(m.cloud){
  try{m=await api('file',m.id)}
  catch{$('state').textContent='当前账号无法访问此云端附件';$('state').scrollIntoView();return}
  if(seq!==serial)return
 }
 const shell=$('viewer'),area=shell.querySelector('section')
 const video=m.mime.startsWith('video/'),media=el(video?'video':'img')
 media.onerror=()=>area.replaceChildren(el('p','无法读取或设备不支持此格式，可尝试保存'))
 if(video){media.controls=true;media.playsInline=true;media.autoplay=true}
 media.src='/media/'+m.id
 $('fileSize').textContent=m.mime+'  ·  '+(m.size/1048576).toFixed(2)+' MB'
 area.replaceChildren(media);$('download').href='/save/'+m.id;shell.hidden=false
}
function tool(label,body){
 const d=el('details',null,'tool')
 d.append(el('summary',label));if(body)d.append(el('pre',body));return d
}
function append(v){
 const id=v.turn+'|'+(v.key||v.ordinal||'')
 if(v.key&&seen.has(id))return
 if(v.key)seen.add(id)
 const root=$('history')
 if(v.turn&&v.turn!==turn){
  turn=v.turn
  const changes=[]
  for(const [k,name] of [['model','模型'],['effort','推理强度'],['mode','模式']]){
   const val=v.settings?.[k]
   if(val&&lastSettings[k]!==val){
    const translate=x=>({high:'高',xhigh:'极高',low:'低',medium:'中',default:'默认',plan:'规划'})[x]||x
    changes.push(name+' '+(lastSettings[k]?translate(lastSettings[k])+' → ':'')+translate(val));lastSettings[k]=val
   }
  }
  if(changes.length)root.append(el('div',changes.join(' · '),'meta'))
  if(v.duration||v.status==='inProgress')root.append(el('div',v.duration?'用时 '+duration(v.duration):'正在处理','meta'))
 }
 let e
 const labels={contextCompaction:'上下文已自动压缩',imageView:'查看图片',imageGeneration:'生成图片',mcpToolCall:'工具',webSearch:'搜索网页',commandExecution:'运行命令',fileChange:'编辑文件',subAgentActivity:'子任务',collabAgentToolCall:'协作',sleep:'等待'}
 if(['userMessage','agentMessage','plan'].includes(v.kind)){
  e=el('article',null,v.kind==='userMessage'?'user':'agent')
  if(v.text)markdown(e,v.text)
  if(v.questions)e.append(tool('交互记录',JSON.stringify(v.questions,null,2)))
  if(v.time)e.append(el('time',when(v.time)))
  if(v.kind==='agentMessage'&&v.text){
   const copy=el('button',null,'copy')
   copy.setAttribute('aria-label','复制回复');copy.append(icon('copy'))
   copy.onclick=async()=>{
    try{await navigator.clipboard.writeText(v.text);copy.replaceChildren(icon('check'))}
    catch{const range=document.createRange();range.selectNodeContents(e);const s=getSelection();s.removeAllRanges();s.addRange(range)}
    setTimeout(()=>copy.replaceChildren(icon('copy')),1700)
   }
   e.append(copy)
  }
 }else if(v.kind==='fileChange'){
  e=el('section')
  for(const f of v.changes||[]){
    const lines=(f.diff||'').split('\n'),d=tool((f.kind?.type==='add'?'创建 ':f.kind?.type==='delete'?'删除 ':'编辑 ')+f.path,f.diff)
    const summary=d.firstChild
    summary.prepend(el('span','+'+lines.filter(s=>/^\+(?!\+\+)/.test(s)).length+' ','plus'),el('span','−'+lines.filter(s=>/^-(?!--)/.test(s)).length+'  ','minus'))
    e.append(d)
  }
  if(e.childElementCount){
   const changes=e
   const group=button('已更改 '+e.childElementCount+' 个文件','folder',()=>{
    const panel=menu(group.textContent,'sheet'),files=changes.cloneNode(true)
    for(const d of files.querySelectorAll('details'))d.open=true
    panel.append(files,button('完成',null,closeMenu,'done'))
   },'changes')
   e=group
  }
 }else{
  const name=[v.server||labels[v.kind]||v.kind,v.label||v.model||v.action?.query].filter(Boolean).join(' · ')
  e=tool(name,v.text)
  if(v.kind==='commandExecution')e.insertBefore(el('pre',v.label+'\n退出码 '+(v.exit??'—')+' · '+duration(v.ms||0)),e.children[1]||null)
  for(const result of v.results||[])if(safeHref(result.url)){const a=el('a',result.title||result.domain);a.href=result.url;e.append(a)}
  if(v.ui)e.append(el('p',v.ui.title||v.ui.name||'交互组件 · 只读记录'))
 }
 for(const m of v.media||[]){
  const b=el('button',(m.mime.startsWith('video/')?'▷ 播放视频':'▧ 查看图片')+(m.size?' · '+(m.size/1048576).toFixed(2)+' MB':' · 云端'),'media')
  b.onclick=()=>view(m);e.append(b)
 }
 root.append(e)
}
async function openThread(row){
 detachComposer();const serial=++seq;opened=row;clearTimeout(interval);lazy.disconnect()
 title(row);closeMenu();$('inbox').hidden=true;$('detail').hidden=false;$('title').textContent=row.title||'对话'
 const history=$('history')
 history.replaceChildren();$('state').textContent='正在读取…';scrollTo(0,0)
 latest=0;lastSettings={};seen.clear();turn=''
 $('bottom').hidden=!!row.fresh
 if(!row.cloud&&!row.archived)compose(row,serial)
 if(row.fresh){
  $('state').textContent=''
  $('bottom').hidden=true
  return
 }
 const markers=[]
 let retry=0,modern=false,fromLog=false,retryApiAt=0
 function rewind(at){
  const start=markers.findIndex(m=>m.ordinal>=at)
  if(start>=0){
   const marker=markers[start]
   while(history.childElementCount>marker.count)history.lastElementChild.remove()
   lastSettings=marker.settings;turn=marker.turn
   for(const m of markers.splice(start))seen.delete(m.id)
  }
  latest=at
  fromLog=false
 }
 async function read(follow){
  do{
   const d=await api(row.cloud?'thread':'open',row.id,latest)
   if(serial!==seq)return
   if(d.restart)throw Error('会话已变化，重新同步中')
   if(d.removed&&row.waitUntil>Date.now())throw Error('等待电脑保存新会话')
   if(d.removed){$('dismiss').click();load();return}
   modern=modern||d.live===true
   fromLog=fromLog||!d.api&&!row.cloud
   for(const v of d.items){
    const id=v.turn+'|'+(v.key||v.ordinal||'')
    if(v.key&&seen.has(id))continue
    markers.push({ordinal:v.ordinal??latest,count:history.childElementCount,settings:{...lastSettings},turn,id})
    append(v)
   }
   if(!d.more||d.next<=latest){latest=d.next??latest;break}
   latest=d.next
   await new Promise(requestAnimationFrame)
  }while(serial===seq)
  if(serial!==seq)return
  if(fromLog)retryApiAt=Date.now()+60000
  $('state').textContent=markers.length?(fromLog?'离线记录 · 将自动重试':' '):'暂时没有可读取的消息'
  if(follow)scrollTo(0,document.body.scrollHeight);jump()
 }
 async function poll(){
  if(serial!==seq)return
  try{
   if(!document.hidden&&$('viewer').hidden){
    const change=retry!=null?{rewind:retry}:modern?await api('check',row.id):{rewind:latest}
    if(serial!==seq)return
    if(change.removed){load();return}
    if(fromLog&&Date.now()>=retryApiAt)change.rewind=0
    if(Number.isSafeInteger(change.rewind)){
     const y=scrollY,follow=retry===0||innerHeight+y>document.body.scrollHeight-100
     retry=change.rewind
     rewind(retry)
     await read(follow)
     if(serial!==seq)return
     if(!follow)scrollTo(0,y)
     retry=null
    }
   }
  }catch(e){if(serial===seq){retry=0;$('state').textContent=e.message+' · 将重试'}}
  if(serial===seq&&!row.cloud)interval=setTimeout(poll,3000)
 }
 await poll()
}
$('dismiss').onclick=()=>{$('viewer').hidden=true;$('viewer').querySelector('section').replaceChildren()}
window.boxBack=()=>{
 if(menuBack())return true
 if(!opened&&!$('query').hidden){search();return true}
 if(!$('viewer').hidden){$('dismiss').click();return true}
 if(opened){load();return true}
 return false
}
$('back').onclick=()=>{if(!window.boxBack())location.href='/close'}
$('bottom').onclick=()=>scrollTo({top:document.body.scrollHeight,behavior:'smooth'})
function search(){
 if(opened)load()
 $('query').hidden=!$('query').hidden
 if(!$('query').hidden)$('search').focus()
 else{$('search').value='';draw()}
}
$('find').onclick=search
$('search').oninput=draw
$('more').onclick=()=>{
 const p=menu('','top')
 p.append(item('刷新',()=>opened?openThread(opened):load(),'reload'),item('新建会话',()=>fresh(),'edit'))
 if(!opened){
  const archive=filter==='archive'
  p.append(item(archive?'全部对话':'已归档',()=>select(archive?'all':'archive'),'archive'))
  p.append(item('筛选项目',()=>{
   const sub=menu('筛选项目','top')
   for(const o of $('projects').options)sub.append(item(o.text,()=>{$('projects').value=o.value;draw()},'folder',o.selected))
  },'folder'))
 }
}
function select(kind){
 filter=kind
 for(const b of document.querySelectorAll('nav button')){
  b.classList.toggle('on',kind===b.dataset.filter)
  if(b.dataset.filter==='archive')b.hidden=kind!=='archive'
 }
 $('projects').value=''
 if(opened)load();else draw()
}
for(const b of document.querySelectorAll('nav button'))b.onclick=()=>select(b.dataset.filter)
$('heading').onclick=()=>{if(opened?.project){$('projects').value=opened.project;load()}else if(opened)load()}
function fresh(project,choice=false){
 openThread({id:'',title:'新建会话',fresh:true,project})
 if(choice)environment()
 else $('input').focus()
}
$('pick').onclick=()=>fresh('',true)
$('prompt').onclick=()=>fresh()
let voiceTarget
function speech(){
 if(!opened)openThread({id:'',title:'新建会话',fresh:true})
 voiceTarget=seq
 location.href='/dictate'
}
$('speak').onclick=$('dictate').onclick=speech
function jump(){
 $('bottom').hidden=!opened||opened.fresh||innerHeight+scrollY>=document.documentElement.scrollHeight-125
}
addEventListener('scroll',jump,{passive:true})
new ResizeObserver(jump).observe($('detail'))

let channel,serialNumber=0,composerClock
const pending=new Map(),drafts=new Map(),selections=new Map()
window.addEventListener('message',e=>{
 if(e.data!=='codex-control'||!e.ports?.length||channel)return
 channel=e.ports[0]
 channel.onmessage=event=>{
  const {serial,value,dictation}=JSON.parse(event.data)
  if(dictation&&seq===voiceTarget&&opened&&!$('compose').hidden&&!$('input').readOnly){
   const input=$('input')
   input.setRangeText(dictation,input.selectionStart,input.selectionEnd,'end')
   input.dispatchEvent(new Event('input'));voiceTarget=null;return
  }
  pending.get(serial)?.(value)
 }
})
function ask(params){
 const serial=++serialNumber
 return new Promise((resolve,reject)=>{
  if(!channel){reject(Error('等待连接电脑'));return}
  const timer=setTimeout(()=>{pending.delete(serial);reject(Error('连接超时，发送前请先确认会话状态'))},9500)
  pending.set(serial,d=>{pending.delete(serial);clearTimeout(timer);resolve(d)})
  channel.postMessage(JSON.stringify({...params,serial}))
 })
}
function detachComposer(){
 clearTimeout(composerClock);document.querySelectorAll('.liveText').forEach(e=>e.remove())
 if(opened&&!$('compose').hidden)drafts.set(opened.id,$('input').value)
 $('compose').hidden=true
 $('create').hidden=false
 $('send').onclick=null
 $('detail').style.paddingBottom=''
}
$('create').onclick=()=>fresh()
new ResizeObserver(()=>{
 const height=$('compose').offsetHeight+$('dock').offsetHeight
 $('detail').style.paddingBottom=height+64+'px'
 $('bottom').style.bottom=height+12+'px'
}).observe($('compose'))
function compose(row,serial){
 const send=$('send'),input=$('input'),models=$('model'),level=$('effort'),notice=$('statusLine'),work=$('work')
 const policy=$('policy')
 let routeRetry=false,list=[],running=false,ready=false,submitting=false,nonce='',sent='',finished=false,occupied=false
 const saved=selections.get(row.id)
 const follow=el('div',null,'liveText')
 $('state').before(follow)
 document.querySelectorAll('.liveText').forEach(e=>{if(e!==follow)e.remove()})
 $('compose').hidden=false
 work.replaceChildren(new Option('新工作目录',''))
 const projects=new Set()
 for(const r of rows){
  if(!r.project||r.cloud||r.archived||projects.has(r.project))continue
  projects.add(r.project);work.add(new Option(r.project,r.id))
  if(row.fresh&&r.project===(row.project||$('projects').value))work.value=r.id
 }
 $('rootLabel').hidden=!row.fresh
 policy.value=saved?.permission||'read-only';input.value=drafts.get(row.id)||''
 models.replaceChildren(new Option('读取中…',''));level.replaceChildren(new Option('默认',''))
 notice.textContent='正在连接本机 Codex…'
 function choices(){
  const m=list.find(x=>x.id===models.value)
  level.replaceChildren(...(m?.levels||[]).map(v=>new Option(({none:'无',minimal:'最低',low:'低',medium:'中',high:'高',xhigh:'极高'})[v]||v,v)))
  if(!level.length)level.add(new Option('默认',''))
  if(m?.levels.includes(m.effort))level.value=m.effort
 }
 function remember(){
  selections.set(row.id,{model:models.value,effort:level.value,permission:policy.value})
 }
 models.onchange=()=>{choices();remember();paint()}
 policy.onchange=level.onchange=()=>{remember();paint()}
 work.onchange=paint
 function paint(){
  send.disabled=occupied||!ready||submitting||(!running&&!input.value.trim())
  send.setAttribute('aria-label',running?'停止生成':'发送')
  for(const v of [models,level,policy])v.disabled=running||submitting||!ready
  work.disabled=running||submitting
  input.readOnly=submitting
  paintComposer(running)
  input.style.height='auto';input.style.height=Math.min(116,input.scrollHeight)+'px'
 }
 input.onfocus=paint;input.onblur=()=>{setTimeout(()=>{if(seq===serial)paint()},150)};input.oninput=paint
 input.onkeydown=e=>{if(e.key==='Enter'&&(e.ctrlKey||e.metaKey)&&!e.isComposing&&!running){e.preventDefault();send.click()}}
 paint()
 function show(d){
  if(d.reset){ready=false;list=[];notice.textContent='重新连接中…';paint();return}
  if(d.models?.length&&!list.length){
   list=d.models
   models.replaceChildren(...list.map(m=>new Option(m.name||m.id,m.id)))
   const def=list.find(m=>m.default)
   if(def)models.value=def.id
   if(saved&&list.some(m=>m.id===saved.model))models.value=saved.model
   choices()
   if(saved?.model===models.value&&[...level.options].some(v=>v.value===saved.effort))level.value=saved.effort
  }
  if(d.denied||d.error&&!d.models){notice.textContent=d.error;ready=false;submitting=false;paint();return}
  if(d.error&&typeof d.requested==='string'&&d.requested!==row.id&&d.id!==row.id)d={...d,error:''}
  ready=list.length>0&&!d.loading
  if(nonce&&d.nonce===nonce&&!d.busy){
   submitting=false;nonce=''
   if(sent&&!d.error&&d.id){
    const title=sent.slice(0,38)
    input.value='';drafts.delete(row.id);sent=''
    if(row.fresh){
     remember();selections.set(d.id,selections.get(''));selections.delete('')
     openThread({id:d.id,title,project:work.value?work.selectedOptions[0].text:'',waitUntil:Date.now()+30000});return
    }
   }
  }
  routeRetry=d.differentRoute===true&&d.requested===row.id
  const mine=d.id===row.id
  occupied=!mine&&d.running
  if(running&&!d.running&&mine)finished=true
  running=mine&&d.running
  const stage=({commandExecution:'正在执行命令',fileChange:'正在编辑文件',webSearch:'正在搜索',agentMessage:'正在回复',reasoning:'正在思考'})[d.stage]||'正在处理'
  notice.textContent=d.error||d.notice||(d.loading?'正在读取模型…':d.busy?'等待电脑确认…':running?stage:d.running?'其他会话正在运行':finished?(d.stage==='interrupted'?'已停止':'生成完成'):'')
  const atEnd=innerHeight+scrollY>=document.body.scrollHeight-100
  follow.textContent=running?d.draft||'':''
  if(atEnd&&running)scrollTo(0,document.body.scrollHeight)
  paint()
  if(!ready&&d.denied)selections.clear()
 }
 async function tick(){
  if(serial!==seq)return
  try{
   if(!document.hidden&&channel){
    const d=await ask({op:list.length?'status':'models'})
    if(serial!==seq)return
    show(d)
   }
  }catch(e){if(serial===seq)notice.textContent=e.message}
  if(serial===seq)composerClock=setTimeout(tick,submitting||running||!channel?520:2300)
 }
 async function submit(originalRoute=false){
  if(send.disabled||serial!==seq)return
  if(routeRetry&&!running&&!originalRoute){
   const confirm=menu('使用原模型渠道继续？','sheet')
   confirm.append(el('p','这会使用原渠道的账号或 API 额度。也可以在电脑切换渠道后再试。'))
   confirm.append(item('使用原渠道发送',()=>submit(true),'pc'))
   confirm.append(item('取消',closeMenu,'back'))
   return
  }
  const text=input.value.trim()
  if(!running&&new TextEncoder().encode(text).length>12000){notice.textContent='消息过长，请分段发送';return}
  submitting=true;paint()
  sent=running?'':text;nonce=Array.from(crypto.getRandomValues(new Uint32Array(4)),x=>x.toString(16).padStart(8,'0')).join('')
  const params=running?{op:'stop',id:row.id,nonce}:{op:'send',id:row.id,originalRoute,project:work.value,text,permission:policy.value,effort:level.value,model:models.value,nonce}
  try{
   const d=await ask(params)
   if(serial!==seq)return
   if(d.error){routeRetry=d.differentRoute===true&&d.requested===row.id;submitting=false;nonce='';notice.textContent=d.error;paint();return}
   show(d)
  }catch(e){if(serial===seq){notice.textContent=e.message;submitting=false;paint()}}
 }
 send.onclick=()=>submit()
 tick()
}
load()
