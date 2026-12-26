import {marked} from 'marked'
import DOMPurify from 'dompurify'
import renderMath from 'katex/contrib/auto-render'
import 'katex/dist/katex.min.css'
import './reader.css'
const $=id=>document.getElementById(id)
const dark=new URLSearchParams(location.search).get('dark')==='true'
document.documentElement.classList.toggle('dark',dark)
function el(tag,text,cls){
 const e=document.createElement(tag);if(text!=null)e.textContent=text;if(cls)e.className=cls;return e
}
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
function draw(){
 const q=$('search').value.trim().toLowerCase(),project=$('projects').value
 const matching=rows.filter(r=>(filter==='archive'?r.archived:!r.archived&&(filter==='all'||!!r.cloud===(filter==='cloud')))&&(!project||project===r.project)&&[r.title,r.project].join(' ').toLowerCase().includes(q))
 const list=$('list');list.replaceChildren()
 for(const row of matching.sort((a,b)=>Number(!!b.pin)-Number(!!a.pin)||b.time-a.time)){
  const b=el('button',null,'row')
  b.append(el('strong',row.title||'未命名对话'))
  const line=el('small')
  line.append(el('em',row.cloud?'Chat':'Codex'),el('span',(row.pin?'置顶 · ':'')+(row.project||'本地')),el('small',when(row.time)))
  b.append(line);b.onclick=()=>openThread(row);list.append(b)
 }
 if(!matching.length)list.append(el('p','没有符合条件的对话','meta'))
}
async function load(){
 const serial=++seq;clearTimeout(interval);rows=[];opened=null
 $('title').textContent='对话';$('detail').hidden=true;$('inbox').hidden=false;$('history').replaceChildren()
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
 }else if(v.kind==='fileChange'){
  e=el('section')
  for(const f of v.changes||[]){
    const lines=(f.diff||'').split('\n'),d=tool((f.kind?.type==='add'?'创建 ':f.kind?.type==='delete'?'删除 ':'编辑 ')+f.path,f.diff)
    const summary=d.firstChild
    summary.prepend(el('span','+'+lines.filter(s=>/^\+(?!\+\+)/.test(s)).length+' ','plus'),el('span','−'+lines.filter(s=>/^-(?!--)/.test(s)).length+'  ','minus'))
    e.append(d)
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
 const serial=++seq;opened=row;clearTimeout(interval);lazy.disconnect()
 $('inbox').hidden=true;$('detail').hidden=false;$('title').textContent=row.title||'对话'
 const history=$('history')
 history.replaceChildren();$('state').textContent='正在读取…';scrollTo(0,0)
 latest=0;lastSettings={};seen.clear();turn=''
 const markers=[]
 let retry=0,modern=false,fromLog=false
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
   if(d.removed){$('dismiss').click();load();return}
   modern=modern||d.live===true
   fromLog=fromLog||d.fallback===true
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
  $('state').textContent=markers.length?(fromLog?'已读取本地记录 · 等待索引同步':'已读取保存的内容'):'暂时没有可读取的消息'
  if(follow)scrollTo(0,document.body.scrollHeight)
 }
 async function poll(){
  if(serial!==seq)return
  try{
   if(!document.hidden&&$('viewer').hidden){
    const change=retry!=null?{rewind:retry}:modern?await api('check',row.id):{rewind:latest}
    if(serial!==seq)return
    if(change.removed){load();return}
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
 if(!$('viewer').hidden){$('dismiss').click();return true}
 if(opened){load();return true}
 return false
}
$('back').onclick=()=>{if(!window.boxBack())location.href='/close'}
$('bottom').onclick=()=>scrollTo({top:document.body.scrollHeight,behavior:'smooth'})
$('refresh').onclick=()=>opened?openThread(opened):load()
$('search').oninput=draw;$('projects').onchange=draw
for(const b of document.querySelectorAll('nav button'))b.onclick=()=>{
 filter=b.dataset.filter;document.querySelector('nav .on').classList.remove('on');b.classList.add('on');$('projects').value='';draw()
}
load()
