package box.mobile

import android.animation.*
import android.app.Activity
import android.app.Dialog
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.*
import android.net.Uri
import android.os.Build
import android.view.*
import android.widget.*

// The host APK owns the Activity and navigation. Only these adapters touch its private model.
private fun Activity.host(name: String): Class<*> = Class.forName("cn.elaina.codexbox." + name)
private fun Activity.call(owner: String, name: String): Any? =
    host(owner).getDeclaredMethod(name).apply { isAccessible = true }.invoke(this)
private fun Activity.main(name: String) = call("MainActivity", name)
internal fun Activity.prefs() = getSharedPreferences("appearance", 0)
private val easeOut = Motion.ENTER
private val easeIn = Motion.PRESS

private class Surface(val a: Activity) {
    val night = Sheet.dark(a)
    val ink = Sheet.color(a, "Text", Color.BLACK)
    val muted = Sheet.color(a, "Second", Color.GRAY)
    val card = Sheet.color(a, "Card", Color.WHITE)
    val soft = Sheet.color(a, "Control", 0xfff1f2f6.toInt())
    val accent = Sheet.color(a, "Blue", Sheet.BLUE)
    val blue = if (night) 0xff347ff7.toInt() else 0xff2475ed.toInt()
    val red = if (night) 0xffff737b.toInt() else 0xffcf303f.toInt()
    fun dp(n: Int) = Sheet.dp(a,n)
    fun text(label: String, size: Int=15, color: Int=ink, medium: Boolean=false) =
        Sheet.text(a,label,size,color,medium)
    fun column() = LinearLayout(a).apply { orientation=LinearLayout.VERTICAL }
    fun line() = LinearLayout(a).apply { gravity=Gravity.CENTER_VERTICAL }
    fun LinearLayout.append(v: View, margin: Int=0) = Sheet.add(a,this,v,margin)
    fun LinearLayout.flex(v: View) = addView(v,LinearLayout.LayoutParams(0,-2,1f))
    fun View.pad(h: Int, v: Int) = setPadding(dp(h),dp(v),dp(h),dp(v))
    fun View.tap(action: ()->Unit) {
        isFocusable=true
        setOnClickListener { action() }
        setOnTouchListener { v,e ->
            val down=e.actionMasked==MotionEvent.ACTION_DOWN
            if (down || e.actionMasked==MotionEvent.ACTION_CANCEL || e.actionMasked==MotionEvent.ACTION_UP) {
                val scale=if(down) .973f else 1f
                v.animate().scaleX(scale).scaleY(scale).setDuration(if(down) 85 else 205)
                    .setInterpolator(if(down) easeIn else easeOut).start()
            }
            false
        }
    }
    fun group(page: LinearLayout,label: String):LinearLayout {
        page.append(text(label,13,muted,true).apply { pad(12,0) },22)
        return column().apply {
            background=Sheet.round(a,card,24)
            clipToOutline=true
            page.append(this,9)
        }
    }
    fun row(parent: LinearLayout,label: String,value: String="",danger: Boolean=false,
            badge:Boolean=false,extra:View?=null,click:()->Unit) {
        if(parent.childCount>0) parent.addView(View(a).apply { setBackgroundColor((ink and 0xffffff) or 0x14000000) },
            LinearLayout.LayoutParams(-1,dp(1)).apply { marginStart=dp(18);marginEnd=dp(18) })
        val item=line()
        item.minimumHeight=dp(62)
        item.pad(19,6)
        item.flex(text(label,16,if(danger)red else ink,true))
        if(extra!=null) item.addView(extra)
        else {
            val end=text(value,14,muted)
            if(badge) version(end)
            item.addView(end)
            if(!danger) item.addView(text("  ›",22,muted))
        }
        item.tap(click)
        parent.append(item)
    }
    fun version(t:TextView) {
        t.minHeight=dp(48)
        t.gravity=Gravity.CENTER
        t.pad(6,0)
        t.contentDescription="检查更新，当前版本 "+t.text
        Updater.bind(a,t)
    }
    fun style(t:TextView,active:Boolean,cancel:Boolean=false,animate:Boolean=false) {
        val fill=if(active)blue else soft
        val fg=if(active)Color.WHITE else if(cancel)red else ink
        val prev=t.isSelected
        t.isSelected=active
        t.setTextColor(fg)
        val shape=Sheet.round(a,fill,24)
        t.background=RippleDrawable(ColorStateList.valueOf(0x22000000),shape,null)
        if(animate && prev!=active) ValueAnimator.ofArgb(if(prev)blue else soft,fill).apply {
            duration=175;interpolator=easeOut
            addUpdateListener { shape.setColor(it.animatedValue as Int) }
            start()
        }
    }
    fun button(label:String,selected:Boolean=false,action:()->Unit) =
        Sheet.pill(a,label,soft,ink).apply {
            minHeight=dp(49)
            style(this,selected,label=="取消")
            tap(action)
        }
    fun caption(parent:LinearLayout,label:String) = parent.append(text(label,13,muted,true).apply { pad(6,0) },18)

