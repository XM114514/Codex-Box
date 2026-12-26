package box.mobile;

import android.app.Activity;
import android.content.*;
import android.util.Base64;
import android.view.View;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

/** One foreground desktop view, one disposable clipboard handshake. No file or URI coercion. */
public final class ClipboardSync implements Runnable, ClipboardManager.OnPrimaryClipChangedListener, View.OnAttachStateChangeListener {
    private final Activity activity;
    private final View desktop;
    private final ClipboardManager board;
    private final int epoch;
    private String session="",pending,echo;
    private int serial;
    private long since;
    private boolean closed;
    private ClipboardSync(Activity a,View v){
        activity=a;desktop=v;epoch=Link.epoch();board=a.getSystemService(ClipboardManager.class);
    }
    public static void start(Activity a,View v){
        if(!Link.online()||v==null)return;
        ClipboardSync sync=new ClipboardSync(a,v);
        if(sync.board==null)return;
        v.addOnAttachStateChangeListener(sync);
        v.post(sync);
    }
    private boolean active(){
        return !closed&&epoch==Link.epoch()&&Link.online()&&!activity.isDestroyed()&&!activity.isFinishing()
            &&desktop.isShown()&&desktop.hasWindowFocus();
    }
    private void reset(){
        if(!session.isEmpty())board.removePrimaryClipChangedListener(this);
        session="";pending=echo=null;
    }
    @Override public void onViewAttachedToWindow(View v){}
    @Override public void onViewDetachedFromWindow(View v){
        closed=true;serial++;reset();v.removeCallbacks(this);v.removeOnAttachStateChangeListener(this);
    }
    @Override public void onPrimaryClipChanged(){
        if(!active()||session.isEmpty())return;
        pending=null;
        try{
            ClipDescription desc=board.getPrimaryClipDescription();
            if(desc==null||desc.getTimestamp()<=since||!desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN))return;
            if(desc.getExtras()!=null && desc.getExtras().getBoolean("android.content.extra.IS_SENSITIVE",false))return;
            ClipData data=board.getPrimaryClip();
            if(data==null||data.getItemCount()!=1)return;
            ClipData.Item item=data.getItemAt(0);
            if(item.getUri()!=null||item.getIntent()!=null||item.getText()==null)return;
            String value=item.getText().toString();
            if(echo!=null){boolean same=echo.equals(value);echo=null;if(same)return;}
            if(!valid(value))return;
            pending=Base64.encodeToString(value.getBytes(StandardCharsets.UTF_8),Base64.NO_WRAP);
        }catch(SecurityException ignored){reset();}
    }
    static boolean valid(String text){
        return text!=null&&!text.isEmpty()&&text.length()<=8192&&text.indexOf(0)<0
            &&text.getBytes(StandardCharsets.UTF_8).length<=8192;
    }
    @Override public void run(){
        if(closed||epoch!=Link.epoch()||!Link.online()){onViewDetachedFromWindow(desktop);return;}
        if(!active()){reset();desktop.postDelayed(this,750);return;}
        int request=++serial;
        String sent=pending;
        JSONObject params=Remote.args("session",session);
        if(sent!=null)try{params.put("put",sent);}catch(Exception ignored){return;}
        Runnable timeout=()->{
            if(serial==request){++serial;reset();desktop.postDelayed(this,1600);}
        };
        desktop.postDelayed(timeout,5000);
        Link.call("box/clipboard",params,result->{
            if(request!=serial)return;
            ++serial;desktop.removeCallbacks(timeout);
            try{
                String key=result==null?"":result.optString("session","");
                if(!active()||key.isEmpty())reset();
                else if(!session.equals(key)){
                    reset();session=key;since=System.currentTimeMillis();
                    board.addPrimaryClipChangedListener(this);
                }else{
                    if(sent!=null&&sent.equals(pending)&&!result.optBoolean("busy"))pending=null;
                    String encoded=result.optString("text","");
                    if(pending==null&&!encoded.isEmpty()&&encoded.length()<=10924){
                        String text=new String(Base64.decode(encoded,Base64.DEFAULT),StandardCharsets.UTF_8);
                        if(valid(text)){
                            echo=text;
                            board.setPrimaryClip(ClipData.newPlainText("Codex Box",text));
                        }
                    }
                }
            }catch(Exception ignored){reset();}
            if(!closed)desktop.postDelayed(this,session.isEmpty()?1600:420);
        });
    }
}
