"""Exercise the APK's compiled clipboard listener with a fake focus, clipboard and RPC loop."""
from pathlib import Path
from tempfile import TemporaryDirectory
import os
import subprocess

sources = {
"android/view/View": """
public class View {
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
"android/app/Activity": """
public class Activity {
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
"android/net/Uri":"public class Uri {}",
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
    private ClipData current=ClipData.newPlainText("","before");
    public void addPrimaryClipChangedListener(OnPrimaryClipChangedListener l){listener=l;}
    public void removePrimaryClipChangedListener(OnPrimaryClipChangedListener l){listener=null;}
    public void setPrimaryClip(ClipData value){current=value;if(listener!=null)listener.onPrimaryClipChanged();}
    public ClipDescription getPrimaryClipDescription(){return current.desc;}
    public ClipData getPrimaryClip(){reads++;return current;}
}
""",
"android/util/Base64": """
public class Base64 {
    public static String encodeToString(byte[] b,int flags){return java.util.Base64.getEncoder().encodeToString(b);}
    public static byte[] decode(String s,int flags){return java.util.Base64.getDecoder().decode(s);}
}
""",
"box/mobile/ClipTest": """
import android.content.*;
import org.json.JSONObject;
class Link {
    static int epoch(){return 1;}
    static boolean online(){return true;}
    static JSONObject received,reply;
    static void call(String method,JSONObject params,java.util.function.Consumer<JSONObject> callback){
        assert method.equals("box/clipboard");received=params;callback.accept(reply);
    }
}
class Remote {
    static JSONObject args(Object... parts){
        return new JSONObject().put((String)parts[0],parts[1]);
    }
}
public class ClipTest {
    public static void main(String[] args){
        android.app.Activity a=new android.app.Activity();
        android.view.View v=new android.view.View();
        ClipboardManager b=a.board;
        ClipboardSync.start(a,v);
        Link.reply=new JSONObject().put("enabled",false);
        v.next.run();assert b.reads==0&&b.listener==null;
        Link.reply=new JSONObject().put("session","1");
        v.next.run();assert b.reads==0&&b.listener!=null;
        b.setPrimaryClip(ClipData.newPlainText("","hi"));
        v.next.run();assert Link.received.getString("put").equals("aGk=");
        Link.reply.put("text","cGM=");
        v.next.run();assert !Link.received.has("put");
        assert b.getPrimaryClip().getItemAt(0).getText().equals("pc");
        Link.reply.remove("text");v.next.run();assert !Link.received.has("put");
        ClipData password=ClipData.newPlainText("","ignore");
        password.desc.extras.sensitive=true;
        int before=b.reads;b.setPrimaryClip(password);v.next.run();
        assert b.reads==before&&!Link.received.has("put");
        v.focus=false;b.setPrimaryClip(ClipData.newPlainText("","background"));v.next.run();
        assert b.listener==null&&b.reads==before;
        v.focus=true;v.next.run();assert !Link.received.has("put");
        v.listener.onViewDetachedFromWindow(v);
        assert v.next==null&&b.listener==null;
        System.out.println("Foreground, two-way sync, no echo, sensitive flag, focus loss and detach OK");
    }
}
"""
}
cp = os.pathsep.join(['.work/android/java1130','.work/deps/json-test.jar'])
with TemporaryDirectory(dir='.work') as folder:
    files=[]
    for name,src in sources.items():
        path=Path(folder)/(name+'.java')
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_text('package '+name.rsplit('/',1)[0].replace('/','.')+';\n'+src,encoding='utf8')
        files.append(str(path))
    subprocess.run(['javac','-encoding','UTF-8','-cp',cp,'-d',folder,*files],check=True)
    subprocess.run(['java','-ea','-cp',folder+os.pathsep+cp,'box.mobile.ClipTest'],check=True)
