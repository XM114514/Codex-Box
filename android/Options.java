package box.mobile;

import android.app.*;
import android.widget.*;
import android.view.*;
import android.graphics.Color;
import android.content.*;


import org.json.JSONObject;

public final class Options {
    private static final int[] WIDTH={640,1280,1920,2560,3840}, FPS={30,60,90,120};
    private static final String[] QUALITY={"360p","720p","1080p","2K · 1440p","4K · 2160p"};
    static volatile int width=1920,fps=60;
    static volatile String machine="请先连接电脑";

    static void load(Activity a){

        SharedPreferences p=a.getSharedPreferences("stream",0);
        width=p.getInt("width",1920);fps=p.getInt("fps",60);
    }
    static void device(JSONObject info){
        JSONObject h=info.optJSONObject("hardware");if(h==null)h=new JSONObject();
        machine="系统　"+h.optString("os","Windows")+"\n型号　"+h.optString("model","—")+
            "\n处理器　"+h.optString("cpu","—")+"\n显卡　"+h.optString("gpu","—")+
            "\n内存　"+h.optString("ram","—")+"\n主屏　"+info.optString("display")+
            "\nIPv4　"+info.optString("ipv4")+"\nMAC　"+info.optString("mac")+"\n电脑端　"+info.optString("version");
    }
    static void button(LinearLayout parent,String text,View.OnClickListener click){
        TextView b=new TextView(parent.getContext());b.setTextSize(15);
        b.setTextColor(Color.rgb(49,128,245));b.setText(text);b.setGravity(Gravity.CENTER);
        int dp=(int)(parent.getResources().getDisplayMetrics().density*14);
        b.setPadding(dp/2,dp,dp/2,dp);b.setOnClickListener(click);b.setFocusable(true);
        boolean row=parent.getOrientation()==LinearLayout.HORIZONTAL;
        parent.addView(b,new LinearLayout.LayoutParams(row?0:-1,-2,row?1:0));
    }
    public static boolean manager(Activity a){
        if(!Link.online())return false;
        Reader.open(a);return true;
    }
    public static void remote(LinearLayout parent,Activity a){
        DeviceCard.render(parent,a);
        if(Link.online())Remote.sync(a);
    }
    public static void controls(View layout,Object pane,String mode){
        if(!(layout instanceof LinearLayout)||!"tools".equals(mode))return;
        LinearLayout panel=(LinearLayout)layout;
        Context context=layout.getContext();
        while(context instanceof ContextWrapper&&!(context instanceof Activity))context=((ContextWrapper)context).getBaseContext();
        if(!(context instanceof Activity))return;
        Activity a=(Activity)context;
        button(panel,Remote.playing()?"恢复电脑声音":"仅控制端播放声音",v->Remote.audio(a,(TextView)v));
        button(panel,"电脑快捷键",v->RemoteIme.shortcuts((View)pane));
        if(a.getSharedPreferences("appearance",0).getBoolean("developerMode",false))
        button(panel,"同步剪贴板",v->new Sheet.Builder(a).setTitle("系统剪贴板")
            .setMessage("电脑开发者功能中开启同步后，文字双向同步，图片可发往电脑。切换应用复制后，请回到控制画面。")
            .setPositiveButton("发送到电脑",(d,i)->ClipboardSync.manual(a,pane,false))
            .setNeutralButton("取回电脑文字",(d,i)->ClipboardSync.manual(a,pane,true))
            .setNegativeButton("取消",null).show());
        button(panel,"画面设置",v->video(a,pane));
        View option=panel.getChildAt(panel.getChildCount()-1);
        panel.removeView(option);panel.addView(option,0);
    }
    private static void video(Activity a,Object pane){
        LinearLayout panel=new LinearLayout(a);panel.setOrientation(LinearLayout.VERTICAL);
        int[] selected={width,fps};
        picker(a,panel,"分辨率",QUALITY,WIDTH,selected,0);
        picker(a,panel,"帧率上限",new String[]{"30","60","90","120"},FPS,selected,1);
        new Sheet.Builder(a).setTitle("画面设置").setView(panel)
            .setNegativeButton("取消",null).setPositiveButton("应用",(d,i)->{
                width=selected[0];fps=selected[1];
                a.getSharedPreferences("stream",0).edit().putInt("width",width).putInt("fps",fps).apply();
                Link.refreshVideo(pane);
            }).show();
    }
    private static void picker(Activity a,LinearLayout panel,String title,String[] labels,int[] values,int[] selected,int slot){
        Sheet.add(a,panel,Sheet.text(a,title,14,Sheet.color(a,"Second",Color.GRAY),false),8);
        LinearLayout row=new LinearLayout(a);Sheet.add(a,panel,row,8);
        for(int i=0;i<labels.length;i++){
            TextView item=Sheet.pill(a,labels[i].split(" ")[0],Color.TRANSPARENT,Sheet.BLUE);
            item.setTextSize(13);item.setPadding(0,0,0,0);
            final int value=values[i];
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);lp.rightMargin=Sheet.dp(a,3);row.addView(item,lp);
            item.setOnClickListener(v->{selected[slot]=value;
                for(int j=0;j<row.getChildCount();j++){
                    TextView t=(TextView)row.getChildAt(j);boolean on=t==item;
                    t.setBackground(Sheet.round(a,on?Sheet.BLUE:0x15888888,14));
                    t.setTextColor(on?Color.WHITE:Sheet.color(a,"Text",Color.GRAY));t.setSelected(on);
                }
            });
        }
        for(int i=0;i<values.length;i++)if(values[i]==selected[slot])row.getChildAt(i).performClick();
    }
    public static int width(){return width;}
    public static int fps(){return fps;}
    public static void reset(Activity a,LinearLayout panel,Object card,boolean demo){
        if(!demo)button(panel,"快捷重置 · 优先最早到期",v->Redeem.begin(a,card));
    }
}
