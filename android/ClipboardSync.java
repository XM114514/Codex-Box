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
    private int epoch,serial,revision;
    private String session="",pending,echo,incoming;
    private long stamp=System.currentTimeMillis();
    private boolean closed,decoding,subscribed,needsCheck;
    private ClipImage photo;
    private int manual;
    private static final int CHUNK=9216;
    private ClipboardSync(Activity a,View v){
        activity=a;desktop=v;epoch=Link.epoch();board=a.getSystemService(ClipboardManager.class);
    }
    public static void start(Activity a,View v){
        if(v==null)return;
        ClipboardSync sync=new ClipboardSync(a,v);
        if(sync.board==null)return;
        current=new java.lang.ref.WeakReference<>(sync);
        v.addOnAttachStateChangeListener(sync);
        v.post(sync);
    }
    static void manual(Activity a,boolean pull){
        ClipboardSync c=current.get();
        if(c==null||c.closed||c.activity!=a||!Link.online()){Remote.show(a,"请先连接电脑并进入控制");return;}
        c.manual=pull?2:1;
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
        listen(false);session="";pending=echo=incoming=null;photo=null;decoding=false;revision++;
        needsCheck=false;stamp=System.currentTimeMillis();
    }
    @Override public void onViewAttachedToWindow(View v){}
    @Override public void onViewDetachedFromWindow(View v){
        closed=true;serial++;reset();v.removeCallbacks(this);v.removeOnAttachStateChangeListener(this);
    }
    @Override public void onPrimaryClipChanged(){
        if(focused()&&!session.isEmpty()&&epoch==Link.epoch()&&Link.online())capture(false,true);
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
        incoming=null;
    }
    private void again(long delay){if(!closed)desktop.postDelayed(this,delay);}
    @Override public void run(){
        if(closed)return;
        if(epoch!=Link.epoch()||!Link.online()){
            reset();epoch=Link.epoch();again(750);return;
        }
        if(!focused()){listen(false);needsCheck=true;again(350);return;}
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
        Link.call("box/clipboard",params,result->{
            if(request!=serial)return;
            ++serial;desktop.removeCallbacks(timeout);
            boolean fast=false;
            try{
                String key=result==null?"":result.optString("session","");
                if(key.isEmpty()){
                    if(manual!=0||action!=0)Remote.show(activity,"请在电脑设置中开启同步剪贴板并保持控制连接");
                    manual=0;
                    if(result!=null&&result.optBoolean("enabled",true)==false && focused())reset();
                }else if(!session.equals(key)){
                    if(!session.isEmpty())reset();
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
                        if(valid(text)){incoming=text;apply();}
                    }else if(action==2)Remote.show(activity,"电脑剪贴板中没有可同步的文字");
                }
            }catch(Exception ignored){if(action!=0)Remote.show(activity,"请重新同步剪贴板");}
            again(fast?5:session.isEmpty()?800:380);
        });
    }
}
