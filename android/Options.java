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
    public static void remote(LinearLayout parent,Activity a){
        TextView summary=new TextView(a);
        summary.setTextSize(14);
        summary.setLineSpacing(0,1.22f);
        int pad=(int)(14*a.getResources().getDisplayMetrics().density);
        summary.setPadding(pad,pad/2,pad,pad/2);
        summary.setTextIsSelectable(true);
        Link.status(summary);
        parent.addView(summary,new LinearLayout.LayoutParams(-1,-2));
        tools(a,parent);
    }
    public static void tools(Activity a,LinearLayout parent){
        LinearLayout row=new LinearLayout(a);
        button(row,"画面设置",v->video(a));
        button(row,"设备信息",v->new AlertDialog.Builder(a).setTitle("电脑信息 · 最近连接").setMessage(machine).setPositiveButton("完成",null).show());
        button(row,"版本更新",v->Updater.settings(a));
        parent.addView(row,new LinearLayout.LayoutParams(-1,-2));
    }
    private static int index(int[] choices,int current){for(int i=0;i<choices.length;i++)if(choices[i]==current)return i;return 0;}
    private static void video(Activity a){
        LinearLayout panel=new LinearLayout(a);panel.setOrientation(LinearLayout.VERTICAL);
        int pad=(int)(20*a.getResources().getDisplayMetrics().density);panel.setPadding(pad,pad,pad,pad);
        Spinner q=new Spinner(a),f=new Spinner(a);
        q.setAdapter(new ArrayAdapter<String>(a,android.R.layout.simple_spinner_dropdown_item,QUALITY));
        f.setAdapter(new ArrayAdapter<String>(a,android.R.layout.simple_spinner_dropdown_item,new String[]{"30 FPS","60 FPS","90 FPS","120 FPS"}));
        q.setSelection(index(WIDTH,width));f.setSelection(index(FPS,fps));
        panel.addView(q);panel.addView(f);
        new AlertDialog.Builder(a).setTitle("画面设置").setMessage("下次打开电脑控制时生效。分辨率与帧率是上限，实际表现取决于屏幕、网络和设备性能。")
            .setView(panel).setNegativeButton("取消",null).setPositiveButton("保存",(d,i)->{
                width=WIDTH[q.getSelectedItemPosition()];fps=FPS[f.getSelectedItemPosition()];
                a.getSharedPreferences("stream",0).edit().putInt("width",width).putInt("fps",fps).apply();
            }).show();
    }
    public static int width(){return width;}
    public static int fps(){return fps;}
    public static void reset(Activity a,LinearLayout panel,Object card,boolean demo){
        if(!demo)button(panel,"使用一次重置",v->Redeem.begin(a,card));
    }
}
