package box.mobile

import android.animation.*
import android.app.Activity
import android.graphics.*
import android.graphics.drawable.Drawable
import android.view.View
import android.widget.CompoundButton
import kotlin.math.*
import kotlin.random.Random

/** A 54 x 31 dp track inside a 48 dp touch target. */
internal class SoftSwitch(a:Activity,initial:Boolean,changed:(Boolean)->Unit):CompoundButton(a) {
    private val d=resources.displayMetrics.density
    private val off=if(Sheet.dark(a))0xff43454a.toInt() else 0xffe6e6e6.toInt()
    private val brush=Paint(Paint.ANTI_ALIAS_FLAG)
    private var fraction=if(initial)1f else 0f
    private var transition:ValueAnimator?=null
    init {
        buttonDrawable=null
        background=null
        isChecked=initial
        isClickable=true
        isFocusable=true
        setOnCheckedChangeListener { _,v->
            transition?.cancel()
            transition=ValueAnimator.ofFloat(fraction,if(v)1f else 0f).also {
                it.duration=225;it.interpolator=Motion.ENTER
                it.addUpdateListener {anim->fraction=anim.animatedValue as Float;invalidate()}
                it.start()
            }
            changed(v)
        }
    }
    override fun getAccessibilityClassName():CharSequence="android.widget.Switch"
    override fun onMeasure(w:Int,h:Int){
        setMeasuredDimension(View.resolveSize((54*d).roundToInt(),w),View.resolveSize((48*d).roundToInt(),h))
    }
    override fun onDraw(c:Canvas){
        val cy=height*.5f
        val radius=15.5f*d
        brush.color=ArgbEvaluator().evaluate(fraction,off,0xff377fff.toInt()) as Int
        c.drawRoundRect(0f,cy-radius,width.toFloat(),cy+radius,radius,radius,brush)
        val pos=if(layoutDirection==LAYOUT_DIRECTION_RTL)1f-fraction else fraction
        brush.color=Color.WHITE
        c.drawCircle(radius+(width-2*radius)*pos,cy,(if(isPressed)11.5f else 11f)*d,brush)
    }
}

internal class Confetti(private val icon:View):Drawable() {
    private val d=icon.resources.displayMetrics.density
    private val ink=Paint(Paint.ANTI_ALIAS_FLAG).apply {textAlign=Paint.Align.CENTER}
    private val glyphs=arrayOf("✨","🎉","🫧","💙","🚀","⭐","🌈","🥳","🪄","🦋")
    private class Particle(val glyph:String,val vx:Float,val vy:Float,val scale:Float,val spin:Float)
    private val items=List(21){ i->
        val angle=(i+.2f*Random.nextFloat())*(2*PI/21)
        val speed=Random.nextInt(80,198)
        Particle(glyphs.random(),cos(angle).toFloat()*speed,sin(angle).toFloat()*speed-48,
            Random.nextInt(16,30)*d,Random.nextInt(-96,96).toFloat())
    }
    private var t=0f
    fun start(){
        val target=icon.rootView
        val loc=IntArray(2);val origin=IntArray(2)
        icon.getLocationInWindow(loc);target.getLocationInWindow(origin)
        val x=loc[0]-origin[0]+icon.width/2
        val y=loc[1]-origin[1]+icon.height/2
        setBounds(x-target.width,y-target.height,x+target.width,y+target.height)
        target.overlay.add(this)
        icon.animate().cancel()
        icon.scaleX=.84f;icon.scaleY=.84f
        icon.animate().scaleX(1f).scaleY(1f).setDuration(320).setInterpolator(Motion.ENTER).start()
        ValueAnimator.ofFloat(0f,1f).apply {
            duration=1070
            interpolator=android.view.animation.LinearInterpolator()
            addUpdateListener {t=it.animatedValue as Float;this@Confetti.invalidateSelf()}
            addListener(object:AnimatorListenerAdapter(){
                override fun onAnimationEnd(animation:Animator){ target.overlay.remove(this@Confetti) }
            })
            start()
        }
    }
    override fun draw(canvas:Canvas){
        val distance=1-(1-t)*(1-t)
        ink.alpha=(255f*min(1f,(1-t)*2)).roundToInt()
        for(p in items){
            val x=bounds.exactCenterX()+p.vx*distance*d
            val y=bounds.exactCenterY()+(p.vy*distance+138*t*t)*d
            ink.textSize=p.scale*min(1f,.5f+t*5)
            canvas.save()
            canvas.rotate(p.spin*t,x,y)
            canvas.drawText(p.glyph,x,y+ink.textSize*.33f,ink)
            canvas.restore()
        }
    }
    override fun setAlpha(alpha:Int){ink.alpha=alpha}
    override fun setColorFilter(filter:ColorFilter?){ink.colorFilter=filter}
    @Deprecated("Android drawable") override fun getOpacity():Int=PixelFormat.TRANSLUCENT
}
