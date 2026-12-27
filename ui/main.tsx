import React, {useEffect,useState} from "react"
import {createRoot} from "react-dom/client"
import {invoke} from "@tauri-apps/api/core"
import * as Switch from "@radix-ui/react-switch"
import {Power,Copy,Check,Monitor,ScanLine,RefreshCw,RotateCw,ShieldCheck,ChevronDown,Info,X,Smartphone,ArrowRight,Sun,Moon,Settings,ArrowLeft,Wifi,Network,LockKeyhole} from "lucide-react"
import {QRCodeSVG} from "qrcode.react"
import {Minimize2,MonitorSmartphone,Expand} from "lucide-react"
import {Devices} from "./Devices"
import logo from "../icons/icon.png"
import "./style.css"

type Adapter={ip:string;prefix:number;mac:string;kind:string;label:string;name:string}
type Wake={ip?:string;mac?:string;magic?:boolean;armed?:boolean;shutdown?:boolean;ethernet?:boolean;error?:boolean;busy?:boolean}
type Status={privacy?:string;settings?:{boot?:{enabled?:boolean;busy?:boolean;error?:string};reading:boolean;agent?:boolean;awake:boolean;failed:boolean;startup:{enabled?:boolean;busy?:boolean;error?:boolean;other?:boolean};wake:Wake};update?:{progress?:number;configured?:boolean;label:string;available:boolean;busy:boolean};light:boolean;selected?:Adapter;adapters:Adapter[];link:{
 fingerprint:string;connectionId:string;desktopAllowed:boolean;clipboard?:boolean;streaming:boolean;running:boolean;online:boolean;bound?:string;address:string;pin:string;code:string;seconds:number;
 note:string;latency?:number;uptime:number;checks:number;discovering:boolean;error:string
}}
type Popup="boot"|"dev"|"agent"|"update"|"qr"|`desktop-on ${string}`|"help"|"renew"|"toggle"|`nic ${string}`|null
function command(action:string){return invoke("control",{action})}
function clock(n:number){return [Math.floor(n/60),n%60].map(x=>String(x).padStart(2,"0")).join(":")}
function CopyButton({text}:{text:string}){
 const [ok,set]=useState(false)
 return <button title="复制" className="icon" onClick={async()=>{try{await navigator.clipboard.writeText(text);set(true);setTimeout(()=>set(false),1400)}catch{window.prompt("复制以下内容",text)}}}>{ok?<Check size={16}/>:<Copy size={15}/>}</button>
}
function App(){
 const taps=React.useRef<number[]>([])
 const [token,changeToken]=useState("")
 const [phoneOnly,allowPhone]=useState(false)
 const [tokenError,tokenStatus]=useState("")
 const [hint,setHint]=useState("")
 const hintTimer=React.useRef(0)
 function developer(){
   const time=performance.now()
   taps.current=[...taps.current.filter(x=>time-x<2300),time]
   window.clearTimeout(hintTimer.current)
   setHint([3,4].includes(taps.current.length)?"再点击"+(5-taps.current.length)+"次":"")
   hintTimer.current=window.setTimeout(()=>setHint(""),1600)
   if(taps.current.length>=5){taps.current=[];changeToken("");tokenStatus("");popup("dev")}
 }
 function saveToken(value:string){
   invoke("github_token",{value}).then(()=>{changeToken("");tokenStatus(value?"已保存到这台电脑":"已清除，使用公开下载");command("check-update")}).catch(()=>tokenStatus("保存失败，请检查令牌格式"))
 }
 function celebrate(btn:HTMLButtonElement){
   const rect=btn.getBoundingClientRect()
   for(let i=0;i<18;i++){
     const item=document.createElement("span"),angle=i*Math.PI/9,r=50+Math.random()*120
     item.textContent=["🎉","✨","🫧","💙","🌟","🥳"][i%6]
     item.style.cssText='position:fixed;z-index:12;pointer-events:none;font-size:22px;left:'+(rect.left+6)+'px;top:'+(rect.top+3)+'px'
     document.body.append(item)
     item.animate([{transform:"scale(.35)"},{opacity:1,offset:.45},{transform:"translate("+Math.cos(angle)*r+"px,"+(Math.sin(angle)*r+60)+"px) rotate("+i*36+"deg)",opacity:0}],{duration:780+Math.random()*440,easing:"cubic-bezier(.1,.7,.3,1)"}).onfinish=()=>item.remove()
   }
 }
 const [settings,page]=useState(false)
 const [data,set]=useState<Status>()
 const [modal,popup]=useState<Popup>(null)
 const [dark,theme]=useState(localStorage.theme==="dark")
 const [fail,err]=useState(false)
 const [spin,refresh]=useState(false)
 useEffect(()=>{
  let ended=false
  const update=async()=>{try{const s=await invoke<string>("status");if(!ended && s){set(JSON.parse(s));err(false)}}catch{if(!ended)err(true)}}
  update();const timer=setInterval(update,500)
  return ()=>{ended=true;clearInterval(timer)}
 },[])
 useEffect(()=>{document.documentElement.classList.toggle("dark",dark);localStorage.theme=dark?"dark":"light"},[dark])
 useEffect(()=>{const f=(e:KeyboardEvent)=>{if(e.key==="Escape")popup(null)};addEventListener("keydown",f);return()=>removeEventListener("keydown",f)},[])
 useEffect(()=>{
   if(modal==="qr" && !data?.link.code)popup(null)
   if(modal?.startsWith("desktop-on ")&&(!data?.link.online||modal!=="desktop-on "+data.link.connectionId))popup(null)
 },[modal,data])
 if(fail||!data)return <div className="loading"><img src={logo} width={42}/>{fail?"连接服务未响应，请从托盘重新打开":"正在读取本机网络…"}</div>
 const {selected:n,link:l}=data
 const running=l.running, paired=!!l.bound, expired=running&&!paired&&!l.code
 const url=running&&l.code?new URL(l.address):null
 const payload=url&&l.fingerprint?["CBX1",url.hostname,url.port,l.code,l.fingerprint].join("|"):""
 const confirm=(action:Exclude<Popup,null>)=>paired&&action!=="help"?popup(action):command(action)
 const prefs=data.settings
 const w=prefs?.wake
 const same=w&&n&&w.ip===n.ip&&w.mac===n.mac
 const ready=same&&w.ethernet&&w.armed&&w.magic&&w.shutdown!==false
 const headline=l.error?"连接服务不可用":!running?"连接已暂停":l.streaming?"正在共享电脑屏幕":l.online?"手机已连接":paired?"等待手机重连":expired?"连接口令已过期":"等待手机连接"
 const desc=l.error||(!running?"开启后，手机可以在同一局域网内找到这台电脑。":paired?l.bound+"　·　"+(l.online?"已连接 "+clock(l.uptime)+"　·　"+(l.latency==null?"正在测量延迟":l.latency+" ms"):"恢复网络后可自动重连"):expired?"刷新口令后，在手机上重新连接。":"手机连接同一路由器的 Wi-Fi，电脑可以使用网线。")
 return <main>
  {hint&&<span className="tapHint" role="status">{hint}</span>}
  <header className="flex items-center">
    <button aria-label="应用图标" onClick={e=>celebrate(e.currentTarget)}><img width="33" src={logo}/></button><button className="brand" onClick={developer}>Codex Box</button><button className="version" title="版本与更新" onClick={()=>popup("update")}>{data.update?.progress!=null?"下载 "+data.update.progress+"%":data.update?.available?data.update.label:data.update?.busy?"检测更新中…":data.update?.label==="已是最新版本"?"0.10.0 · 最新":"0.10.0 · 更新"}</button>
    <div className="grow"/>
    {data.privacy&&data.privacy!=="normal"&&<button className="link" onClick={()=>command("restore-display")}>{data.privacy==="displayOff"?"显示器待机":"隐私屏保"} · 恢复</button>}
    <button className="link collapseBtn" title="释放管理界面，保留后台连接" onClick={()=>command("collapse")}><Minimize2 size={14}/>收起到托盘</button>
    <label className="flex items-center gap-2.5" title="开启后立即收起并释放界面。下次最小化或关闭也会释放，后台连接保持。">轻量模式<Switch.Root className="switch" checked={data.light} onCheckedChange={v=>command(v?"light-on":"light-off")} aria-label="轻量模式"><Switch.Thumb className="thumb"/></Switch.Root></label>
    <i className="divider"/><button title="切换外观" className="icon" onClick={()=>theme(!dark)}>{dark?<Sun/>:<Moon/>}</button>
    <button className="icon" title={settings?"返回首页":"设置"} onClick={()=>page(!settings)}>{settings?<ArrowLeft/>:<Settings/>}</button>
    <button className="icon" title="连接帮助" onClick={()=>popup("help")}><Info/></button>
  </header>
  {settings?<section className="prefs">
    <div className="row"><h1>设置</h1><button className="link" onClick={()=>page(false)}><ArrowLeft size={16}/>返回设备</button></div>
    <div className="prefgrid">
    <article>
      <h2><Settings/> 常规</h2>
      <div className="prefrow"><div><b>登录后自动启动</b><p>{prefs?.startup.error?"读取或更改失败，请检查权限":prefs?.startup.other?"启动项指向旧版本，开启后更新路径":"登录 Windows 后在托盘运行"}</p></div>
      <Switch.Root aria-label="登录后自动启动" className="switch" disabled={prefs?.startup.busy||prefs?.boot?.enabled||prefs?.boot?.busy} checked={!!prefs?.startup.enabled} onCheckedChange={v=>command(v?"auto-on":"auto-off")}><Switch.Thumb className="thumb"/></Switch.Root></div>
      <div className="prefrow"><div><b>开机连接</b><p>{prefs?.boot?.error||(prefs?.boot?.busy?"正在检查启动任务…":"登录前从已配对的手机查看和操作 Windows 登录画面")}</p></div>
      <Switch.Root aria-label="开机连接" className="switch" disabled={!!prefs?.boot?.busy} checked={!!prefs?.boot?.enabled} onCheckedChange={v=>{if(v){allowPhone(false);popup("boot")}else command("boot-off")}}><Switch.Thumb className="thumb"/></Switch.Root></div>
      <div className="prefrow"><div><b>防止电脑休眠</b><p>{prefs?.failed?"设置失败，请检查本地目录权限":"仅在运行时阻止自动睡眠，允许息屏"}</p></div>
      <Switch.Root aria-label="防止电脑休眠" className="switch" checked={!!prefs?.awake} onCheckedChange={v=>command(v?"sleep-on":"sleep-off")}><Switch.Thumb className="thumb"/></Switch.Root></div>
      <div className="prefrow"><div><b>允许读取对话</b><p>仅限已授权手机，含项目和媒体。重启后保留</p></div>
        <Switch.Root aria-label="允许读取对话" className="switch" disabled={!l.desktopAllowed} checked={!!prefs?.reading} onCheckedChange={on=>command(on?"reading-on":"reading-off")}><Switch.Thumb className="thumb"/></Switch.Root></div>
      <div className="prefrow"><div><b>允许操作 Codex 会话</b><p>允许发送消息和编辑项目，关闭读取时一并关闭</p></div>
      <Switch.Root aria-label="允许操作 Codex 会话" className="switch" checked={!!prefs?.agent} disabled={!prefs?.reading||!l.desktopAllowed} onCheckedChange={v=>v?popup("agent"):command("agent-off")}><Switch.Thumb className="thumb"/></Switch.Root></div>
      <div className="prefrow"><div><b>允许控制</b><p>{l.desktopAllowed?"允许已绑定的手机控制电脑":l.online?"开启前需确认授权范围":"请先连接已绑定的手机"}</p></div>
      <Switch.Root aria-label="允许控制" className="switch" disabled={!l.online&&!l.desktopAllowed} checked={!!l.desktopAllowed} onCheckedChange={v=>v?popup(`desktop-on ${l.connectionId}`):command("desktop-off")}><Switch.Thumb className="thumb"/></Switch.Root></div>
      {paired&&<button className="dangerLink" onClick={()=>popup("renew")}>解除配对</button>}
    </article>
    <article>
      <div className="row"><h2><Power/> 远程开机</h2>
      <button className="link" disabled={!n||w?.busy} onClick={()=>command("wake-check")}><RefreshCw className={w?.busy?"animate-spin":""} size={15}/>{w?.busy?"检测中…":w?.ip===n?.ip?"重新检测":"检测网卡"}</button></div>
      <p className="nic">{n?n.name+"　"+n.ip:"请选择网卡"}</p>
      {w?.error&&w.ip===n?.ip?<p>检测失败，请检查网卡驱动后重试。</p>:same&&w?<>{([["有线网卡",w.ethernet],["魔术包唤醒",w.magic],["允许唤醒计算机",w.armed],["关机网络唤醒",w.shutdown]] as const).map(([label,val])=><div className="row flag" key={label}><span>{label}</span><b className={val?"good":""}>{val?"已开启":val===false?"未开启":"驱动未报告"}</b></div>)}
      {ready&&n?<div className="wolqr"><QRCodeSVG value={["CBW1",n.ip,n.mac].join("|")} size={114} marginSize={4}/><p>手机打开「遥控 → 扫码配置开机」。仅保存唤醒地址。关机唤醒还需 BIOS 支持。</p></div>:<p className="nic">请检查有线网卡属性和电源管理，启用魔术包及设备唤醒后重试。</p>}</>:<p className="nic">先检测所选有线网卡。普通配对也会自动同步唤醒地址，无需重复扫码。</p>}
    </article></div>
  </section>:<>
  <section className={'hero '+(running?"":"off")}>
    <div className="heroText">
      <div className={'state '+(running?"ready":"")}><i/>{l.streaming?"远程控制中":running?"服务运行中":"服务未运行"}</div>
      <h1>{headline}</h1><p>{desc}</p>
      <button className={'btn '+(running?"soft":"primary")} disabled={!n} onClick={()=>confirm("toggle")}><Power size={15}/>{running?"暂停服务":"开启服务"}</button>
      {(l.online||l.desktopAllowed)&&<button className={"btn ml-3 "+(l.desktopAllowed?"stop":"primary")} onClick={()=>l.desktopAllowed?command("desktop-off"):popup(`desktop-on ${l.connectionId}`)}><MonitorSmartphone size={16}/>{l.desktopAllowed?"停止并撤销控制":"允许电脑控制"}</button>}
    </div><Devices online={l.online}/>
  </section>
  <div className="cols">
    <article>
      <div className="row"><h2><Smartphone/> {paired?"已配对设备":"连接手机"}</h2>{running&&<button className="link" onClick={()=>paired?page(true):command("renew")}>{paired?<Settings size={15}/>:<RotateCw size={14}/>}{paired?"设备设置":"刷新口令"}</button>}</div>
      {paired?<><div className="session"><div className="phone"><Smartphone size={25}/></div><div><b>Android</b><p className="mono">{l.bound}</p></div><span className={'pill '+(l.online?"green":"")}>{l.online?"在线":"离线"}</span></div>
      <div className="row stats"><div>控制状态<strong>{!l.online?"离线":l.streaming?"控制中":l.desktopAllowed?"已授权":"未授权"}</strong></div><div>往返延迟<strong>{l.latency==null?"—":l.latency+" ms"}</strong></div><div>本次连接<strong>{l.online?clock(l.uptime):"—"}</strong></div></div>
      <div className="sessionInfo">{!l.online?"已记住设备，打开手机应用将自动重连。":l.streaming?"手机可操作主屏幕。可从托盘随时停止共享。":l.desktopAllowed?"已授权，请在手机「遥控」中打开「电脑控制」。":"仅已配对。允许电脑控制后，手机可查看屏幕并操作键鼠。"}</div></>:
      <div className="pair">
       {payload&&<button className="qr" onClick={()=>popup("qr")} title="放大配对二维码"><QRCodeSVG value={payload} size={164} level="M" marginSize={4} fgColor="#101929"/><Expand size={14}/></button>}
       <div className="manual">
        <div className="scanTitle"><ScanLine size={16}/>{payload?"扫码配对":expired?"口令已过期":"等待开启服务"}</div>
        <p>{payload?"手机打开「遥控」→「连接电脑」，选择「扫码配对」。":expired?"点击刷新口令，生成新的二维码。":"开启服务后显示二维码和口令。"}</p>
        {l.code&&<><div className="row field"><span>或输入口令</span><small>{clock(l.seconds)} 后过期</small></div>
        <div className="digits select-text">{[...l.code].map((x,i)=><span key={i}>{x}</span>)}</div></>}
       </div>
      </div>}
      <div className="cert"><ShieldCheck size={16}/><span>证书指纹</span><b className="mono select-text">{l.pin||"—"}</b></div>
    </article>
    <article>
      <div className="row"><h2><Monitor/> 本机网络</h2><button className="icon" title="刷新网卡" onClick={()=>{command("refresh");refresh(true);setTimeout(()=>refresh(false),700)}}><RefreshCw className={spin?"animate-spin":""} size={16}/></button></div>
      <div className="adapter">{n?.kind==="Wi-Fi"?<Wifi size={18}/>:<Network size={18}/>}<div className="grow min-w-0"><b>{n?.name||"暂无网络"}</b><p className="truncate">{n?.label||"检查网线或 Wi-Fi"}</p></div>{data.adapters.length>1&&<><ChevronDown size={16}/><select aria-label="选择网卡" value={n?.ip??""} onChange={e=>confirm(("nic "+e.target.value) as `nic ${string}`)}>{data.adapters.map(x=><option key={x.ip} value={x.ip}>{x.name} · {x.ip}</option>)}</select></>}</div>
      <div className="netdata">
      {[["连接地址",l.address],["MAC 地址",n?.mac],["局域网发现",!running?"已暂停":l.discovering?"已开启":"请手动输入地址"]].map(([k,v],i)=><div className="row" key={k}><span>{k}</span><b className={(i<2?"mono select-text ":"")+(i===2&&l.discovering?"good":"")}>{v||"—"}</b>{i<2&&v&&<CopyButton text={v}/>}</div>)}
      </div>
    </article>
  </div>
  <footer className="flex items-center"><LockKeyhole size={14}/><span className="truncate">{l.note||"仅限本地网络"}</span><div className="grow"/><button className="link" onClick={()=>popup("help")}>连接帮助 <ArrowRight size={14}/></button></footer></>}
  {modal&&<div className="backdrop" onClick={()=>popup(null)}><div role="dialog" aria-modal className="dialog" onClick={e=>e.stopPropagation()}>
    <div className="row"><h2>{modal==="boot"?"开机连接 · Windows 登录":modal==="dev"?"开发者功能":modal==="agent"?"允许从手机操作 Codex？":modal==="update"?"版本与更新":modal==="qr"?"扫码配对":modal==="help"?"连接帮助":modal.startsWith("desktop-on ")?"允许这台手机控制电脑？":modal==="renew"?"解除配对？":"断开当前手机？"}</h2><button className="icon" aria-label="关闭" onClick={()=>popup(null)}><X/></button></div>
    {modal==="boot"?<>
      <p>已配对手机可在 Windows 登录前控制本机屏幕和键鼠。电脑前的人也能看到操作。只在自己的电脑和受信局域网使用。</p>
      <h3>1　准备 TightVNC Server</h3>
      <p>首次安装请选择服务模式，保留仅本机回环、关闭 HTTP 和防火墙例外，设置独立的 VNC 访问密码。请勿复用 Windows 密码。</p>
      <button className="btn soft" disabled={!!prefs?.boot?.busy} onClick={()=>command("boot-install")}>打开官方安装向导</button>
      <h3>2　授权此手机</h3>
      <p>{paired&&l.desktopAllowed?"将注册开机任务，启用登录自启，并允许专用和域网络的本地子网访问加密连接。":"请先配对手机，并在电脑设置打开「允许控制」。"}</p>
      {paired&&<label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={phoneOnly} onChange={e=>allowPhone(e.target.checked)}/>公用网络也允许这台手机（{l.bound}）</label>}
      <p role="status">{prefs?.boot?.busy?"正在处理，请查看安装或管理员提示…":prefs?.boot?.error}</p>
      <div className="flex gap-3 justify-end"><button className="btn soft" onClick={()=>popup(null)}>取消</button>
        <button className="btn primary" disabled={!paired||!l.desktopAllowed||prefs?.boot?.busy} onClick={()=>{command(phoneOnly?"boot-phone":"boot-on");popup(null)}}>检测并启用</button></div>
      </>:modal==="dev"?<>
      <div className="prefrow"><div><b>同步剪贴板</b><p>{paired?"控制中双向同步文字，接收安卓图片":"配对后可同步电脑和安卓剪贴板"}</p></div>
      <Switch.Root aria-label="同步剪贴板" className="switch" disabled={!paired} checked={!!l.clipboard} onCheckedChange={v=>command(v?"clipboard-on":"clipboard-off")}><Switch.Thumb className="thumb"/></Switch.Root></div>
      <button className="btn soft" onClick={()=>invoke<boolean>("launch_uu").then(ok=>tokenStatus(ok?"已请求打开 UU 远程":"未找到有效的 UU 远程安装")).catch(()=>tokenStatus("启动失败"))}>打开 UU 远程</button>
       <h3>GitHub Token</h3>
       <p>{data.update?.configured?"已保存令牌，可输入新令牌替换。":"公开更新无需令牌。"} 仅用于 GitHub 更新检查，保存在当前 Windows 账户。</p>
       <input className="tokenInput" type="password" autoComplete="off" placeholder="粘贴只读令牌" maxLength={256} value={token} onChange={e=>changeToken(e.target.value)}/>
       <p role="status">{tokenError}</p>
       <div className="flex gap-3 justify-end"><button className="btn soft" onClick={()=>saveToken("")}>清除</button><button className="btn primary" disabled={!token.trim()} onClick={()=>saveToken(token.trim())}>保存</button></div>
    </>:modal==="agent"?<>
       <p>已配对的手机可使用本机 Codex 账号与额度发起任务，选择只读或项目内编辑。请确认手机可信。此授权对当前手机持续有效，直至手动关闭或撤销控制。</p>
       <div className="flex gap-3 justify-end"><button className="btn soft" onClick={()=>popup(null)}>取消</button><button className="btn primary" onClick={()=>{command("agent-on");popup(null)}}>允许操作</button></div>
    </>:modal==="update"?<>
      <h3>Codex Box 0.10.0</h3><p>{data.update?.label}</p>
      {data.update?.progress!=null&&<progress aria-label="更新进度" value={data.update.progress} max={100}/>}
      <p>启动时自动检查 GitHub 正式版。校验后程序会重启，保留配对。</p>
      <button className="btn primary" disabled={data.update?.busy} onClick={()=>command(data.update?.available?"install-update":"check-update")}>{data.update?.available?"更新并重启":"检查更新"}</button>
      </>:modal==="qr"?<div className="zoom">{payload&&<QRCodeSVG value={payload} size={340} level="M" marginSize={4} fgColor="#101929"/>}<p>仅用自己的手机扫描 · {clock(l.seconds)} 后过期</p></div>:modal.startsWith("desktop-on ")?<>
      <p>信任手机 {l.bound} 后，它可以查看主屏幕、控制键鼠、开启防窥、转播系统声音、锁定及关闭电脑。重启和断线后仍然有效。可从这里或托盘撤销权限。</p>
      <div className="flex gap-3 justify-end"><button className="btn soft" onClick={()=>popup(null)}>取消</button><button className="btn primary" onClick={()=>{command(modal);popup(null)}}>信任并允许控制</button></div></>:modal==="help"?<>
      <h3>手机搜不到电脑</h3><p>使用最新安卓端。手机与电脑应在同一子网，避开访客 Wi-Fi。可扫码或手动输入下方地址，跳过搜索。</p>
      <div className="adapter mono select-text">{l.address||"请先开启服务"}{l.address&&<CopyButton text={l.address}/>}</div>
      <h3>输入地址后仍无法连接</h3><p>检查路由器的设备隔离和 Windows 防火墙。查看上方地址末尾的端口（48521 或 48522），连接使用 TCP，搜索使用同端口 UDP。只在可信局域网放行本应用。</p>
      <h3>连接口令和指纹</h3><p>扫码会自动校验证书。手动连接请输入 8 位口令，确认四组指纹一致。请勿分享配对二维码。</p>
      <h3>电脑控制</h3><p>先在电脑信任并允许控制，再进入手机的「电脑控制」。若已提示未授权，请退出控制页后再进入。会记住此手机，直到主动撤销。防窥时本机按 Ctrl + Alt + F11 恢复显示。</p>
      <h3>轻量模式</h3><p>开启时会立即收起面板并释放界面进程，最小化或关闭时也会释放。连接仍然保留，单击托盘图标即可重新打开。</p>
      </>:<><p>{modal==="renew"?"删除信任记录并停止远程控制，下次需重新配对。":"本次连接会断开，原配对保持有效。"}</p>
      <div className="flex gap-3 justify-end"><button className="btn soft" onClick={()=>popup(null)}>取消</button><button className={modal==="renew"?"btn stop":"btn primary"} onClick={()=>{command(modal==="renew"?"unpair":modal);popup(null);if(modal==="renew")page(false)}}>{modal==="renew"?"确认解除配对":"确认断开"}</button></div></>}
  </div></div>}
 </main>
}
createRoot(document.getElementById("root")!).render(<App/>)