    // One scroll container keeps the last action reachable with large fonts and in landscape.
    fun sheet(title:String, body:(Dialog, LinearLayout)->Unit):Dialog {
        val d=Dialog(a,android.R.style.Theme_Material_NoActionBar)
        val w=d.window!!
        w.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        w.setGravity(Gravity.BOTTOM)
        w.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        w.setDimAmount(if(night).53f else .35f)
        w.setWindowAnimations(0)
        val glass=a.prefs().getString("finish","LIQUID")!="PLAIN"
        val blur=glass && Build.VERSION.SDK_INT>=31 && a.windowManager.isCrossWindowBlurEnabled
        val root=column()
        root.pad(12,12)
        val shell=column()
        val tint=(card and 0xffffff) or (if(blur)0xf8000000.toInt() else Color.BLACK)
        shell.background=Sheet.round(a,tint,30).apply { setStroke(dp(1),if(night)0x20ffffff else 0x70ffffff) }
        shell.clipToOutline=true
        val container=column()
        container.pad(20,18)
        container.addView(View(a).apply { background=Sheet.round(a,0x40858a96,3) },
            LinearLayout.LayoutParams(dp(34),dp(4)).apply {gravity=Gravity.CENTER_HORIZONTAL})
        if(title.isNotEmpty())container.append(text(title,21,ink,true).apply {gravity=Gravity.CENTER},15)
        body(d,container)
        val scroll=ScrollView(a).apply {
            isVerticalScrollBarEnabled=title=="隐私模式"
            if(isVerticalScrollBarEnabled){
                isScrollbarFadingEnabled=false
                scrollBarStyle=View.SCROLLBARS_INSIDE_INSET
                if(Build.VERSION.SDK_INT>=29){
                    verticalScrollbarThumbDrawable=Sheet.round(a,0x819097a6.toInt(),4)
                    scrollBarSize=dp(4)
                }
            }
            addView(container)
        }
        shell.append(scroll)
        root.append(shell)
        d.setContentView(root)
        d.setCanceledOnTouchOutside(true)
        w.setLayout(minOf(dp(500),a.resources.displayMetrics.widthPixels),-2)
        if(blur){
            w.setBackgroundDrawable(Sheet.round(a,Color.TRANSPARENT,30))
            w.setBackgroundBlurRadius(dp(22))
        }
        d.show()
        shell.translationY=dp(35).toFloat()
        shell.alpha=0f
        shell.animate().translationY(0f).alpha(1f).setInterpolator(easeOut).setDuration(280).start()
        return d
    }
    fun cancel(d:Dialog,p:LinearLayout) = p.append(button("取消"){ d.dismiss() },16)
    fun intervalText(v:Int) = if(v<60) "$v 秒" else (v/60).toString()+" 分钟"
    fun intervals(active:Int) = sheet("刷新间隔"){d,p->
        p.append(text("仅在前台刷新，多账号依次同步",14,muted).apply {gravity=Gravity.CENTER},9)
        for(value in Remote.intervals()){
            p.append(button(intervalText(value),value==active){
                d.dismiss()
                a.host("AccountsActivity").getDeclaredMethod("changeInterval",Integer.TYPE)
                    .apply {isAccessible=true}.invoke(a,value)
            },9)
        }
        cancel(d,p)
    }
    val modes=listOf("跟随系统","浅色","深色","莫奈取色")
    val finishes=linkedMapOf("LIQUID" to "液态玻璃","FROST" to "高斯磨砂","PLAIN" to "关闭")
    fun mode() = if(a.prefs().getBoolean("monet",false)&&Build.VERSION.SDK_INT>=31)3
        else a.prefs().getInt("mode",0).coerceIn(0,2)
    fun colors() = sheet("颜色模式"){d,p->
        modes.forEachIndexed { i,label->
            val item=button(label,i==mode()){
                a.prefs().edit().putInt("mode",if(i==3)0 else i).putBoolean("monet",i==3).apply()
                d.dismiss();a.main("render")
            }
            if(i==3 && Build.VERSION.SDK_INT<31){
                item.text="莫奈取色 · 需要 Android 12";item.isEnabled=false;item.alpha=.52f
            }
            p.append(item,10)
        }
        cancel(d,p)
    }
    fun glass(active:String) = sheet("玻璃效果"){d,p->
        var selected=active
        val controls=column()
        val buttons=mutableMapOf<String,TextView>()
        for((key,label) in finishes){
            val choice=button(label,key==active){
                selected=key
                buttons.forEach { (k,v)->style(v,k==key,animate=true) }
                controls.visibility=if(key=="LIQUID") View.VISIBLE else View.GONE
            }
            buttons[key]=choice
            p.append(choice,9)
        }
        val clarity=a.prefs().getInt("dockClarity",85)
        val meter=line()
        val value=text("$clarity%",14,accent,true)
        meter.flex(text("底栏通透度",15,ink,true));meter.addView(value)
        controls.append(meter,20)
        val seek=SeekBar(a).apply {
            max=100;progress=clarity
            contentDescription="底栏通透度"
            thumbTintList=ColorStateList.valueOf(accent)
            progressTintList=ColorStateList.valueOf(accent)
            setOnSeekBarChangeListener(object:SeekBar.OnSeekBarChangeListener{
                override fun onProgressChanged(bar:SeekBar,n:Int,user:Boolean){value.text="$n%"}
                override fun onStartTrackingTouch(bar:SeekBar){}
                override fun onStopTrackingTouch(bar:SeekBar){}
            })
        }
        controls.append(seek,10)
        controls.visibility=if(active=="LIQUID") View.VISIBLE else View.GONE
        p.append(controls)
        val foot=line()
        foot.flex(button("取消"){d.dismiss()})
        foot.addView(Space(a),dp(10),1)
        foot.flex(button("完成"){a.prefs().edit().putString("finish",selected).putInt("dockClarity",seek.progress).apply()
            d.dismiss();a.main("render")}.apply{setTextColor(accent)})
        p.append(foot,20)
    }
    fun settings(){
        val page=a.host("MainActivity").getDeclaredField("page").apply {isAccessible=true}.get(a) as LinearLayout
        val model=a.call("AccountsActivity","getModel")!!
        val count=(model.javaClass.getMethod("getCards").invoke(model) as List<*>).size
        val seconds=model.javaClass.getMethod("getSeconds").invoke(model) as Int
        val sync=group(page,"账号与同步")
        row(sync,"账号管理","$count 个账号"){a.main("addMenu")}
        row(sync,"刷新间隔",intervalText(seconds)){intervals(seconds)}
        val look=group(page,"外观")
        row(look,"颜色模式",modes[mode()]){colors()}
        val finish=(a.call("ConsoleActivity","getFinishStyle") as Enum<*>).name
        row(look,"玻璃效果",finishes[finish]?:"液态玻璃"){glass(finish)}
        val hidden=SoftSwitch(a,a.prefs().getBoolean("private",false)){
            a.prefs().edit().putBoolean("private",it).apply()
        }.apply { contentDescription="隐藏邮箱" }
        row(look,"隐藏邮箱",extra=hidden){hidden.toggle()}
        val other=group(page,"数据与隐私")
        row(other,"关于 Codex Box",versionName(),badge=true){about()}
        if(a.prefs().getBoolean("developerMode",false))row(other,"开发者模式","已开启"){developer()}
        row(other,"清除本机账号",danger=true){a.main("askWipe")}
    }
    fun developer() = sheet("开发者模式"){dialog,p->
        val route=SoftSwitch(a,a.prefs().getBoolean("lanWifi",false)){
            a.prefs().edit().putBoolean("lanWifi",it).apply()
            Remote.show(a,"重新连接电脑后生效")
        }.apply{ contentDescription="局域网直连" }
        row(p,"局域网直连",extra=route){route.toggle()}
        p.append(text("遥控和发现优先走 Wi-Fi，账号查询沿用系统网络。VPN 禁止直连时需允许访问局域网。",13,muted),2)
        row(p,"启动电脑上的 UU 远程"){
            if(!Link.online())Remote.show(a,"请先连接已授权的电脑")
            else Link.call("box/launchUU",Remote.args()){reply->
                Remote.show(a,when{
                    reply==null->"请检查连接并更新电脑端"
                    reply.optBoolean("accepted")->"已请求启动 UU 远程"
                    !reply.optBoolean("allowed")->"请确认允许控制，稍后重试"
                    else->"未找到有效的网易签名 UU 远程安装"
                })
            }
        }
        val clip=SoftSwitch(a,a.prefs().getBoolean("clipSync",true)){
            a.prefs().edit().putBoolean("clipSync",it).apply()
        }.apply{ contentDescription="同步剪贴板" }
        row(p,"同步剪贴板",extra=clip){clip.toggle()}
        p.append(text("需在电脑开发者功能同时开启。只在控制画面有焦点时同步，支持双向文字和发送图片到电脑。",13,muted),2)
        row(p,"GitHub Token",if(Updater.configured(a))"已配置" else "未设置"){
            dialog.dismiss()
            sheet("自定义 GitHub Token"){d,box->
                box.append(text("仅用于 GitHub 更新，可选。公开下载无需令牌。",14,muted),12)
                val entry=EditText(a).apply {
                    inputType=android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD
                    hint="GitHub 只读令牌";setTextColor(ink);setHintTextColor(muted)
                    isSingleLine=true;isSaveEnabled=false
                    if(Build.VERSION.SDK_INT>=26)importantForAutofill=View.IMPORTANT_FOR_AUTOFILL_NO
                }
                box.append(entry,14)
                fun store(value:String){
                    if(Updater.token(a,value)){entry.text.clear();d.dismiss()}
                    else entry.error="请检查令牌或系统密钥库"
                }
                box.append(button("保存",true){
                    val value=entry.text.toString().trim()
                    if(value.isEmpty())entry.error="请输入令牌" else store(value)
                },14)
                if(Updater.configured(a))box.append(button("清除令牌"){store("")},8)
                box.append(button("取消"){d.dismiss()},8)
            }
        }
        row(p,"调试选项"){dialog.dismiss();a.main("developerTools")}
        p.append(button("取消"){dialog.dismiss()},12)
    }
    fun versionName() = a.packageManager.getPackageInfo(a.packageName,0).versionName ?: ""
    fun about() = sheet(""){d,p->
        p.addView(ImageView(a).apply {
            setImageDrawable(a.applicationInfo.loadIcon(a.packageManager))
            contentDescription="Codex Box 图标"
            tap { Confetti(this).start() }
        },
            LinearLayout.LayoutParams(dp(68),dp(68)).apply {gravity=Gravity.CENTER_HORIZONTAL;topMargin=dp(22)})
        var taps=0
        var previousTap=0L
        var tip:Toast?=null
        p.append(text("Codex Box",24,ink,true).apply {
            gravity=Gravity.CENTER
            tap {
                val now=android.os.SystemClock.elapsedRealtime()
                if(now-previousTap>1400L)taps=0
                previousTap=now;taps++
                tip?.cancel()
                if(taps in 3..4)tip=Toast.makeText(a,"再点击"+(5-taps)+"次",Toast.LENGTH_SHORT).also{it.show()}
                if(taps==5){a.prefs().edit().putBoolean("developerMode",true).apply()
                d.dismiss();a.main("render");developer()} }
        },10)
        p.append(text("查看 Codex 额度与对话，远程控制电脑",14,muted).apply {gravity=Gravity.CENTER},6)
        val info=column()
        row(info,"作者","XM114514"){browse("https://github.com/XM114514")}
        row(info,"GitHub","XM114514/Codex-Box"){browse("https://github.com/XM114514/Codex-Box")}
        row(info,"版本",versionName(),badge=true){Updater.manual(a)}
        p.append(info,16)
        p.append(button("关闭"){d.dismiss()},10)
    }
    fun browse(url:String){
        try{a.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))}catch(_:Exception){Remote.show(a,"无法打开浏览器")}
    }
    fun privacy() = sheet("隐私模式"){d,p->
        val demo=Remote.field("previewHost").getBoolean(a)
        val epoch=Link.epoch()
        var previewSound=false
        var previewMode="normal"
        val waiting=text("",13,muted).apply {gravity=Gravity.CENTER}
        val monitor=Remote.field("panelMode")
        fun mode()=if(demo)previewMode else monitor.get(a) as? String ?: "normal"
        caption(p,"声音")
        val sound=button("仅控制端播放声音",!demo && Remote.audible()){
            if(demo)previewSound=!previewSound
            else if(Link.online())Remote.toggleSound(a,TextView(a))
        }
        p.append(sound,8)
        caption(p,"显示")
        val buttons=linkedMapOf<String,TextView>()
        for((key,name) in listOf("displayOff" to "关闭显示器","privacyScreen" to "隐私屏保")){
            val item=button(name,key==mode()){
                val next=PrivacyChoice.next(mode(),key)
                if(demo)previewMode=next
                else if(!Remote.control(a,next))Remote.show(a,"请先连接电脑")
            }
            buttons[key]=item
            p.append(item,8)
        }
        caption(p,"退出控制后")
        val exit=column()
        for((key,label) in listOf("exitMute" to "受控端静音","exitLock" to "锁定受控端")){
            lateinit var item:TextView
            item=button(label,!demo&&a.prefs().getBoolean(key,false)){
                val next=!item.isSelected
                style(item,next,animate=true)
                if(!demo){a.prefs().edit().putBoolean(key,next).apply();Link.exitChanged()}
            }
            exit.append(item,8)
        }
        p.append(exit,4)
        p.append(waiting,12)
        cancel(d,p)
        if(!demo&&Link.online())Remote.sync(a)
        val listener=object:Runnable {
            override fun run(){
                if(!d.isShowing)return
                if(a.isDestroyed||a.isFinishing||(!demo && epoch!=Link.epoch())){d.dismiss();return}
                val active=mode()
                val playing=if(demo)previewSound else Remote.audible()
                if(playing!=sound.isSelected)style(sound,playing,animate=true)
                sound.isEnabled=demo||!Remote.startingSound()
                val busy=!demo&&Remote.changing()
                buttons.forEach { (key,item)->
                    if(item.isSelected!=(key==active))style(item,key==active,animate=true)
                    item.isEnabled=!busy
                }
                val info=when{
                    demo -> "示例预览"
                    busy -> "等待电脑确认显示状态…"
                    Remote.startingSound() || (Remote.playing() && !Remote.audible()) -> "正在连接声音…"
                    else -> "新版电脑端断线后保持显示设置，点已选项或在电脑按 Ctrl + Alt + F11 恢复。熄屏需单屏 DDC/CI。\n声音需进入电脑控制。退出或连接中断后执行所选操作。"
                }
                if(waiting.text!=info)waiting.text=info
                p.postDelayed(this,120)
            }
        }
        d.setOnShowListener { listener.run() }
        d.setOnDismissListener { p.removeCallbacks(listener) }
    }
}

