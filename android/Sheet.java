package box.mobile;

import android.app.Activity;
import android.app.Dialog;
import android.content.DialogInterface;
import android.graphics.*;
import android.graphics.drawable.*;
import android.view.*;
import android.widget.*;

/** Shared rounded sheet, using the host application's palette, including manual dark mode. */
final class Sheet extends Dialog {
    static final int BLUE=0xff327cf6,RED=0xffdf4354;
    static int dp(Activity a,int v){return Math.round(a.getResources().getDisplayMetrics().density*v);}
    static int color(Activity a,String key,int fallback){
        try{
            java.lang.reflect.Method get=Class.forName("cn.elaina.codexbox.ConsoleActivity").getDeclaredMethod("getPal");
            get.setAccessible(true);
            Object pal=get.invoke(a);
            return (Integer)pal.getClass().getMethod("get"+key).invoke(pal);
        }catch(Exception ex){return fallback;}
    }
    static boolean dark(Activity a){return Color.red(color(a,"Text",Color.BLACK))>145;}
    static GradientDrawable round(Activity a,int c,int r){
        GradientDrawable shape=new GradientDrawable();shape.setColor(c);shape.setCornerRadius(dp(a,r));return shape;
    }
    static TextView text(Activity a,String label,int size,int color,boolean bold){
        TextView t=new TextView(a);
        t.setText(label);t.setTextColor(color);t.setTextSize(size);
        t.setLineSpacing(dp(a,3),1);t.setIncludeFontPadding(false);
        if(bold)t.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
        return t;
    }
    static TextView pill(Activity a,String label,int fill,int ink){
        TextView t=text(a,label,15,ink,true);t.setGravity(Gravity.CENTER);t.setMinHeight(dp(a,48));
        t.setPadding(dp(a,8),dp(a,8),dp(a,8),dp(a,8));t.setFocusable(true);
        t.setBackground(new RippleDrawable(android.content.res.ColorStateList.valueOf(0x25000000),round(a,fill,24),null));
        return t;
    }
    static void add(Activity a,LinearLayout parent,View child,int gap){
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.topMargin=dp(a,gap);parent.addView(child,lp);
    }
    private final Activity activity;
    private Sheet(Activity a){
        super(a,android.R.style.Theme_Material_Dialog_NoActionBar);
        activity=a;requestWindowFeature(Window.FEATURE_NO_TITLE);
        Window w=getWindow();w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        w.setGravity(Gravity.CENTER);w.setDimAmount(.52f);
        w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        setCanceledOnTouchOutside(true);
    }
    @Override public void show(){
        if(activity.isDestroyed()||activity.isFinishing())return;
        super.show();
        android.util.DisplayMetrics m=activity.getResources().getDisplayMetrics();
        getWindow().setLayout(Math.min(m.widthPixels-dp(activity,36),dp(activity,428)),WindowManager.LayoutParams.WRAP_CONTENT);
    }
    static final class Builder{
        final Activity a;
        String title,message,negative,positive,neutral;View custom;
        String[] items;
        DialogInterface.OnClickListener no,yes,more,choose;
        DialogInterface.OnDismissListener dismiss;
        DialogInterface.OnCancelListener cancel;
        boolean red;
        Builder(Activity a){this.a=a;}
        Builder setTitle(String s){title=s;return this;}
        Builder setMessage(String s){message=s;return this;}
        Builder setView(View v){custom=v;return this;}
        Builder setItems(String[] v,DialogInterface.OnClickListener f){items=v;choose=f;return this;}
        Builder setNegativeButton(String s,DialogInterface.OnClickListener f){negative=s;no=f;return this;}
        Builder setPositiveButton(String s,DialogInterface.OnClickListener f){positive=s;yes=f;return this;}
        Builder setNeutralButton(String s,DialogInterface.OnClickListener f){neutral=s;more=f;return this;}
        Builder setOnDismissListener(DialogInterface.OnDismissListener f){dismiss=f;return this;}
        Builder setOnCancelListener(DialogInterface.OnCancelListener f){cancel=f;return this;}
        Builder danger(){red=true;return this;}
        void bind(TextView t,Sheet dialog,int id,DialogInterface.OnClickListener f){
            t.setOnClickListener(v->{if(f!=null)f.onClick(dialog,id);dialog.dismiss();});
        }
        Sheet create(){
            Sheet dialog=new Sheet(a);
            boolean dark=dark(a);
            int ink=dark?0xfff4f5f8:0xff17191c,muted=dark?0xffbec1c9:0xff555c67;
            int soft=dark?0xff34363c:0xfff0f2f6;
            ScrollView scroller=new ScrollView(a);
            scroller.setBackground(round(a,dark?0xff222328:Color.WHITE,28));scroller.setClipToOutline(true);
            LinearLayout stack=new LinearLayout(a);stack.setOrientation(LinearLayout.VERTICAL);
            int pad=dp(a,22);stack.setPadding(pad,dp(a,26),pad,pad);
            scroller.addView(stack);
            TextView head=text(a,title,21,ink,true);head.setGravity(Gravity.CENTER);add(a,stack,head,0);
            if(message!=null){TextView body=text(a,message,15,muted,false);body.setLineSpacing(dp(a,5),1);add(a,stack,body,14);}
            if(custom!=null){
                if(custom instanceof EditText){
                    EditText field=(EditText)custom;field.setTextColor(ink);field.setHintTextColor(muted);
                    field.setBackground(round(a,soft,15));field.setPadding(pad,pad/2,pad,pad/2);
                }
                add(a,stack,custom,15);
            }
            if(items!=null)for(int i=0;i<items.length;i++){
                TextView item=pill(a,items[i],soft,ink);bind(item,dialog,i,choose);add(a,stack,item,8);
            }
            if(neutral!=null){
                TextView item=pill(a,neutral,Color.TRANSPARENT,neutral.startsWith("解除")||neutral.startsWith("移除")?RED:BLUE);
                bind(item,dialog,-3,more);add(a,stack,item,10);
            }
            LinearLayout buttons=new LinearLayout(a);
            if(negative!=null){
                TextView secondary=pill(a,negative,soft,"取消".equals(negative)?RED:ink);bind(secondary,dialog,-2,no);
                buttons.addView(secondary,new LinearLayout.LayoutParams(0,-2,1));
            }
            if(positive!=null){
                TextView primary=pill(a,positive,red?RED:BLUE,Color.WHITE);bind(primary,dialog,-1,yes);
                LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);if(negative!=null)lp.leftMargin=dp(a,10);
                buttons.addView(primary,lp);
            }
            if(buttons.getChildCount()>0)add(a,stack,buttons,neutral==null?22:8);
            dialog.setContentView(scroller);dialog.setOnDismissListener(dismiss);dialog.setOnCancelListener(cancel);
            return dialog;
        }
        Sheet show(){Sheet dialog=create();dialog.show();return dialog;}
    }
}
