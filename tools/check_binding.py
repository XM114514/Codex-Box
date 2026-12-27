"""Run the APK's compiled Link against an in-memory Activity, vault and transport.
Requires JDK 21, SDK 35, org.json and the javac output of android/build.py.
"""
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

stubs = {
"android/content/Context": "public class Context {}",
"android/os/SystemClock": """
public class SystemClock {
    public static long now=11000;
    public static long elapsedRealtime(){return now;}
}""",
"android/view/View": """
public class View {
    public interface OnAttachStateChangeListener{
        void onViewAttachedToWindow(View v);
        void onViewDetachedFromWindow(View v);
    }
    public OnAttachStateChangeListener observer;
    public Runnable pending;
    public boolean shown=true,attached=true;
    public boolean isShown(){return shown;}
    public boolean isAttachedToWindow(){return attached;}
    public int getWindowVisibility(){return 0;}
    public boolean post(Runnable r){r.run();return true;}
    public boolean postDelayed(Runnable r,long ms){pending=r;return true;}
    public boolean removeCallbacks(Runnable r){pending=null;return true;}
    public void addOnAttachStateChangeListener(OnAttachStateChangeListener l){observer=l;}
}""",
"android/widget/TextView": """
public class TextView extends android.view.View {
    private CharSequence text="";
    public CharSequence getText(){return text;}
    public void setText(CharSequence value){text=value;}
    public void tick(){android.os.SystemClock.now+=3001;pending.run();}
}""",
"kotlin/Unit": "public class Unit {public static final Unit INSTANCE=new Unit();}",
"kotlin/jvm/functions/Function0": "public interface Function0 {Object invoke();}",
"cn/elaina/codexbox/ConsoleActivity": """
public class ConsoleActivity extends android.app.Activity {
    public static class Pane {
        public int updates;
        public void syncControls(){updates++;}
    }
    public String panelMode="displayOff";
    public Pane desk=new Pane();
    public int refreshed;
    private kotlin.jvm.functions.Function0 overview=()->{refreshed++;return kotlin.Unit.INSTANCE;};
}""",
"kotlin/jvm/functions/Function2": "public interface Function2 {Object invoke(Object result,Object error);}",
"android/os/Looper": "public class Looper { public static Looper getMainLooper(){return new Looper();} }",
"android/os/Handler": """
public class Handler {
    public Handler(Looper l){}
    public static Runnable delayed;
    public boolean postDelayed(Runnable r,long ms){delayed=r;return true;}
    public boolean post(Runnable r){r.run();return true;}
}""",
"android/view/Window": """public class Window {
    public View getDecorView(){return new View();}
}""",
"android/app/Activity": """
import android.content.SharedPreferences;
import java.util.*;
import java.lang.reflect.Proxy;
public class Activity extends android.content.Context {
    public android.view.Window getWindow(){return new android.view.Window();}
    private static Map<String,Object> data=new HashMap<>();
    public boolean isFinishing(){return false;}
    public boolean isDestroyed(){return false;}
    public SharedPreferences getSharedPreferences(String name,int mode){
        ClassLoader loader=getClass().getClassLoader();
        Object ed=Proxy.newProxyInstance(loader,new Class[]{SharedPreferences.Editor.class},(p,m,a)->{
            switch(m.getName()){
                case "commit":return true;
                case "apply":return null;
                case "remove":data.remove(a[0]);break;
                default:data.put((String)a[0],a[1]);
            }
            return p;
        });
        return (SharedPreferences)Proxy.newProxyInstance(loader,new Class[]{SharedPreferences.class},(p,m,a)->
            m.getName().equals("edit")?ed:data.getOrDefault(a[0],a[1]));
    }
}""",
"box/mobile/BindingTest": """
import android.app.Activity;
import android.os.Handler;
import org.json.JSONObject;
class Vault {
    static String record="";
    static String read(android.content.Context a,String slot){return record;}
    static boolean save(android.content.Context a,String slot,String next){record=next;return true;}
}
class Options { static void load(Activity a){} }
class Updater { static void boot(Activity a){} }
public class BindingTest {
    public static class Server {
        int opens;
        boolean configured;
        int polls;
        boolean active=true;
        String mode="displayOff";
        private JSONObject caps=new JSONObject().put("displayMode","displayOff");
        public JSONObject getCapabilities(){return caps;}
        int statusReads;
        public void rpc(String name,JSONObject params,kotlin.jvm.functions.Function2 callback){
            if(name.equals("box/display")){
                assert params.has("renew");statusReads++;
                callback.invoke(new JSONObject().put("displayMode",mode),null);
                return;
            }
            assert name.equals("box/status") && params.getBoolean("identity");
            polls++;
            callback.invoke(new JSONObject().put("codex",false).put("codexRunning",active).put("login","chatgpt").put("route","ccProxyCustom"),null);
        }
        public boolean getConfigured(){return configured;}
        public boolean getReady(){return configured;}
        public void configure(String url,String token){
            assert url.equals("wss://192.168.10.20:48521") && token.equals("b".repeat(64));
            opens++;configured=true;
        }
        public void resume(){}
        public void disconnect(){configured=false;}
    }
    public static void main(String[] args)throws Exception{
        Activity phone=new Activity();
        assert Remote.full(0.0)&&!Remote.full(0.001)&&!Remote.full(null);
        assert java.util.Arrays.asList(Remote.intervals()).equals(java.util.Arrays.asList(1,2,3,10,15,60,300));
        JSONObject who=new JSONObject().put("email","a@example.org").put("id","A");
        assert Cloud.matches(who,"a@example.org","A");
        assert !Cloud.matches(who,"a@example.org","B")&&!Cloud.matches(who,"b@example.org","A");
        JSONObject path=new JSONObject();
        for(String name:new String[]{"old","latest","other"}){
            path.put(name,new JSONObject().put("parent",name.equals("latest")?"old":"").put("message",new JSONObject()
              .put("id",name).put("author",new JSONObject().put("role",name.equals("old")?"user":"assistant"))
              .put("content",new JSONObject().put("parts",new org.json.JSONArray().put(name)))));
        }
        org.json.JSONArray msgs=Cloud.messages(new JSONObject().put("mapping",path).put("current_node","latest")).getJSONArray("items");
        assert msgs.length()==2&&msgs.getJSONObject(0).getString("text").equals("old")&&msgs.getJSONObject(1).getString("text").equals("latest");
        System.out.println("Full quota / intervals / Chat identity and active branch OK");
        Server first=new Server();
        Link.start(phone,first);
        assert !Link.bound() && first.opens==0;
        JSONObject state=new JSONObject().put("codex",false).put("codexRunning",true);
        assert Link.state(state).equals("已启动");
        assert Link.login(state.put("login","api")).contains("API");
        assert Link.route(state.put("route","magpie")).contains("Magpie");
        assert Link.route(state.put("route","ccOfficial")).contains("官方");
        assert Link.route(state.put("route","thirdParty")).contains("第三方 API");
        state.put("login","chatgpt").put("email","user@example.org");
        assert Link.login(state).contains("user@example.org") && Link.route(state).contains("第三方 API");
        phone.getSharedPreferences("appearance",0).edit().putBoolean("private",true).commit();
        assert !Link.login(state).contains("@");
        assert Link.state(state.put("codexRunning",false)).equals("未启动");
        assert Link.state(new JSONObject()).equals("状态未知");
        String original=new JSONObject().put("url","wss://192.168.10.20:48521")
                .put("token","b".repeat(64)).put("key","c".repeat(80)).toString();
        Vault.record=original;
        Link.start(phone,first);
        assert Link.bound() && !Link.paused() && first.opens==1;
        android.widget.TextView view=new android.widget.TextView();
        android.widget.TextView identity=new android.widget.TextView(),channel=new android.widget.TextView();
        Link.status(view,identity,channel);
        assert first.polls==1 && view.getText().toString().contains("已启动");
        first.active=false;
        view.tick();
        assert first.polls==2 && view.getText().equals("未启动");
        view.shown=false;
        view.tick();
        assert first.polls==2;
        first.active=true;view.shown=true;
        view.tick();
        assert first.polls==3 && channel.getText().toString().contains("第三方 API") && identity.getText().equals("已隐藏");
        view.observer.onViewDetachedFromWindow(view);
        assert view.pending==null;
        System.out.println("Status RPC / active / stopped / hidden / resumed / detached OK");
        Runnable delayed=Handler.delayed;
        Link.pause(phone);
        delayed.run();
        assert !Link.online() && Link.bound() && Link.paused() && first.opens==1;
        assert original.equals(Vault.record);
        for(String key:new String[]{"bound","paused"}){
            var field=Link.class.getDeclaredField(key);field.setAccessible(true);field.set(null,false);
        }
        phone=new Activity();
        Server second=new Server();
        Link.start(phone,second);
        assert Link.paused() && Link.bound() && second.opens==0;
        assert Link.url(phone).equals("wss://192.168.10.20:48521");
        Link.resume(phone);
        assert Link.online() && Link.bound() && !Link.paused() && second.opens==1;
        Link.start(phone,second);
        assert second.opens==1;
        Server third=new Server();
        Link.start(new Activity(),third);
        assert third.opens==1 && Link.online() && original.equals(Vault.record);
        System.out.println("Start / pause / pending retry / restore / resume / reopen OK");
        var panel=new cn.elaina.codexbox.ConsoleActivity();
        Link.watchDisplay(panel,"displayOff");
        Handler.delayed.run();
        assert third.statusReads==1 && panel.panelMode.equals("displayOff") && panel.refreshed==0;
        third.mode="normal";
        Handler.delayed.run();
        assert third.statusReads==2 && panel.panelMode.equals("normal");
        assert panel.desk.updates==1 && panel.refreshed==1;
        assert third.getCapabilities().getString("displayMode").equals("normal");
        Link.rememberDisplay("privacyScreen");
        assert third.getCapabilities().getString("displayMode").equals("privacyScreen");
        panel.panelMode="privacyScreen";
        Link.watchDisplay(panel,"privacyScreen");
        var pending=Handler.delayed;
        Link.watchDisplay(panel,"normal");
        pending.run();
        assert third.statusReads==2 && panel.refreshed==1;
        System.out.println("Display mode / PC restore / stale callback OK");
    }
}"""
}

sdk = Path(os.environ.get("ANDROID_HOME", "D:/Program/Code/AndroidSDK"))
cp = os.pathsep.join(map(str, [Path(".work/android/java1180"), Path(".work/deps/json-test.jar"), sdk/"platforms/android-35/android.jar"]))
with TemporaryDirectory(dir=".work") as temp:
    sources=[]
    for name,source in stubs.items():
        file=Path(temp)/(name+".java")
        file.parent.mkdir(exist_ok=True,parents=True)
        file.write_text("package "+name.rsplit("/",1)[0].replace("/",".")+";\n"+source, encoding="utf8")
        sources.append(file)
    subprocess.run(["javac","-encoding","UTF-8","-cp",cp,"-d",temp,*sources],check=True)
    subprocess.run(["java","-ea","-cp",temp+os.pathsep+cp,"box.mobile.BindingTest"],check=True)
