package box.mobile;

import android.app.Activity;
import android.media.*;
import android.os.*;
import android.util.Base64;
import android.widget.*;
import java.lang.reflect.*;
import java.util.concurrent.*;
import org.json.JSONObject;

public final class Remote {
    public static Integer[] intervals(){return new Integer[]{1,2,3,10,15,60,300};}
    public static boolean full(Double used){return used!=null && used==0.0;}
    static final Handler ui=new Handler(Looper.getMainLooper());
    static JSONObject args(Object... pairs){
        JSONObject data=new JSONObject();
        try{for(int i=0;i<pairs.length;i+=2)data.put((String)pairs[i],pairs[i+1]);}catch(Exception ignored){}
        return data;
    }
    static JSONObject fetch(String method,JSONObject params,int epoch)throws Exception{
        CompletableFuture<JSONObject> f=new CompletableFuture<>();
        ui.post(()->{
            if(epoch!=Link.epoch()||!Link.online()){f.complete(null);return;}
            Link.call(method,params,f::complete);
        });
        JSONObject value=f.get(15,TimeUnit.SECONDS);
        if(value==null||Link.epoch()!=epoch)throw new java.io.IOException("电脑连接已断开");
        return value;
    }
    static Class<?> base()throws Exception{return Class.forName("cn.elaina.codexbox.ConsoleActivity");}
    static Field field(String name)throws Exception{
        Field f=base().getDeclaredField(name);f.setAccessible(true);return f;
    }
    static void show(Activity a,String message){
        if(!a.isDestroyed())Toast.makeText(a,message,Toast.LENGTH_SHORT).show();
    }
    private static int sequence;
    private static boolean pending;
    static void update(Activity a,String mode){
        if(a.isDestroyed()||a.isFinishing())return;
        try{
            Field panel=field("panelMode");
            // The original linkChanged callback re-reads this object on every status change.
            // Keep that cache aligned with box/display even after a local hotkey restore.
            Link.rememberDisplay(mode);
            if(mode.equals(panel.get(a)))return;
            panel.set(a,mode);
            Object desk=field("desk").get(a);
            if(desk!=null)desk.getClass().getMethod("syncControls").invoke(desk);
            Object refresh=field("overview").get(a);
            if(refresh!=null)Class.forName("kotlin.jvm.functions.Function0").getMethod("invoke").invoke(refresh);
        }catch(Exception ignored){}
    }
    static void sync(Activity a){
        if(pending)return;
        int seq=sequence;
        Link.rpc("box/display",d->{
            if(seq!=sequence||d==null)return;
            String mode=d.optString("displayMode","normal");
            update(a,mode);
            if(!mode.equals("normal"))Link.watchDisplay(a,mode);
        });
    }
    public static boolean control(Activity a,Object action){
        try{
            if(!Link.online()||field("previewHost").getBoolean(a))return false;
            String mode=action instanceof String?(String)action:(String)action.getClass().getMethod("getId").invoke(action);
            if(!("normal".equals(mode)||"privacyScreen".equals(mode)||"displayOff".equals(mode)))return false;
            if(pending&&!"normal".equals(mode)){show(a,"正在更新显示状态");return true;}
            int serial=++sequence;
            pending=true;
            ui.postDelayed(()->{if(sequence==serial&&pending){++sequence;pending=false;sync(a);show(a,"等待电脑响应超时");}},21000);
            submit(a,mode,serial,Link.epoch(),32);
            return true;
        }catch(Exception e){return false;}
    }
    private static void submit(Activity a,String mode,int serial,int epoch,int retries){
        if(serial!=sequence)return;
        if(a.isFinishing()||a.isDestroyed()||epoch!=Link.epoch()||!Link.online()){pending=false;return;}
        Link.rpc("box/display",state->{
            if(serial!=sequence)return;
            if(!"normal".equals(mode)){
                boolean active=false;
                try{active=field("desk").get(a)!=null;}catch(Exception ignored){}
                if(!active && (state==null||!state.optBoolean("standalone"))){
                    pending=false;show(a,"请更新电脑端，或进入电脑控制后使用");return;
                }
                if(state==null||retries<=0){
                    pending=false;show(a,"未收到电脑画面，请检查电脑端允许控制");sync(a);return;
                }
                if(active&&!state.optBoolean("streaming")){
                    ui.postDelayed(()->submit(a,mode,serial,epoch,retries-1),300);return;
                }
            }
            Link.call("box/control",args("action",mode,"standalone",state!=null&&state.optBoolean("standalone")),reply->{
                if(serial!=sequence)return;
                pending=false;
                if(reply==null||!reply.optBoolean("accepted")||!mode.equals(reply.optString("displayMode"))){
                    sync(a);show(a,reply==null?"未能启用，请核对单屏、DDC/CI 与控制授权":reply.optString("error","操作未确认"));return;
                }
                update(a,mode);Link.watchDisplay(a,mode);
                show(a,"normal".equals(mode)?"已恢复显示":"displayOff".equals(mode)?"已发送显示器待机指令":"隐私屏保已开启");
            });
        });
    }
    static boolean changing(){return pending;}
    private static int awaiting;
    static boolean startingSound(){return awaiting!=0;}
    static void toggleSound(Activity a,TextView button){
        if(awaiting!=0)return;
        if(playing()){audio(a,button);return;}
        int ticket=++generation;
        awaiting=ticket;
        ui.postDelayed(()->{if(awaiting==ticket)awaiting=0;},15000);
        try{
            if(!playing()&&field("desk").get(a)==null){
                Method open=base().getDeclaredMethod("openDesktop");open.setAccessible(true);open.invoke(a);
            }
            awaitAudio(a,button,Link.epoch(),30,ticket);
        }catch(Exception e){awaiting=0;show(a,"请进入电脑控制后操作");}
    }
    static void awaitAudio(Activity a,TextView button,int epoch,int left,int ticket){
        if(ticket!=awaiting)return;
        if(epoch!=Link.epoch()||!Link.online()||a.isFinishing()||a.isDestroyed()){awaiting=0;return;}
        Link.rpc("box/display",r->{
            try{
                if(ticket!=awaiting)return;
                if(epoch!=Link.epoch()||field("desk").get(a)==null||r==null||left<=0){awaiting=0;show(a,"请检查电脑是否允许控制");return;}
                if(r.optBoolean("streaming")){awaiting=0;if(!playing())audio(a,button);}
                else ui.postDelayed(()->awaitAudio(a,button,epoch,left-1,ticket),300);
            }catch(Exception e){awaiting=0;show(a,"请重新进入电脑控制");}
        });
    }
    static volatile int generation;
    static volatile boolean sound;
    private static volatile boolean confirmed;
    static boolean playing(){return sound;}
    static boolean audible(){return sound&&confirmed;}
    static void audio(Activity a,TextView label){
        if(sound){
            ++generation;sound=false;confirmed=false;
            Link.call("box/sound",args("op","stop"),ignored->{});
            label.setText("仅控制端播放声音");return;
        }
        int epoch=Link.epoch(),serial=++generation;
        confirmed=false;sound=true;label.setText("恢复电脑声音");
        new Thread(()->{
            AudioTrack track=null;String error=null;
            try{
                int stereo=AudioFormat.CHANNEL_OUT_STEREO,pcm=AudioFormat.ENCODING_PCM_16BIT;
                track=new AudioTrack.Builder().setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
                    .setAudioFormat(new AudioFormat.Builder().setSampleRate(48000).setChannelMask(stereo).setEncoding(pcm).build())
                    .setBufferSizeInBytes(Math.max(38400,AudioTrack.getMinBufferSize(48000,stereo,pcm))).build();
                track.play();
                boolean first=true;
                while(serial==generation&&epoch==Link.epoch()&&!a.isDestroyed()){
                    JSONObject response=fetch("box/sound",args("op",first?"start":"pull"),epoch);
                    first=false;
                    if(response.has("error")){error=response.getString("error");break;}
                    if(serial==generation)confirmed=true;
                    byte[] data=Base64.decode(response.getString("pcm"),Base64.DEFAULT);
                    if(data.length>0&&serial==generation&&track.write(data,0,data.length)<0)throw new java.io.IOException();
                    Thread.sleep(data.length>15360?5:35);
                }
            }catch(Exception e){error="声音传输结束，请检查连接和电脑版本";}
            finally{
                if(track!=null)track.release();
                String reason=error;
                ui.post(()->{
                    if(serial!=generation)return;
                    sound=false;confirmed=false;label.setText("仅控制端播放声音");
                    if(epoch==Link.epoch()&&Link.online())Link.call("box/sound",args("op","stop"),ignored->{});
                    if(reason!=null&&!a.isDestroyed())show(a,reason);
                });
            }
        },"box-audio").start();
    }
}
