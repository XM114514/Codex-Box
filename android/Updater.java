package box.mobile;
import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.widget.*;
import android.provider.Settings;
import java.io.*;
import java.net.*;
import javax.net.ssl.HttpsURLConnection;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;

public final class Updater {
    private static final String URL_BASE="https://github.com/XM114514/Codex-Box/releases/latest/download/";
    private static final AtomicBoolean busy=new AtomicBoolean();
    private static final Set<TextView> versions=Collections.newSetFromMap(new WeakHashMap<>());
    private static long last;
    private static String offered="";
    private static ReleaseInfo available;
    private static boolean manualRequest;

    static void boot(Activity a){
        // Drop only the obsolete update credential. Pairing and account data are independent.
        a.getSharedPreferences("vault",0).edit().remove("github").apply();
        if(last==0||android.os.SystemClock.elapsedRealtime()-last>=60000)check(a,false);
        else if(available!=null)offer(a,false);
    }
    static void manual(Activity a){
        if(available!=null)offer(a,true);else check(a,true);
    }
    static void bind(Activity a,TextView view){
        versions.add(view);
        dot(view);
        view.setOnClickListener(v->manual(a));
    }
    private static void dot(TextView view){
        int d=Math.round(view.getResources().getDisplayMetrics().density*7);
        android.graphics.drawable.GradientDrawable mark=new android.graphics.drawable.GradientDrawable();
        mark.setShape(android.graphics.drawable.GradientDrawable.OVAL);
        mark.setColor(0xffff424f);mark.setBounds(0,0,d,d);
        view.setCompoundDrawablePadding(d);
        view.setCompoundDrawablesRelative(available!=null?mark:null,null,null,null);
    }
    private static void offer(Activity a,boolean manual){
        if(a.isFinishing()||a.isDestroyed()||available==null)return;
        if(!manual&&!a.hasWindowFocus()){
            // An onResume check can complete before the first frame, or behind an existing sheet.
            android.view.View decor=a.getWindow().getDecorView();
            decor.getViewTreeObserver().addOnWindowFocusChangeListener(
                new android.view.ViewTreeObserver.OnWindowFocusChangeListener(){
                    @Override public void onWindowFocusChanged(boolean focused){
                        if(!focused)return;
                        decor.getViewTreeObserver().removeOnWindowFocusChangeListener(this);
                        decor.post(()->offer(a,false));
                    }
                });
            return;
        }
        try{
            PackageInfo local=a.getPackageManager().getPackageInfo(a.getPackageName(),0);
            SharedPreferences prefs=a.getSharedPreferences("updates",0);
            int muted=prefs.getInt("mutedBuild",-1);
            ReleaseInfo release=available;
            if(!release.prompt(manual,local.versionCode,muted,offered))return;
            offered=release.version;
            Mobile.offer(a,local.versionName,release.version,muted==local.versionCode,
                value->prefs.edit().putInt("mutedBuild",value?local.versionCode:-1).apply(),
                ()->install(a,release));
        }catch(PackageManager.NameNotFoundException ignored){}
    }
    public interface Mute {void set(boolean value);}
    private static void toast(Activity a,String msg){a.runOnUiThread(()->Toast.makeText(a,msg,Toast.LENGTH_LONG).show());}
    private static final String API="https://api.github.com/repos/XM114514/Codex-Box/releases/";
    private static final String SLOT="release-token";
    static boolean configured(Activity a){return a.getSharedPreferences("vault",0).contains(SLOT);}
    static boolean token(Activity a,String text){
        if(!text.matches("[a-zA-Z0-9_]{0,256}")||!Vault.save(a,SLOT,text))return false;
        last=0;
        return true;
    }
    private interface Progress{void set(int percent);}
    private static byte[] get(String route,int max,String key,Progress progress) throws Exception{
        URL u=new URL(route);
        for(int n=0;n<4;n++){
            String host=u.getHost();
            if(!u.getProtocol().equals("https")||u.getPort()!=-1||u.getUserInfo()!=null||
                !(host.equals("github.com")||host.equals("api.github.com")||host.endsWith(".githubusercontent.com")))throw new IOException();
            HttpsURLConnection c=(HttpsURLConnection)u.openConnection();
            try{
                c.setConnectTimeout(10000);c.setReadTimeout(20000);c.setInstanceFollowRedirects(false);c.setUseCaches(false);
                c.setRequestProperty("User-Agent","CodexBox-Android");
                c.setRequestProperty("Accept","*/*");
                if(host.equals("api.github.com")&&!key.isEmpty()){
                    c.setRequestProperty("Authorization","Bearer "+key);
                    c.setRequestProperty("Accept",progress==null?"application/vnd.github+json":"application/octet-stream");
                }
                int status=c.getResponseCode();
                if(status==301||status==302||status==303||status==307||status==308){u=new URL(u,c.getHeaderField("Location"));continue;}
                if(status!=200||c.getContentLengthLong()>max)throw new IOException();
                try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
                    byte[] buf=new byte[65536];int count,shown=-1;long length=c.getContentLengthLong();
                    while((count=in.read(buf))!=-1){
                        if(out.size()+count>max)throw new IOException();
                        out.write(buf,0,count);
                        if(progress!=null&&length>0){
                            int percent=(int)Math.min(100,out.size()*100L/length);
                            if(shown!=percent){shown=percent;progress.set(percent);}
                        }
                    }
                    return out.toByteArray();
                }
            }finally{c.disconnect();}
        }
        throw new IOException();
    }
    private static ReleaseInfo latest(Activity a) throws Exception{
        String key=Vault.read(a,SLOT);
        if(key.isEmpty())return ReleaseInfo.parse(new String(get(URL_BASE+"SHA256SUMS.txt",16384,key,null),"UTF-8"));
        org.json.JSONObject meta=new org.json.JSONObject(new String(get(API+"latest",2097152,key,null),"UTF-8"));
        if(meta.getBoolean("draft")||meta.getBoolean("prerelease"))throw new IOException();
        org.json.JSONArray assets=meta.getJSONArray("assets");
        for(int i=0;i<assets.length();i++){
            org.json.JSONObject asset=assets.getJSONObject(i);
            String name=asset.getString("name");
            if(!name.endsWith(".apk"))continue;
            String digest=asset.getString("digest");
            if(!digest.startsWith("sha256:"))throw new IOException();
            ReleaseInfo result=ReleaseInfo.parse(digest.substring(7)+"  "+name);
            result.asset=asset.getLong("id");return result;
        }
        throw new IOException();
    }
    private static void check(Activity a,boolean manual){
        manualRequest|=manual;
        if(!busy.compareAndSet(false,true))return;
        last=android.os.SystemClock.elapsedRealtime();
        new Thread(()->{
            try{
                ReleaseInfo next=latest(a);
                String installed=a.getPackageManager().getPackageInfo(a.getPackageName(),0).versionName;
                boolean newer=next.newer(installed);
                a.runOnUiThread(()->{
                    boolean ask=manualRequest;manualRequest=false;busy.set(false);
                    available=newer?next:null;
                    for(TextView view:versions)dot(view);
                    if(newer)offer(a,ask);
                    else if(ask)toast(a,"已是最新版本");
                });
            }catch(Exception e){
                a.runOnUiThread(()->{
                    busy.set(false);
                    if(manualRequest)toast(a,"暂时无法检查更新，请检查网络或自定义令牌");
                    manualRequest=false;
                });
            }
        },"Release check").start();
    }
    @SuppressWarnings("deprecation")
    private static void install(Activity a,ReleaseInfo release){
        String version=release.version;
        if(!a.getPackageManager().canRequestPackageInstalls()){
            toast(a,"允许本应用安装更新后，返回再次点击版本号");
            try{a.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+a.getPackageName())));}catch(Exception ignored){}
            return;
        }
        if(!busy.compareAndSet(false,true))return;
        LinearLayout content=new LinearLayout(a);content.setOrientation(LinearLayout.VERTICAL);
        TextView label=new TextView(a);label.setText("正在连接 GitHub…");label.setGravity(android.view.Gravity.CENTER);
        label.setTextColor(Sheet.color(a,"Text",Sheet.dark(a)?0xffffffff:0xff202126));
        ProgressBar bar=new ProgressBar(a,null,android.R.attr.progressBarStyleHorizontal);
        bar.setIndeterminate(true);bar.setMax(100);
        content.addView(label);content.addView(bar);
        Sheet sheet=new Sheet.Builder(a).setTitle("更新至 "+version).setView(content).show();
        new Thread(()->{
            try{
                String key=Vault.read(a,SLOT);
                String path=release.asset>0&&!key.isEmpty()?API+"assets/"+release.asset:URL_BASE+"CodexBox-"+version+".apk";
                byte[] bytes=get(path,33554432,key,n->a.runOnUiThread(()->{
                    bar.setIndeterminate(false);bar.setProgress(n,true);
                    label.setText(n==100?"正在验证签名…":"下载中 · "+n+"%");
                }));
                StringBuilder sum=new StringBuilder();
                for(byte b:MessageDigest.getInstance("SHA-256").digest(bytes))sum.append(String.format(Locale.ROOT,"%02x",b&255));
                if(!release.digest.equals(sum.toString()))throw new IOException();
                File file=PackageFile.file(a);
                try(FileOutputStream out=new FileOutputStream(file)){out.write(bytes);}
                PackageManager pm=a.getPackageManager();
                PackageInfo p=pm.getPackageArchiveInfo(file.getAbsolutePath(),PackageManager.GET_SIGNATURES);
                PackageInfo mine=pm.getPackageInfo(a.getPackageName(),PackageManager.GET_SIGNATURES);
                if(p==null||p.versionCode<=mine.versionCode||!version.equals(p.versionName)||!mine.packageName.equals(p.packageName)||
                    mine.signatures==null||!Arrays.equals(p.signatures,mine.signatures))throw new IOException();
                Intent intent=new Intent(Intent.ACTION_VIEW).setDataAndType(PackageFile.uri(),"application/vnd.android.package-archive")
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION|Intent.FLAG_ACTIVITY_NEW_TASK);
                a.startActivity(intent);
            }catch(Exception e){toast(a,"更新失败，请检查网络、签名和安装权限");}
            finally{busy.set(false);a.runOnUiThread(()->{if(!a.isDestroyed()&&sheet.isShowing())sheet.dismiss();});}
        },"APK update").start();
    }
}
