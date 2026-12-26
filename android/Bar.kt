package box.mobile

import android.app.Activity
import android.graphics.*
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.view.*
import android.widget.*

/** Share the real dock's glass pass. The title, refresh and account controls sit outside the sampled view. */
internal class Bar(private val a:Activity) : FrameLayout(a) {
    private fun dp(v:Int) = Sheet.dp(a,v)
    private val dark=Sheet.dark(a)
    private val surface=Sheet.color(a,"Surface",if(dark)Color.BLACK else Color.WHITE)
    private val card=Sheet.color(a,"Card",if(dark)0xff242429.toInt() else Color.WHITE)
    private val rim=GradientDrawable()
    private val blend=ArgbEvaluatorCompat()
    private var clarity=85
    private var liquid=false
    private var plain=false
    private var phase=-1
    val radius get()=minOf(height/2f,dp(32).toFloat())
    private var filter: BarFilter?=null

    // Only the fill and elevation animate on scroll. Layout and tap targets stay stable.
    private fun shade(y:Int){
        val progress=(y*100/dp(30)).coerceIn(0,100)
        if(progress==phase)return
        phase=progress
        val t=progress/100f
        val maxAlpha=when {
            plain||Build.VERSION.SDK_INT<31 -> 255
            liquid -> 236-clarity*115/100
            else -> 219
        }
        val color=blend.mix(surface,card,t)
        rim.setColor((color and 0xffffff) or ((255+(maxAlpha-255)*t).toInt() shl 24))
        rim.setStroke(dp(1),Color.argb(((if(dark)34 else 162)*t).toInt(),255,255,255))
        elevation=if(plain)0f else dp(5)*t
    }
    private class ArgbEvaluatorCompat {
        fun mix(x:Int,y:Int,t:Float):Int{
            fun lerp(a:Int,b:Int)=(a+(b-a)*t).toInt()
            return Color.rgb(lerp(Color.red(x),Color.red(y)),lerp(Color.green(x),Color.green(y)),lerp(Color.blue(x),Color.blue(y)))
        }
    }

    companion object {
        @JvmStatic fun attach(a:Activity){
            val page=a.javaClass.getDeclaredField("page").apply {isAccessible=true}.get(a) as? LinearLayout ?:return
            val scroll=page.parent as? ScrollView ?:return
            val dock=a.javaClass.getDeclaredField("dock").apply {isAccessible=true}.get(a) as? View ?:return
            val stage=dock.parent as? FrameLayout ?:return
            val row=page.getChildAt(0) as? LinearLayout ?:return
            // In account preview, replay the same feedback without making any account requests.
            if(a.javaClass.getDeclaredField("tab").apply {isAccessible=true}.getInt(a)==0 &&
                a.javaClass.getDeclaredField("demo").apply {isAccessible=true}.getBoolean(a)){
                val make=Remote.base().getDeclaredMethod("actionIcon",String::class.java,String::class.java,
                    Boolean::class.javaPrimitiveType,kotlin.jvm.functions.Function0::class.java)
                make.isAccessible=true
                val refresh:()->Unit={Mobile.spin(a)}
                val icon=make.invoke(a,"refresh","刷新全部账号",false,refresh) as View
                val size=Sheet.dp(a,44)
                row.addView(icon,1,LinearLayout.LayoutParams(size,size).apply { marginEnd=Sheet.dp(a,8) })
            }
            val bar=Bar(a)
            val mode=(Remote.base().getDeclaredMethod("getFinishStyle").apply {isAccessible=true}
                .invoke(a) as Enum<*>).name
            bar.liquid=mode=="LIQUID"
            bar.plain=mode=="PLAIN"
            bar.clarity=a.prefs().getInt("dockClarity",85).coerceIn(0,100)
            for(i in stage.childCount-1 downTo 0)if(stage.getChildAt(i) is Bar)stage.removeViewAt(i)
            val gap=Space(a)
            val offset=bar.dp(10)
            val margin=maxOf(offset,page.paddingLeft-bar.dp(6))
            page.removeViewAt(0)
            page.addView(gap,0,LinearLayout.LayoutParams(-1,bar.dp(54)))
            row.setPadding(bar.dp(12),bar.dp(6),bar.dp(7),bar.dp(6))
            bar.addView(row,LayoutParams(-1,-2,Gravity.CENTER_VERTICAL))
            bar.minimumHeight=bar.dp(58)
            bar.background=bar.rim
            bar.isClickable=true
            bar.setOnClickListener { scroll.smoothScrollTo(0,0) }
            bar.addOnLayoutChangeListener { _,_,_,_,_,_,_,_,_ ->
                bar.rim.cornerRadius=bar.radius
                val h=(bar.bottom+bar.dp(5)-page.paddingTop).coerceAtLeast(0)
                if(gap.layoutParams.height!=h)gap.layoutParams=gap.layoutParams.apply {height=h}
            }
            stage.addView(bar,stage.indexOfChild(dock),LayoutParams(-1,-2,Gravity.TOP).apply{
                setMargins(margin,offset,margin,0)
            })
            bar.shade(scroll.scrollY)
            scroll.setOnScrollChangeListener { _,_,y,_,_->bar.shade(y) }
        }
        // Called only from API 31+ GlassContent.dispatchDraw, before drawing the dock.
        @JvmStatic fun backdrop(host:View,canvas:Canvas,source:Any){
            val frame=host.parent as? FrameLayout ?:return
            for(index in 0 until frame.childCount){
                val bar=frame.getChildAt(index) as? Bar ?:continue
                if(bar.width==0 || bar.phase<=0 || bar.plain)return
                if(Build.VERSION.SDK_INT>=31){
                    val optics=bar.filter?:BarFilter(host,bar.liquid).also {bar.filter=it}
                    optics.draw(bar,canvas,source as RenderNode)
                }
                return
            }
        }
    }
}

private class BarFilter(host:View,liquid:Boolean) {
    private val bounds=RectF()
    private val mask=Path()
    private val d=host.resources.displayMetrics.density
    private val blur=RenderNode("Top glass").apply {
        setRenderEffect(RenderEffect.createBlurEffect(12*d,12*d,Shader.TileMode.CLAMP))
    }
    private val refraction=if(liquid&&Build.VERSION.SDK_INT>=33)runCatching {
        host.javaClass.getDeclaredField("refraction").apply{isAccessible=true}.get(host)
    }.getOrNull() else null
    private var bend=refraction?.javaClass?.methods?.firstOrNull {it.name=="paint"&&it.parameterCount==7}
    private val light=PointF(.28f,.1f)

    fun draw(bar:Bar,c:Canvas,node:RenderNode){
        bounds.set(bar.left.toFloat(),bar.top.toFloat(),bar.right.toFloat(),bar.bottom.toFloat())
        val restore=c.save()
        try{
            mask.rewind()
            mask.addRoundRect(bounds,bar.radius,bar.radius,Path.Direction.CW)
            c.clipPath(mask)
            if(bend!=null){
                try{
                    bend!!.invoke(refraction,c,node,24,bounds,bar.radius,light,false)
                    return
                }catch(_:Exception){bend=null}
            }
            blur.setPosition(0,0,node.width,minOf(node.height,bar.bottom+(32*d).toInt()))
            val rec=blur.beginRecording()
            try{ rec.drawRenderNode(node) }finally{ blur.endRecording() }
            c.drawRenderNode(blur)
        }finally{c.restoreToCount(restore)}
    }
}
