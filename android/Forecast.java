package box.mobile;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.text.*;
import android.text.style.ForegroundColorSpan;
import android.widget.*;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.*;
import javax.net.ssl.HttpsURLConnection;
import static box.mobile.Sheet.*;

public final class Forecast {
    private static volatile Radar cached;
    private static volatile long fetched;
    public static void bind(Activity a,TextView view){
        String value=view.getText().toString();
        if(!value.endsWith("重置预测")){
            view.setOnClickListener(null);view.setClickable(false);return;
        }
        SpannableString title=new SpannableString(value);
        title.setSpan(new ForegroundColorSpan(BLUE),value.length()-4,value.length(),Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        view.setText(title);
        view.setOnClickListener(v->show(a));
    }
    private static String date(long at){
        return at==0?"暂无记录":new SimpleDateFormat("MM 月 dd 日  HH:mm",Locale.CHINA).format(new Date(at));
    }
    private static void render(Activity a,LinearLayout panel,Radar r,boolean stale){
        panel.removeAllViews();
        int ink=color(a,"Text",0xff191b22),muted=color(a,"Second",0xff777981);
        if(r==null){
            add(a,panel,text(a,"暂时无法读取 RadarUltra，稍后再试或查看来源。",15,muted,false),0);
            return;
        }
        long now=System.currentTimeMillis();
        String label=r.announced?r.type+"预告":"暂无新预告";
        String when="还没有公布下一次重置时间";
        if(r.deadline>0){
            when=date(r.deadline);
            if(now>r.deadline){label="预告时间已过，等待确认";}
            else if("deadline".equals(r.relation))label=r.type+" · 预计最晚";
            else if(r.early>0&&r.early<r.deadline)when=date(r.early)+" 至\n"+when;
        }else if(r.early>0)when="最早 "+date(r.early);
        LinearLayout head=new LinearLayout(a);head.setOrientation(LinearLayout.VERTICAL);
        int p=dp(a,16);head.setPadding(p,p,p,p);head.setBackground(round(a,0x19327cf6,19));
        add(a,head,text(a,label,14,BLUE,true),0);
        add(a,head,text(a,when,19,ink,true),6);
        add(a,panel,head,0);
        DeviceCard.row(a,panel,"最近重置",date(r.latest),ink);
        DeviceCard.row(a,panel,"近 30 天",r.count+" 次",ink);
        add(a,panel,text(a,"RadarUltra · "+(stale?"缓存 · ":"")+(r.updated>0?date(r.updated):date(fetched))+
            "\n按手机时区显示。公开消息汇总，与个人额度周期无关。",13,muted,false),18);
    }
    static void show(Activity a){
        LinearLayout panel=new LinearLayout(a);panel.setOrientation(LinearLayout.VERTICAL);
        Sheet dialog=new Sheet.Builder(a).setTitle("Codex 重置预测").setView(panel)
            .setNegativeButton("查看来源",(d,i)->{
                try{a.startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(Radar.URL)));}
                catch(Exception ignored){Toast.makeText(a,"未找到浏览器",0).show();}
            }).setPositiveButton("完成",null).show();
        if(cached!=null&&System.currentTimeMillis()-fetched<120000){render(a,panel,cached,false);return;}
        add(a,panel,text(a,"正在读取 RadarUltra…",15,BLUE,false),0);
        new Thread(()->{
            Radar data=null;
            try{
                HttpsURLConnection conn=(HttpsURLConnection)new URL(Radar.URL).openConnection();
                try{
                    conn.setInstanceFollowRedirects(false);conn.setConnectTimeout(8000);conn.setReadTimeout(12000);
                    String html=new String(Radar.read(conn.getInputStream(),4*1024*1024),StandardCharsets.UTF_8);
                    data=Radar.parse(html,System.currentTimeMillis());
                    cached=data;fetched=System.currentTimeMillis();
                }finally{conn.disconnect();}
            }catch(Exception ignored){}
            final boolean stale=data==null;
            a.runOnUiThread(()->{if(!a.isDestroyed()&&dialog.isShowing())render(a,panel,cached,stale);});
        },"RadarUltra").start();
    }
}
