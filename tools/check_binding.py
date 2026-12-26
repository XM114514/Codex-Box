"""Run the APK's compiled Link against an in-memory Activity, vault and transport.
Requires JDK 21, SDK 35, org.json and the javac output of android/build.py.
"""
import os
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

stubs = {
"android/content/Context": "public class Context {}",
"android/os/Looper": "public class Looper { public static Looper getMainLooper(){return new Looper();} }",
"android/os/Handler": """
public class Handler {
    public Handler(Looper l){}
    public static Runnable delayed;
    public boolean postDelayed(Runnable r,long ms){delayed=r;return true;}
    public boolean post(Runnable r){r.run();return true;}
}""",
"android/app/Activity": """
import android.content.SharedPreferences;
import java.util.*;
import java.lang.reflect.Proxy;
public class Activity extends android.content.Context {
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
        Server first=new Server();
        Link.start(phone,first);
        assert !Link.bound() && first.opens==0;
        JSONObject state=new JSONObject().put("codex",false).put("codexRunning",true);
        assert Link.state(state).equals("已启动");
        assert Link.state(state.put("login","custom")).contains("第三方 API");
        assert Link.state(state.put("login","openai")).contains("OpenAI API");
        state.put("login","chatgpt").put("email","user@example.org");
        assert Link.state(state).contains("user@example.org");
        phone.getSharedPreferences("appearance",0).edit().putBoolean("private",true).commit();
        assert !Link.state(state).contains("@");
        assert Link.state(state.put("codexRunning",false)).equals("未启动");
        assert Link.state(new JSONObject()).equals("状态未知");
        String original=new JSONObject().put("url","wss://192.168.10.20:48521")
                .put("token","b".repeat(64)).put("key","c".repeat(80)).toString();
        Vault.record=original;
        Link.start(phone,first);
        assert Link.bound() && !Link.paused() && first.opens==1;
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
    }
}"""
}

sdk = Path(os.environ.get("ANDROID_HOME", "D:/Program/Code/AndroidSDK"))
cp = os.pathsep.join(map(str, [Path(".work/android/java1100"), Path(".work/deps/json-test.jar"), sdk/"platforms/android-35/android.jar"]))
with TemporaryDirectory(dir=".work") as temp:
    sources=[]
    for name,source in stubs.items():
        file=Path(temp)/(name+".java")
        file.parent.mkdir(exist_ok=True,parents=True)
        file.write_text("package "+name.rsplit("/",1)[0].replace("/",".")+";\n"+source, encoding="utf8")
        sources.append(file)
    subprocess.run(["javac","-encoding","UTF-8","-cp",cp,"-d",temp,*sources],check=True)
    subprocess.run(["java","-ea","-cp",temp+os.pathsep+cp,"box.mobile.BindingTest"],check=True)
