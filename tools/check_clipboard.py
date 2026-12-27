"""Exercise the APK's compiled clipboard listener with a fake focus, clipboard and RPC loop."""
from pathlib import Path
from tempfile import TemporaryDirectory
import os
import subprocess

sources = {
"android/view/View": """
public class View {
    public android.app.Activity owner;
    public android.content.Context getContext(){return owner;}
    public boolean focus=true,attached=true;
    public boolean isShown(){return attached;}
    public boolean hasWindowFocus(){return focus;}
    public Runnable next;
    public interface OnAttachStateChangeListener {
        void onViewAttachedToWindow(View v);
        void onViewDetachedFromWindow(View v);
    }
    public OnAttachStateChangeListener listener;
    public void addOnAttachStateChangeListener(OnAttachStateChangeListener l){listener=l;}
    public void removeOnAttachStateChangeListener(OnAttachStateChangeListener l){listener=null;}
    public boolean post(Runnable r){next=r;return true;}
    public boolean postDelayed(Runnable r,long ms){next=r;return true;}
    public boolean removeCallbacks(Runnable r){if(next==r)next=null;return true;}
}
""",
"android/content/Context":"public class Context {}",
"android/content/SharedPreferences":"public interface SharedPreferences {boolean getBoolean(String key,boolean d);}",
"android/app/Activity": """
public class Activity extends android.content.Context {
    public boolean enable=true;
    public android.content.SharedPreferences getSharedPreferences(String s,int mode){return (key,d)->enable;}
    public android.content.ContentResolver getContentResolver(){return new android.content.ContentResolver();}
    public final android.content.ClipboardManager board=new android.content.ClipboardManager();
    public <T>T getSystemService(Class<T> kind){return kind.cast(board);}
    public boolean isDestroyed(){return false;}
    public boolean isFinishing(){return false;}
}
""",
"android/os/PersistableBundle": """
public class PersistableBundle {
    public boolean sensitive;
    public boolean getBoolean(String name,boolean fallback){return sensitive;}
}
""",
"android/net/Uri":'public class Uri {public String getScheme(){return "content";}}',
"android/content/ContentResolver":"""
public class ContentResolver {
    public String getType(android.net.Uri uri){return "image/png";}
    public java.io.InputStream openInputStream(android.net.Uri uri){return new java.io.ByteArrayInputStream(new byte[0]);}
}""",
"android/graphics/Rect":"public class Rect {}",
"android/graphics/Bitmap":"""
public class Bitmap {
    public enum Config {ARGB_8888}
    public int getWidth(){return 1;}
    public int getHeight(){return 2;}
    public void getPixels(int[] pixels,int off,int stride,int x,int y,int w,int h){
        pixels[0]=y==1?0xffff0000:0xff0000ff;
    }
    public void recycle(){}
}""",
"android/graphics/BitmapFactory":"""
public class BitmapFactory {
    public static class Options{
        public int outWidth,outHeight,inSampleSize;
        public boolean inJustDecodeBounds;
        public Bitmap.Config inPreferredConfig;
    }
    public static Bitmap decodeStream(java.io.InputStream in,Rect r,Options o){
        o.outWidth=1;o.outHeight=2;return o.inJustDecodeBounds?null:new Bitmap();
    }
}""",
"android/content/Intent":"public class Intent {}",
"android/content/ClipDescription": """
public class ClipDescription {
    public long when=System.currentTimeMillis()+1000;
    public android.os.PersistableBundle extras=new android.os.PersistableBundle();
    public android.os.PersistableBundle getExtras(){return extras;}
    public boolean hasMimeType(String value){return true;}
    public long getTimestamp(){return when;}
}
""",
"android/content/ClipData": """
public class ClipData {
    public final ClipDescription desc=new ClipDescription();
    public Item item=new Item();
    public int getItemCount(){return 1;}
    public Item getItemAt(int i){return item;}
    public static ClipData newPlainText(CharSequence label,CharSequence text){
        ClipData d=new ClipData();d.item.text=text;return d;
    }
    public static class Item {
        CharSequence text;
        public android.net.Uri getUri(){return null;}
        public Intent getIntent(){return null;}
        public CharSequence getText(){return text;}
    }
}
""",
"android/content/ClipboardManager": """
public class ClipboardManager {
    public interface OnPrimaryClipChangedListener { void onPrimaryClipChanged(); }
    public OnPrimaryClipChangedListener listener;
    public int reads;
    public boolean reject;
    private ClipData current=ClipData.newPlainText("","before");
    public void addPrimaryClipChangedListener(OnPrimaryClipChangedListener l){listener=l;}
    public void removePrimaryClipChangedListener(OnPrimaryClipChangedListener l){listener=null;}
    public void setPrimaryClip(ClipData value){if(reject)return;current=value;if(listener!=null)listener.onPrimaryClipChanged();}
    public ClipDescription getPrimaryClipDescription(){return current.desc;}
    public ClipData getPrimaryClip(){reads++;return current;}
}
""",
"android/util/Base64": """
public class Base64 {
    public static String encodeToString(byte[] b,int o,int n,int flags){return encodeToString(java.util.Arrays.copyOfRange(b,o,o+n),flags);}
    public static String encodeToString(byte[] b,int flags){return java.util.Base64.getEncoder().encodeToString(b);}
    public static byte[] decode(String s,int flags){return java.util.Base64.getDecoder().decode(s);}
}
""",
"box/mobile/ClipTest": """
import android.content.*;
import org.json.JSONObject;
class Link {
    static int epoch(){return 1;}
    static boolean online(){return false;}
    public boolean getReady(){return true;}
    static void callOn(Object server,String method,JSONObject params,java.util.function.Consumer<JSONObject> callback){
        assert server instanceof Link;call(method,params,callback);
    }
    static JSONObject received,reply;
    static void call(String method,JSONObject params,java.util.function.Consumer<JSONObject> callback){
        assert method.equals("box/clipboard");received=params;callback.accept(reply);
    }
}
class Remote {
    static void show(android.app.Activity a,String text){}
    static JSONObject args(Object... parts){
        return new JSONObject().put((String)parts[0],parts[1]);
    }
}
public class ClipTest {
    public static void main(String[] args)throws Exception{
        android.app.Activity a=new android.app.Activity();
        android.view.View v=new android.view.View();
        ClipboardManager b=a.board;
        ClipImage image=ClipImage.read(a,new android.net.Uri());
        try(java.util.zip.InflaterInputStream pixels=new java.util.zip.InflaterInputStream(new java.io.ByteArrayInputStream(image.bytes))){
            assert image.width==1&&image.height==2;
            assert java.util.Arrays.equals(pixels.readAllBytes(),new byte[]{0,0,-1,0,-1,0,0,0});
        }
        System.out.println("Phone image orientation, BGR, compression and padding OK");
        v.owner=a;ClipboardSync.start(a,v);ClipboardSync.resumed(v,new Link());
        Link.reply=new JSONObject().put("enabled",false);
        v.next.run();assert b.reads==0&&b.listener==null;
        Link.reply=new JSONObject().put("session","1");
        v.next.run();assert b.reads==0&&b.listener!=null;
        b.setPrimaryClip(ClipData.newPlainText("","hi"));
        v.next.run();assert Link.received.getString("put").equals("aGk=");
        // A focused Android window may still lose a write to a platform restriction.
        // Ensure the client only confirms a completed copy and retries upon refocus.
        b.reject=true;
        Link.reply.put("text","cGM=").put("delivery",42);
        v.next.run();assert !Link.received.has("put");
        assert b.getPrimaryClip().getItemAt(0).getText().equals("hi");
        v.next.run();assert Link.received.getInt("received")!=42;
        v.focus=false;v.next.run();
        b.reject=false;
        v.focus=true;v.next.run();assert !Link.received.has("put");
        v.next.run();assert Link.received.getInt("received")==42;
        assert b.getPrimaryClip().getItemAt(0).getText().equals("pc");
        Link.reply.remove("text");v.next.run();assert !Link.received.has("put");assert Link.received.getInt("received")==42;
        ClipData password=ClipData.newPlainText("","ignore");
        password.desc.extras.sensitive=true;
        int before=b.reads;b.setPrimaryClip(password);v.next.run();
        assert b.reads==before&&!Link.received.has("put");
        v.focus=false;v.next.run();
        ClipData bg=ClipData.newPlainText("","background");
        bg.desc.when+=3000;b.setPrimaryClip(bg);v.next.run();
        assert b.listener==null&&b.reads==before;
        v.focus=true;
        Link.reply=new JSONObject().put("paused",true);
        v.next.run();assert Link.received.getString("put").equals("YmFja2dyb3VuZA==");
        Link.reply=new JSONObject().put("session","1");
        v.next.run();assert Link.received.getString("put").equals("YmFja2dyb3VuZA==");
        v.next.run();assert !Link.received.has("put");
        ClipboardSync.manual(a,v,true);v.next.run();assert Link.received.getBoolean("pull");
        ClipboardSync.manual(a,v,false);v.next.run();assert Link.received.has("put");
        v.listener.onViewDetachedFromWindow(v);
        assert v.next==null&&b.listener==null;
        a.enable=false;
        ClipboardSync.resumed(v,new Link());v.next.run();assert b.listener==null;
        a.enable=true;
        v.focus=false;
        ClipboardSync.resumed(v,new Link());
        ClipboardSync.manual(a,v,true);
        v.next.run();assert b.listener==null;
        v.focus=true;v.next.run();v.next.run();assert Link.received.getBoolean("pull");
        v.listener.onViewDetachedFromWindow(v);
        assert v.next==null&&b.listener==null;
        System.out.println("Foreground, two-way sync, no echo, sensitive flag, focus loss and detach OK");
    }
}
"""
}
cp = os.pathsep.join(['.work/android/java1160','.work/deps/json-test.jar'])
with TemporaryDirectory(dir='.work') as folder:
    files=[]
    for name,src in sources.items():
        path=Path(folder)/(name+'.java')
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_text('package '+name.rsplit('/',1)[0].replace('/','.')+';\n'+src,encoding='utf8')
        files.append(str(path))
    subprocess.run(['javac','-encoding','UTF-8','-cp',cp,'-d',folder,*files],check=True)
    subprocess.run(['java','-ea','-cp',folder+os.pathsep+cp,'box.mobile.ClipTest'],check=True)
