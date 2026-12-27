"""Exercise the compiled Avatar class on a cold and warm process. No real account, image or network."""
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

stubs = {
    'android/content/Context':'public class Context {}',
    'android/content/SharedPreferences':'''public interface SharedPreferences {
        boolean getBoolean(String name,boolean fallback);
    }''',
    'android/app/Activity':'''public class Activity extends android.content.Context {
        public boolean hidden;
        public java.io.File getCacheDir(){return new java.io.File(System.getProperty("cache"));}
        public android.content.SharedPreferences getSharedPreferences(String name,int mode){return (k,f)->hidden;}
        public android.content.res.Resources getResources(){return null;}
        public boolean isDestroyed(){return false;}
        public boolean isFinishing(){return false;}
        public final java.util.Queue<Runnable> queue=new java.util.concurrent.ConcurrentLinkedQueue<>();
        public void runOnUiThread(Runnable r){queue.add(r);}
        public void flush(){for(Runnable r;(r=queue.poll())!=null;)r.run();}
    }''',
    'android/os/SystemClock':'''public class SystemClock {
        public static long elapsedRealtime(){return System.nanoTime()/1000000;}
    }''',
    'android/util/Base64':'''public class Base64 {
        public static String encodeToString(byte[] bytes,int mode){
            assert mode==11;return java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(bytes);
        }
    }''',
    'android/util/LruCache':'''public class LruCache<K,V> extends java.util.concurrent.ConcurrentHashMap<K,V>{
        public LruCache(int limit){super(limit);}
    }''',
    'android/graphics/Bitmap':'''public class Bitmap{
        public static enum CompressFormat{PNG}
        public int getHeight(){return 144;}
        public int getWidth(){return 144;}
        public boolean compress(CompressFormat format,int quality,java.io.OutputStream out) throws Exception{
            out.write(1);return true;
        }
    }''',
    'android/graphics/BitmapFactory':'''public class BitmapFactory{
        public static Bitmap decodeFile(String name){return new Bitmap();}
    }''',
    'android/graphics/drawable/Drawable':'public class Drawable {}',
    'android/graphics/drawable/BitmapDrawable':'''public class BitmapDrawable extends Drawable{
        public BitmapDrawable(android.content.res.Resources r,android.graphics.Bitmap b){}
    }''',
    'android/widget/TextView':'''public class TextView{
        public boolean drawn;
        public void setContentDescription(CharSequence s){}
        public void setText(CharSequence s){}
        public void setBackground(android.graphics.drawable.Drawable d){drawn=true;}
        public void setOnClickListener(android.view.View.OnClickListener l){}
    }''',
    'box/mobile/Portraits':'''public class Portraits{
        static int requests;
        public interface Source<T>{}
        static class Failure extends Exception{}
        static Object resolve(String email,org.json.JSONObject claims,String saved,Source<?> src) throws Exception{
            requests++;Thread.sleep(60);return new android.graphics.Bitmap();
        }
    }''',
    'box/mobile/AvatarTest':'''import android.widget.TextView;
    import android.app.Activity;
    public class AvatarTest{
        public static final class Card{
            public Card getAccount(){return this;}
            public String getId(){return "workspace";}
            public String getEmail(){return "user@example.test";}
            public String getToken(){return "fixture";}
        }
        static void test(String mode)throws Exception{
            Activity a=new Activity();Card card=new Card();
            TextView first=new TextView(),other=new TextView();
            a.hidden=true;
            Avatar.bind(a,first,card);
            assert !first.drawn&&Portraits.requests==0;
            a.hidden=false;
            java.io.File cache=Avatar.thumb(a,"workspace|user@example.test");
            assert !cache.getName().contains("user");
            assert !cache.equals(Avatar.thumb(a,"another|user@example.test"));
            if(mode.equals("expired"))assert cache.setLastModified(System.currentTimeMillis()-3600000);
            Avatar.bind(a,first,card);Avatar.bind(a,other,card);
            int calls=mode.equals("warm")?0:1;
            for(int i=0;i<300;i++){
                Thread.sleep(10);a.flush();
                if(first.drawn&&other.drawn&&cache.isFile()&&Portraits.requests==calls&&
                        System.currentTimeMillis()-cache.lastModified()<60000)break;
            }
            assert cache.isFile()&&first.drawn&&other.drawn;
            Thread.sleep(130);a.flush();
            TextView memory=new TextView();
            Avatar.bind(a,memory,card);assert memory.drawn;
            assert Portraits.requests==calls:Portraits.requests;
            System.out.println(mode+": 3 bindings, profile requests="+calls);
        }
        public static void main(String[] args){
            try{test(args[0]);System.exit(0);}
            catch(Throwable e){e.printStackTrace();System.exit(1);}
        }
    }'''
}
sdk = Path(os.environ.get('ANDROID_HOME', 'D:/Program/Code/AndroidSDK'))
cp = os.pathsep.join(['.work/android/java1170', '.work/deps/json-test.jar', str(sdk/'platforms/android-35/android.jar')])
with TemporaryDirectory(dir='.work') as tmp:
    files = []
    for name, code in stubs.items():
        file = Path(tmp)/(name+'.java')
        file.parent.mkdir(exist_ok=True, parents=True)
        file.write_text('package '+name.rsplit('/',1)[0].replace('/', '.')+';\n'+code,encoding='utf8')
        files.append(str(file))
    subprocess.run(['javac','-encoding','UTF-8','-cp',cp,'-d',tmp,*files],check=True)
    for mode in ('cold','warm','expired'):
        subprocess.run(['java','-ea','-Dcache='+tmp,'-cp',tmp+os.pathsep+cp,'box.mobile.AvatarTest',mode],
                       check=True, timeout=12)
