"""Replay IME callbacks against the built Android class. Never inject keys on the host."""
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import subprocess

stubs = {
"android/content/Context":"public class Context {}",
"android/app/Activity":"""
public class Activity extends android.content.Context {
    public final android.view.inputmethod.InputMethodManager manager=new android.view.inputmethod.InputMethodManager();
    public <T>T getSystemService(Class<T> kind){return kind.cast(manager);}
}""",
"android/os/Build": "public class Build {public static class VERSION {public static int SDK_INT=35;}}",
"android/view/View":"""
public class View {
    public View(android.content.Context context){}
    public boolean focused=true;
    public boolean isAttachedToWindow(){return true;}
    public boolean hasFocus(){return focused;}
    public boolean window=true;
    public boolean hasWindowFocus(){return window;}
    public boolean postDelayed(Runnable r,long ms){r.run();return true;}
    public void onWindowFocusChanged(boolean active){window=active;}
    public boolean isShown(){return true;}
    public void setFocusableInTouchMode(boolean flag){}
    public void setImportantForAccessibility(int flag){}
    public void setSaveEnabled(boolean flag){}
    public void setImportantForAutofill(int flag){}
}""",
"android/text/Editable":"public interface Editable {void clear();}",
"android/view/inputmethod/InputMethodManager":"""
public class InputMethodManager {
    public int shown,attempts;
    public boolean isActive(android.view.View v){return ++attempts>2;}
    public boolean showSoftInput(android.view.View v,int flags){shown++;return true;}
}""",
"android/view/inputmethod/EditorInfo":"""
public class EditorInfo {
    public int initialSelStart,initialSelEnd,inputType,imeOptions;
}""",
"android/view/inputmethod/InputConnection":"""
public interface InputConnection {
    boolean setComposingText(CharSequence text,int pos);
    boolean finishComposingText();
    boolean commitText(CharSequence text,int pos);
    boolean deleteSurroundingText(int left,int right);
    boolean performEditorAction(int action);
}""",
"android/view/inputmethod/BaseInputConnection":"""
public abstract class BaseInputConnection implements InputConnection {
    public BaseInputConnection(android.view.View view,boolean full){}
    public boolean setComposingText(CharSequence text,int pos){return true;}
    public boolean finishComposingText(){return true;}
    public boolean deleteSurroundingText(int left,int right){return true;}
    public android.text.Editable getEditable(){return ()->{};}
}""",
"box/mobile/Remote":"""
public class Remote {
    static org.json.JSONObject args(Object... pairs){
        var params=new org.json.JSONObject();
        for(int i=0;i<pairs.length;i+=2)params.put((String)pairs[i],pairs[i+1]);
        return params;
    }
}""",
"box/mobile/ImeTest":"""
import android.app.Activity;
import android.view.View;
import android.view.inputmethod.*;
import org.json.JSONObject;
public class ImeTest {
    static class Pane extends View {
        Pane(Activity a){super(a);}
        java.util.List<JSONObject> packets=new java.util.ArrayList<>();
        private void send(JSONObject command){packets.add(command);}
    }
    public static void main(String[] args)throws Exception{
        var a=new Activity();
        var pane=new Pane(a);
        var ctor=RemoteIme.class.getDeclaredConstructor(Activity.class,View.class);
        ctor.setAccessible(true);
        var view=ctor.newInstance(a,pane);
        view.window=false;
        var waiting=RemoteIme.class.getDeclaredField("waitingForWindow");waiting.setAccessible(true);
        waiting.setBoolean(view,true);
        view.onWindowFocusChanged(false);
        assert a.manager.shown==0;
        view.onWindowFocusChanged(true);
        assert a.manager.shown==1&&a.manager.attempts==3;
        view.onWindowFocusChanged(false);
        view.onWindowFocusChanged(true);
        assert a.manager.shown==1;
        var editor=new EditorInfo();
        var ime=view.onCreateInputConnection(editor);
        assert view.onCheckIsTextEditor() && editor.inputType==1;
        ime.setComposingText("n",1);
        ime.setComposingText("nihao",1);
        ime.deleteSurroundingText(1,0);
        ime.performEditorAction(0);
        assert pane.packets.isEmpty();
        ime.commitText("你好",1);
        ime.finishComposingText();
        ime.setComposingText("quxiao",1);
        ime.finishComposingText();
        ime.commitText("A",1);
        ime.deleteSurroundingText(1,0);
        ime.performEditorAction(0);
        var sent=pane.packets;
        assert sent.size()==4;
        assert sent.get(0).getString("text").equals("你好");
        assert sent.get(1).getString("text").equals("A");
        assert sent.get(2).getJSONArray("keys").get(0).equals("Backspace");
        assert sent.get(3).getJSONArray("keys").get(0).equals("Enter");
        var message="a".repeat(1023)+"😀";
        ime.commitText(message,1);
        assert sent.get(4).getString("text").length()==1023;
        assert sent.get(5).getString("text").equals("😀");
        view.focused=false;
        ime.commitText("ignored",1);
        assert sent.size()==6;
        System.out.println("IME composing/cancel, commit, English, keys, Unicode boundaries and focus loss OK");
    }
}"""
}

sdk = Path(os.environ.get('ANDROID_HOME', 'D:/Program/Code/AndroidSDK'))
cp = os.pathsep.join(['.work/android/java1180', '.work/deps/json-test.jar', str(sdk/'platforms/android-35/android.jar')])
with TemporaryDirectory(dir='.work') as tmp:
    files = []
    for name, code in stubs.items():
        file = Path(tmp)/(name+'.java')
        file.parent.mkdir(exist_ok=True,parents=True)
        file.write_text('package '+name.rsplit('/',1)[0].replace('/', '.')+';\n'+code, encoding='utf8')
        files.append(str(file))
    subprocess.run(['javac','-encoding','UTF-8','-cp',cp,'-d',tmp,*files],check=True)
    subprocess.run(['java','-ea','-cp',tmp+os.pathsep+cp,'box.mobile.ImeTest'],check=True)
