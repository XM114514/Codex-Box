// Register the port before noVNC asynchronously probes available video decoders.

const $ = query => document.querySelector(query)
let rfb, port, finished=false, shifted=false, symbols=false
function message(title, desc, ask=false) {
    $('h2').textContent=title
    $('p').textContent=desc
    $('form').hidden=!ask
    $('aside').hidden=false
    $('#access').value=''
}
function end(reason) {
    if (finished) return
    finished=true
    $('#keys').hidden=$('footer').hidden=true
    message('控制台连接已结束',reason)
}
$('#leave').onclick=$('#exit').onclick=()=>port?.postMessage('exit')
$('#zoom').onclick=()=>{
    if(!rfb)return
    rfb.scaleViewport=!rfb.scaleViewport
    rfb.clipViewport=!rfb.scaleViewport
    rfb.dragViewport=!rfb.scaleViewport
    $('#zoom').textContent=rfb.scaleViewport?'放大':'适应'
}
$('form').onsubmit=e=>{
    e.preventDefault()
    const field=$('#access')
    rfb.sendCredentials({password:field.value})
    field.value=''
    message('正在验证','等待电脑确认访问权限…')
}
function key(sym) { if(!finished)rfb.sendKey(sym,'Unidentified') }
$('#sas').onclick=()=>rfb.sendCtrlAltDel()
$('#enter').onclick=()=>key(0xff0d)
$('#toggle').onclick=()=>{ $('#keys').hidden=!$('#keys').hidden }
function draw() {
    const keys=$('#keys')
    keys.replaceChildren()
    function row() {
        const r=document.createElement('div')
        keys.append(r)
        return (label,fn,style='')=>{
            const b=document.createElement('button')
            b.className=style
            b.textContent=label
            b.onclick=fn
            r.append(b)
        }
    }
    const rows=symbols?['!@#$%^&*()',"-_=+[]{}|~",":;,.<>/?",String.fromCharCode(34,39,92,96)]:
        ['1234567890','qwertyuiop','asdfghjkl','zxcvbnm']
    rows.forEach((line,i)=>{
        const add=row()
        if(i===3&&!symbols)add('⇧',()=>{shifted=!shifted;draw()},'big'+(shifted?' on':''))
        for(const char of (shifted?line.toUpperCase():line)){
            add(char,()=>{
                key(char.codePointAt(0))
                if(shifted){shifted=false;draw()}
            })
        }
        if(i===3)add('⌫',()=>key(0xff08),'big')
    })
    const add=row()
    add(symbols?'ABC':'#+=',()=>{symbols=!symbols;shifted=false;draw()},'big')
    add('Tab',()=>key(0xff09),'big')
    add('空格',()=>key(32),'space')
    add('Esc',()=>key(0xff1b),'big')
    add('回车',()=>key(0xff0d),'big')
}
draw()
window.addEventListener('message',async e=>{
    if(port||e.data!=='console'||!e.ports[0])return
    port=e.ports[0]
    const {default:RFB}=await import('@novnc/novnc')
    const channel={
        readyState:1,protocol:'',binaryType:'arraybuffer',
        onerror:null,onmessage:null,onopen:null,onclose:null,
        send(bytes){
            for(let i=0;i<bytes.length;i+=16384)
                port.postMessage('b'+btoa(String.fromCharCode(...bytes.subarray(i,i+16384))))
        },
        close(){this.readyState=3}
    }
    port.onmessage=({data})=>{
        if(data==='unavailable')return end('请检查电脑上的 TightVNC 服务、独立密码认证和仅回环设置。')
        if(data==='end')return end('登录成功后将自动切换到电脑控制。若尚未登录，请返回遥控重新连接。')
        if(data.startsWith('b')){
            try{
                if(!finished)channel.onmessage({data:Uint8Array.from(atob(data.slice(1)),c=>c.charCodeAt(0)).buffer})
            }finally{port.postMessage('ack')}
        }
    }
    rfb=new RFB($('#screen'),channel,{shared:true})
    rfb.scaleViewport=true
    rfb.resizeSession=false
    rfb.showDotCursor=true
    rfb.addEventListener('credentialsrequired',()=>message('访问实体控制台','请输入在电脑上单独设置的 VNC 访问密码。看到 Windows 画面后，再在系统登录框中输入 Windows 密码。',true))
    rfb.addEventListener('securityfailure',()=>end('访问验证失败。请确认使用的是 VNC 访问密码。'))
    rfb.addEventListener('disconnect',()=>end('请返回遥控重新连接。'))
    rfb.addEventListener('connect',()=>{
        port.postMessage('connected')
        $('aside').hidden=true
        $('footer').hidden=false
        $('#name').textContent='实体屏幕 · 操作在电脑上可见'
    })
})