internal object Mobile {
    @JvmStatic fun settings(a: Activity){ Surface(a).settings() }
    @JvmStatic fun privacy(a: Activity){ Surface(a).privacy() }
    @JvmStatic fun about(a: Activity){ Surface(a).about() }

    @JvmStatic fun offer(a:Activity,installed:String,next:String,mutedFlag:Boolean,callback:Updater.Mute,install:Runnable){
        with(Surface(a)){
            sheet("发现新版本 "+next){d,p->
                p.append(text("当前版本 "+installed,14,this.muted).apply { gravity=Gravity.CENTER },8)
                val opt=CheckBox(a).apply{
                    text="不再提醒"
                    textSize=15f
                    setTextColor(ink)
                    buttonTintList=ColorStateList.valueOf(accent)
                    isChecked=mutedFlag
                    setOnCheckedChangeListener { _,checked->callback.set(checked) }
                }
                p.append(opt,14)
                p.append(text("更新本机应用后恢复提醒。仍可点击版本号更新。",13,this.muted),4)
                val actions=line()
                actions.flex(button("不更新"){d.dismiss()})
                actions.addView(Space(a),dp(10),1)
                actions.flex(button("更新",true){d.dismiss();install.run()})
                p.append(actions,20)
            }
        }
    }

    @JvmStatic fun palette(a:Activity,pal:Any){
        if(Build.VERSION.SDK_INT<31 || !a.prefs().getBoolean("monet",false))return
        val night=pal.javaClass.getMethod("getNight").invoke(pal) as Boolean
        fun put(name:String,light:Int,dark:Int){
            pal.javaClass.getDeclaredField(name).apply {isAccessible=true}
                .setInt(pal,a.getColor(if(night)dark else light))
        }
        put("primary",android.R.color.system_accent1_600,android.R.color.system_accent1_300)
        put("blue",android.R.color.system_accent1_600,android.R.color.system_accent1_200)
        put("ice",android.R.color.system_accent1_50,android.R.color.system_accent1_800)
        put("surface",android.R.color.system_neutral1_50,android.R.color.system_neutral1_1000)
        put("card",android.R.color.system_neutral1_0,android.R.color.system_neutral1_900)
        put("control",android.R.color.system_neutral2_100,android.R.color.system_neutral2_800)
        put("line",android.R.color.system_neutral2_100,android.R.color.system_neutral2_800)
        put("text",android.R.color.system_neutral1_900,android.R.color.system_neutral1_50)
        put("second",android.R.color.system_neutral2_600,android.R.color.system_neutral2_300)
    }

