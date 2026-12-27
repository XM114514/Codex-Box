package box.mobile;

import android.app.Activity;
import android.content.Intent;
import android.view.*;
import android.widget.*;
import static box.mobile.Sheet.*;

final class DeviceCard {
    static void render(LinearLayout root,Activity a){
        if(root.getChildCount()==0)return;
        LinearLayout card=null;
        for(int i=0;i<root.getChildCount();i++){
            View child=root.getChildAt(i);
            if(child instanceof LinearLayout && (i==0||contains(child,"连接地址"))){
                card=(LinearLayout)child;
                if(contains(child,"连接地址"))break;
            }
        }
        boolean ready=Link.online();
        boolean bound=Link.bound();
        if((bound||ready)&&card!=null){
            card.removeAllViews();
            int ink=color(a,"Text",0xff17191d);
            LinearLayout top=new LinearLayout(a);top.setGravity(Gravity.CENTER_VERTICAL);
            TextView title=text(a,Link.label(a),21,ink,true);
            title.setSingleLine();title.setEllipsize(android.text.TextUtils.TruncateAt.END);
            top.addView(title,new LinearLayout.LayoutParams(0,-2,1));
            top.addView(text(a,"设备信息  ›",14,BLUE,true));card.addView(top);
            TextView connection=row(a,card,"连接状态",ready?"已连接":Link.paused()?"已暂停":"等待电脑上线",ready?0xff16ab82:ink);
            Link.status(row(a,card,"Codex","未连接电脑",ink),
                row(a,card,"登录账号","—",ink),row(a,card,"模型渠道","—",ink));
            card.setOnClickListener(v->details(a));
            card.setFocusable(true);
            if(ready){
                // Replace the legacy refresh/disconnect footer, keeping the original control entries.
                View last=root.getChildAt(root.getChildCount()-1);
                if(last!=card&&contains(last,"断开连接"))root.removeView(last);
            }else{
                View last=root.getChildAt(root.getChildCount()-1);
                if(last!=card&&last instanceof TextView)root.removeView(last);
            }
            TextView action=pill(a,Link.paused()?"连接电脑":"取消连接",Link.paused()?BLUE:0x168190ab,Link.paused()?0xffffffff:BLUE);
            action.setOnClickListener(v->{if(Link.paused())Link.resume(a);else Link.pause(a);});
            if(!ready&&!Link.paused()){
                TextView login=pill(a,"进入 Windows 登录画面",BLUE,0xffffffff);
                login.setVisibility(View.GONE);
                add(a,card,login,16);
                BootLink.watch(a,connection,login);
            }
            add(a,card,action,18);
        }
        if(!ready&&!bound){
            TextView scan=pill(a,"扫码配置开机",0x14327cf6,BLUE);
            scan.setOnClickListener(v->a.startActivityForResult(new Intent(a,ScanActivity.class).putExtra("wake",true),8493));
            add(a,root,scan,12);
        }
    }
    static boolean contains(View v,String label){
        if(v instanceof TextView)return label.contentEquals(((TextView)v).getText());
        if(v instanceof ViewGroup){
            ViewGroup group=(ViewGroup)v;
            for(int i=0;i<group.getChildCount();i++)if(contains(group.getChildAt(i),label))return true;
        }
        return false;
    }
    static TextView row(Activity a,LinearLayout parent,String key,String value,int ink){
        LinearLayout line=new LinearLayout(a);line.setGravity(Gravity.CENTER_VERTICAL);
        line.addView(text(a,key,14,color(a,"Second",0xff888888),false));
        TextView data=text(a,value,14,ink,true);data.setGravity(Gravity.END);
        line.addView(data,new LinearLayout.LayoutParams(0,-2,1));
        add(a,parent,line,14);return data;
    }
    static void details(Activity a){
        String info=a.getSharedPreferences("appearance",0).getString("lastHardware",Options.machine);
        new Sheet.Builder(a).setTitle(Link.label(a)).setMessage((Link.online()?"当前设备":"上次连接")+"\n连接地址  "+Link.url(a)+"\n\n"+info)
            .setNeutralButton("解除配对",(d,i)->Link.unpair(a)).setPositiveButton("完成",null)
            .setNegativeButton("扫码配置开机",(d,i)->a.startActivityForResult(new Intent(a,ScanActivity.class).putExtra("wake",true),8493)).show();
    }
}
