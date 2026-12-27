package box.mobile;

import android.app.Activity;
import android.content.*;
import android.util.Base64;
import android.view.View;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

/** Use the system clipboard only in the foreground of a permitted control pane. */
public final class ClipboardSync implements Runnable, ClipboardManager.OnPrimaryClipChangedListener, View.OnAttachStateChangeListener {
    private static java.lang.ref.WeakReference<ClipboardSync> current=new java.lang.ref.WeakReference<>(null);
    private final Activity activity;
    private final View desktop;
    private final ClipboardManager board;
    private Object link;
    private int epoch,serial,revision;
    private boolean ready(){
        if(link==null)return Link.online();
        try{return (Boolean)link.getClass().getMethod("getReady").invoke(link);}
        catch(Exception e){return false;}
    }
    private String session="",pending,echo,incoming;
    private long stamp=System.currentTimeMillis();
    private boolean closed,decoding,subscribed,needsCheck;
    private ClipImage photo;
    private int manual,delivery,received;
    private long requestedAt;
    private static final int CHUNK=9216;
    private ClipboardSync(Activity a,View v){
        activity=a;desktop=v;epoch=Link.epoch();board=a.getSystemService(ClipboardManager.class);
        try{
            java.lang.reflect.Field f=Class.forName("cn.elaina.codexbox.ConsoleActivity").getDeclaredField("link");
            f.setAccessible(true);link=f.get(a);
        }catch(Exception ignored){}
    }
    public static void start(Activity a,View v){
        if(v==null)return;
        ClipboardSync prev=current.get();
        if(prev!=null&&!prev.closed){
            if(prev.desktop==v)return;
            prev.onViewDetachedFromWindow(prev.desktop);
        }
        ClipboardSync sync=new ClipboardSync(a,v);
        if(sync.board==null)return;
        current=new java.lang.ref.WeakReference<>(sync);
        v.addOnAttachStateChangeListener(sync);
        v.post(sync);
    }
    // A rotation or a resumed stream can detach a pane without closing its control session.
    public static void resumed(View pane,Object server){
        Object context=pane.getContext();
        if(context instanceof Activity)start((Activity)context,pane);
        ClipboardSync c=current.get();
        if(c==null||c.desktop!=pane||c.closed)return;
        c.link=server;
        c.needsCheck=true;
    }
    static void manual(Activity a,Object pane,boolean pull){
        if(!(pane instanceof View)){Remote.show(a,"无法取得控制画面");return;}
        View view=(View)pane;
        start(a,view);
        ClipboardSync c=current.get();
        if(c==null||c.closed||c.desktop!=view){Remote.show(a,"无法访问系统剪贴板");return;}
        c.manual=pull?2:1;
        c.requestedAt=System.nanoTime();
        // The sheet still owns window focus. Resume the exchange after its dismissal.
    }
    private boolean enabled(){
        return activity.getSharedPreferences("appearance",0).getBoolean("clipSync",true);
    }
    private boolean focused(){
        return !closed&&!activity.isDestroyed()&&!activity.isFinishing()&&desktop.isShown()&&desktop.hasWindowFocus();
    }
    private void listen(boolean enable){
        if(enable==subscribed)return;
        if(enable)board.addPrimaryClipChangedListener(this);else board.removePrimaryClipChangedListener(this);
        subscribed=enable;
    }
    private void reset(){
        listen(false);session="";delivery=received=0;pending=echo=incoming=null;photo=null;decoding=false;revision++;
        needsCheck=false;stamp=System.currentTimeMillis();
    }
    @Override public void onViewAttachedToWindow(View v){}
    @Override public void onViewDetachedFromWindow(View v){
        closed=true;serial++;reset();v.removeCallbacks(this);v.removeOnAttachStateChangeListener(this);
    }
    @Override public void onPrimaryClipChanged(){
        if(enabled()&&focused()&&!session.isEmpty()&&epoch==Link.epoch()&&ready())capture(false,true);
    }
    private boolean capture(boolean force,boolean event){
        try{
            ClipDescription desc=board.getPrimaryClipDescription();
            if(desc==null)return false;
            long time=desc.getTimestamp();
            if(!force&&!event&&time<=stamp)return false;
            stamp=Math.max(time,stamp);
            int token=++revision;
            pending=incoming=null;decoding=false;photo=null;
            if(desc.getExtras()!=null&&desc.getExtras().getBoolean("android.content.extra.IS_SENSITIVE",false))return false;
            ClipData data=board.getPrimaryClip();
            if(data==null||data.getItemCount()!=1)return false;
            ClipData.Item item=data.getItemAt(0);
            if(item.getIntent()!=null)return false;
            if(item.getUri()!=null){
                android.net.Uri uri=item.getUri();
                if(!"content".equals(uri.getScheme()))return false;
                echo=null;decoding=true;
                new Thread(()->{
                    ClipImage decoded=null;
                    try{decoded=ClipImage.read(activity,uri);}catch(Exception|OutOfMemoryError ignored){}
                    ClipImage image=decoded;
                    desktop.post(()->{
                        if(closed||revision!=token)return;
                        decoding=false;photo=image;
                        if(image==null)Remote.show(activity,"无法读取图片，请重新复制并允许访问");
                    });
                },"clipboard-image").start();
                return true;
            }
            if(item.getText()==null)return false;
            String value=item.getText().toString();
            boolean same=value.equals(echo);echo=null;
            if((!force&&same)||!valid(value))return false;
            pending=Base64.encodeToString(value.getBytes(StandardCharsets.UTF_8),Base64.NO_WRAP);
            return true;
        }catch(SecurityException ignored){return false;}
    }
    static boolean valid(String text){
        return text!=null&&!text.isEmpty()&&text.length()<=8192&&text.indexOf(0)<0
            &&text.getBytes(StandardCharsets.UTF_8).length<=8192;
    }
    private void apply(){
        if(!focused()||incoming==null||decoding||pending!=null||photo!=null)return;
        String value=incoming;
        echo=value;
        board.setPrimaryClip(ClipData.newPlainText("Codex Box",value));
        if(focused()){
            ClipData actual=board.getPrimaryClip();
            if(actual!=null&&actual.getItemCount()==1&&actual.getItemAt(0).getText()!=null&&value.contentEquals(actual.getItemAt(0).getText())){
                received=delivery;incoming=null;
                ClipDescription desc=board.getPrimaryClipDescription();
                if(desc!=null)stamp=Math.max(stamp,desc.getTimestamp());
            }
        }
    }
    private void again(long delay){if(!closed)desktop.postDelayed(this,delay);}
    @Override public void run(){
        if(closed)return;
        if(!enabled()){
            if(manual!=0)Remote.show(activity,"请在安卓开发者模式打开同步剪贴板");
            if(!session.isEmpty())reset();
            manual=0;again(700);return;
        }
        if(manual!=0&&System.nanoTime()-requestedAt>10000000000L){
            manual=0;Remote.show(activity,"同步等待超时，请检查电脑同步开关与串流状态");
        }
        if(epoch!=Link.epoch()||!ready()){
            if(!session.isEmpty()||epoch!=Link.epoch()){reset();manual=0;}
            epoch=Link.epoch();again(500);return;
        }
        if(!focused()){listen(false);needsCheck=true;again(250);return;}
        final int action=manual;
        if(!session.isEmpty()){
            try{
                listen(true);
                if(action==1){
                    manual=0;
                    if(!capture(true,false))Remote.show(activity,"仅支持非敏感文字（8 KB 内）或可读取的图片");
                }else if(action==2){
                    revision++;decoding=false;photo=null;pending=incoming=null;manual=0;
                }else if(needsCheck||!decoding)capture(false,false);
                needsCheck=false;
                apply();
            }catch(SecurityException ignored){again(800);return;}
        }
        int request=++serial,version=revision;
        String sent=pending;
        ClipImage image=photo;
        JSONObject params=Remote.args("session",session);
        try{
            params.put("confirm",true).put("received",received);
            if(!session.isEmpty()&&action==2)params.put("pull",true);
            if(sent!=null)params.put("put",sent);
            if(image!=null){
                int n=Math.min(CHUNK,image.bytes.length-image.at);
                String bytes=Base64.encodeToString(image.bytes,image.at,n,Base64.NO_WRAP);
                params.put("image",image.tag).put("part",image.at/CHUNK).put("bytes",bytes)
                    .put("last",image.at+n==image.bytes.length).put("w",image.width).put("h",image.height);
            }
        }catch(Exception ignored){again(500);return;}
        Runnable timeout=()->{
            if(serial==request){++serial;if(action!=0)Remote.show(activity,"电脑未响应，请检查连接");again(750);}
        };
        desktop.postDelayed(timeout,5000);
        java.util.function.Consumer<JSONObject> callback=result->{
            if(request!=serial)return;
            ++serial;desktop.removeCallbacks(timeout);
            if(!enabled()){reset();again(700);return;}
            boolean fast=false;
            try{
                String key=result==null?"":result.optString("session","");
                if(key.isEmpty()){
                    if(result!=null&&result.optBoolean("paused",false)){
                        if(action!=0)manual=action;
                        again(400);return;
                    }
                    if(manual!=0||action!=0)Remote.show(activity,"请在电脑开发者功能中开启同步剪贴板并保持控制连接");
                    manual=0;
                    if(result!=null&&result.optBoolean("enabled",true)==false && focused())reset();
                }else if(!session.equals(key)){
                    if(!session.isEmpty()){
                        long previous=stamp;
                        reset();
                        stamp=previous;
                    }
                    if(action!=0)manual=action;
                    session=key;
                    if(focused())listen(true);
                    fast=true;
                }else if(version==revision&&!result.optBoolean("busy")){
                    if(image!=null){
                        if(result.optInt("ack")!=image.at/CHUNK+1){
                            photo=null;Remote.show(activity,"图片未发送，请更新电脑端后重试");
                        }else{
                            image.at+=CHUNK;
                            if(image.at>=image.bytes.length){photo=null;Remote.show(activity,"图片已复制到电脑");}
                            else fast=true;
                        }
                    }else if(sent!=null){
                        pending=null;
                        if(action==1||result.optBoolean("invalid"))Remote.show(activity,result.optBoolean("invalid")?"电脑未接收":"文字已复制到电脑");
                    }
                    String encoded=result.optString("text","");
                    if(!encoded.isEmpty()&&encoded.length()<=10924){
                        String text=new String(Base64.decode(encoded,Base64.DEFAULT),StandardCharsets.UTF_8);
                        if(valid(text)){
                            delivery=result.optInt("delivery",0);
                            if(delivery==0||delivery!=received){incoming=text;apply();}
                        }
                    }else if(action==2)Remote.show(activity,"电脑剪贴板中没有可同步的文字");
                }
            }catch(Exception ignored){if(action!=0)Remote.show(activity,"请重新同步剪贴板");}
            if(result!=null&&result.optBoolean("busy",false)&&action!=0)manual=action;
            again(fast?5:session.isEmpty()?700:155);
        };
        if(link==null)Link.call("box/clipboard",params,callback);
        else Link.callOn(link,"box/clipboard",params,callback);
    }
}