    private val spinning=java.util.WeakHashMap<View,Boolean>()

    // Both the remote page and the desktop command drawer reach this same final gate.
    @JvmStatic fun shutdown(demo:Boolean,a:Activity,computer:Any?,action:Any){
        val epoch=Link.epoch()
        if(!demo&&!Link.online())return
        with(Surface(a)){
            sheet("确定要关机吗？"){d,p->
                val name=if(demo)"离线示例" else Link.label(a)
                val message=if(demo)"仅演示，不会关闭电脑。" else "关机将立即断开控制，未保存的文件可能丢失。"
                p.append(text(name+"\n"+message,15,muted).apply{gravity=Gravity.CENTER},16)
                var used=false
                val confirm=button("确认关机"){
                    if(used)return@button
                    used=true
                    d.dismiss()
                    if(demo){Remote.show(a,"示例操作已结束");return@button}
                    val peer=Remote.field("link").get(a)
                    if(epoch!=Link.epoch()||!Link.online()||computer==null||
                        peer.javaClass.getMethod("getComputer").invoke(peer)!==computer){
                        Remote.show(a,"连接已更改，请重新确认")
                        return@button
                    }
                    try{
                        val submit=Remote.base().getDeclaredMethod("doControl\$submit",Boolean::class.javaPrimitiveType,
                            Remote.base(),a.host("Computer"),a.host("HostAction"))
                        submit.isAccessible=true
                        submit.invoke(null,false,a,computer,action)
                    }catch(_:Exception){Remote.show(a,"未能提交关机请求")}
                }
                confirm.setTextColor(Color.WHITE)
                confirm.background=Sheet.round(a,red,25)
                p.append(confirm,22)
                p.append(button("返回"){d.dismiss()},10)
            }
        }
    }

    @JvmStatic fun spin(a:Activity){
        val views=ArrayList<View>()
        a.window.decorView.findViewsWithText(views,"刷新全部账号",View.FIND_VIEWS_WITH_CONTENT_DESCRIPTION)
        val icon=views.firstOrNull()?:return
        if(spinning.containsKey(icon))return
        val active=a.host("AccountsActivity").getDeclaredField("activeId").apply { isAccessible=true }
        fun turn(index:Int){
            if(!icon.isAttachedToWindow)return
            val spin=ObjectAnimator.ofFloat(icon,View.ROTATION,0f,360f)
            spinning[icon]=true
            spin.duration=680
            spin.interpolator=android.view.animation.LinearInterpolator()
            spin.addListener(object:AnimatorListenerAdapter(){
                override fun onAnimationEnd(animation:Animator){
                    icon.rotation=0f
                    spinning.remove(icon)
                    if(index<20 && active.get(a)!=null && ValueAnimator.areAnimatorsEnabled())turn(index+1)
                }
            })
            spin.start()
        }
        turn(1)
    }
}
