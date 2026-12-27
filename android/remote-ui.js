// Trusted line icons. All host, project, thread and option labels are inserted as text.
const paths={
 back:'M20 12H4m7-7-7 7 7 7',edit:'M12 5H6a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3v-5 M9 15l1-4 8-8a2 2 0 0 1 3 3l-8 8-4 1z',
 search:'M17 17l4 4 M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0',
 more:'M12 5h.1M12 12h.1M12 19h.1',folder:'M3 9h18M5 4h5l2 2h7q2 0 2 2v10q0 2-2 2H5q-2 0-2-2V6q0-2 2-2z',
 pc:'M4 16V6q0-1 1-1h14q1 0 1 1v10H4Zm0 0-2 3q0 1 1 1h18q1 0 1-1l-2-3',
 cloud:'M6 18a4 4 0 0 1-1-8 7 7 0 0 1 14 1 3.6 3.6 0 0 1-1 7H6Z',
 plus:'M12 4v16M4 12h16',expand:'M6 9l6 6 6-6',right:'M9 6l6 6-6 6',down:'M12 4v16m-7-7 7 7 7-7',
 close:'M6 6l12 12M6 18 18 6',download:'M12 3v12m-5-5 5 5 5-5M4 15v4q0 2 2 2h12q2 0 2-2v-4',
 mic:'M9 6a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0ZM5 11a7 7 0 0 0 14 0m-7 7v3',
 home:'M4 10l8-7 8 7v9q0 1-1 1h-4v-6H9v6H5q-1 0-1-1z',chat:'M21 11a9 8 0 0 1-9 8H9l-5 2 1-5A9 8 0 1 1 21 11ZM8 11h.1m4 0h.1m4 0h.1',
 grid:'M7 7h.1M17 7h.1M7 17h.1M17 17h.1',shield:'M12 2 3.5 6v6q1 7 8.5 10 7.5-3 8.5-10V6zM8 12l3 3 5-6',
 check:'M4 12l6 6L20 5',copy:'M8 8h12v13H8zM4 16V3h12',archive:'M3 4h18v5H3zM5 9v11h14V9M10 13h4',
 reload:'M20 10a8 8 0 1 0-1 7M20 5v6h-6',wave:'M4 10v4m4-8v12m4-15v18m4-14v10m4-7v4',
 terminal:'M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2zM6 9l3 3-3 3m6 0h5'
}
export const $=id=>document.getElementById(id)
export const host=new URLSearchParams(location.search).get('host')||'本机'
export function el(tag,text,cls){
 const e=document.createElement(tag);if(text!=null)e.textContent=text;if(cls)e.className=cls;return e
}
export function icon(name){
 const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg'),path=document.createElementNS(ns,'path')
 svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('aria-hidden','true')
 path.setAttribute('d',paths[name]);path.setAttribute('stroke-width',name==='grid'?8:name==='more'?3.6:1.85)
 svg.append(path);return svg
}
for(const e of document.querySelectorAll('[data-icon]'))e.append(icon(e.dataset.icon))
$('host').textContent=host
export function button(label,img,action,cls){
 const b=el('button',null,cls)
 if(img)b.append(icon(img))
 b.append(el('span',label))
 b.onclick=action
 return b
}
const mask=$('menu'),panel=mask.querySelector('section')
let back
export function closeMenu(){
 if(mask.hidden)return false
 mask.hidden=true;panel.replaceChildren();back=null;return true
}
export function menuBack(){
 if(back){back();return true}
 return closeMenu()
}
mask.onclick=e=>{if(e.target===mask)closeMenu()}
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&menuBack())e.preventDefault()})
export function menu(title,style='top',previous){
 back=previous
 mask.hidden=false;mask.className=style;panel.replaceChildren()
 panel.setAttribute('aria-label',title)
 if(title)panel.append(el('h3',title))
 panel.scrollTop=0
 if(style!=='sheet')panel.style.setProperty('--above',Math.min(innerHeight*.38,65+$('tabs').offsetHeight)+'px')
 return panel
}
export function item(label,action,img,checked=false,description){
 const row=button(label,img,()=>{closeMenu();action()})
 if(description)row.lastChild.append(el('small',description))
 if(checked){row.append(icon('check'));row.setAttribute('aria-pressed','true')}
 return row
}
export const selected=id=>$(id).selectedOptions[0]?.textContent||''
function choose(id,value){
 if($(id).disabled)return
 $(id).value=value;$(id).dispatchEvent(new Event('change'))
}
export function environment(){
 const panel=menu('选择环境','sheet')
 const chip=el('span',host,'chip')
 panel.append(chip)
 let choice=$('work').value
 const choices=el('div',null,'projects')
 for(const o of $('work').options){
  const row=button(o.value?o.text:'不选择文件夹，直接开始工作',o.value?'folder':'pc',()=>{
   choice=o.value
   for(const b of choices.children)b.setAttribute('aria-pressed',String(b===row))
  })
  row.append(icon('check'));row.setAttribute('aria-pressed',String(choice===o.value));choices.append(row)
 }
 panel.append(choices,button('完成',null,()=>{choose('work',choice);closeMenu()},'done'),button('取消',null,closeMenu,'cancel'))
}
function options(id,p,desc=[]){
 for(const o of $(id).options){
  p.append(item(o.text,()=>choose(id,o.value),id==='policy'?'shield':null,o.selected,desc[o.index]))
 }
}
function intelligence(){
 const p=menu('智能','lower')
 options('effort',p)
 p.append(el('hr'))
 const sub=item('模型',()=>options('model',menu('模型','lower',intelligence)),null,false,selected('model'))
 sub.append(icon('right'));p.append(sub)
}
$('intelligence').onclick=intelligence
$('rootLabel').onclick=environment
$('permissions').onclick=()=>options('policy',menu('权限','left'),['查看项目，不写入文件','允许在当前工作目录内修改文件'])
$('plus').onclick=()=>{
 const p=menu('','left')
 if(!$('rootLabel').hidden)p.append(item('选择环境',environment,'folder'))
 p.append(item('模型与思考强度',intelligence,'wave'),item('权限',()=>$('permissions').click(),'shield'),item('新建会话',()=>$('create').click(),'edit'))
}
$('home').onclick=()=>{location.href='/close'}
export function title(row){
 $('heading').hidden=!row||row.fresh
 $('find').hidden=!!row&&!row.fresh
 $('dock').hidden=!!row?.fresh
 $('quick').hidden=!!row
 $('create').hidden=!!row?.fresh
 $('title').textContent=row?.title||'对话'
 const sub=$('subtitle')
 sub.replaceChildren()
 if(row?.project&&!row.cloud)sub.append(icon('folder'),el('span',row.project))
 if(row?.cloud)sub.append(icon('cloud'),'Cloud')
 else sub.append(el('i',null,'dot'),icon('pc'),el('span',host))
}
export function paintComposer(running){
 $('intelligence').textContent=selected('model').replace(/^GPT-/i,'')+' '+selected('effort')
 $('permissions').classList.toggle('edit',$('policy').value==='workspace-write')
 for(const [id,select] of [['rootLabel','work'],['permissions','policy'],['intelligence','model']])$(id).disabled=$(select).disabled
 $('rootLabel').querySelector('span').textContent=host+' · '+($('work').value?selected('work'):'无项目')
 $('send').classList.toggle('running',running)
 if($('send').firstElementChild?.tagName!==(running?'I':'svg'))$('send').replaceChildren(running?el('i'):icon('down'))
 $('composer').classList.toggle('compact',$('rootLabel').hidden&&!$('input').value&&document.activeElement!==$('input')&&!running)
 $('input').placeholder=$('composer').classList.contains('compact')?'在 '+host+' 上工作':'问问 Codex'
}
