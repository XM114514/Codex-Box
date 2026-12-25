package box.mobile;
import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.widget.*;
import android.provider.Settings;
import android.text.InputType;
import java.io.*;
import java.net.*;
import javax.net.ssl.HttpsURLConnection;
import java.security.MessageDigest;
import org.json.*;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;

public final class Updater {
    private static final String URL_BASE="https://api.github.com/repos/XM114514/Codex-Box/releases/";
    private static final AtomicBoolean busy=new AtomicBoolean();
    private static volatile long last;
    private static volatile String status="尚未检查";
    static void boot(Activity a){
        long now=android.os.SystemClock.elapsedRealtime();
        if(last==0||now-last>=60000)check(a,false);
    }
    static void settings(Activity a){
        boolean linked=!Vault.read(a,"github").isEmpty();
        new AlertDialog.Builder(a).setTitle("Codex Box 1.8.1")
          .setMessage(linked?status+"。已启用启动检查。安装前将验证文件摘要、包名与签名。":"私库更新需提供仅限 XM114514/Codex-Box 的细粒度令牌，Contents 只读。令牌由 Android Keystore 保护。")
          .setPositiveButton(linked?"检查更新":"配置令牌",(d,i)->{if(linked)check(a,true);else configure(a);})
          .setNegativeButton("关闭",null)
          .setNeutralButton(linked?"移除令牌":"创建令牌",(d,i)->{
              if(linked)Vault.save(a,"github","");
              else try{a.startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse("https://github.com/settings/personal-access-tokens/new")));}catch(Exception e){toast(a,"请在 GitHub 设置里创建令牌");}
          }).show();
    }
    private static void configure(Activity a){
        EditText field=new EditText(a);field.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
        field.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO);field.setHint("github_pat_…");
        AlertDialog d=new AlertDialog.Builder(a).setTitle("只读令牌").setView(field).setNegativeButton("取消",null)
          .setPositiveButton("保存并检测",(x,i)->{
              String key=field.getText().toString().trim();field.getText().clear();
              if(!key.matches("github_pat_[A-Za-z0-9_]{30,240}")||!Vault.save(a,"github",key)){toast(a,"请检查细粒度令牌或系统密钥库");return;}
              check(a,true);
          }).create();
        d.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_SECURE);d.show();
    }
    private static void toast(Activity a,String msg){a.runOnUiThread(()->Toast.makeText(a,msg,Toast.LENGTH_LONG).show());}
    private static byte[] get(String route,String key,int max) throws Exception{
        URL u=new URL(URL_BASE+route);
        for(int n=0;n<4;n++){
            if(!u.getProtocol().equals("https"))throw new IOException();
            HttpsURLConnection c=(HttpsURLConnection)u.openConnection();
            try{
                c.setConnectTimeout(10000);c.setReadTimeout(20000);c.setInstanceFollowRedirects(false);c.setUseCaches(false);
                c.setRequestProperty("User-Agent","CodexBox-Android");
                c.setRequestProperty("Accept",route.equals("latest")?"application/vnd.github+json":"application/octet-stream");
                if(n==0)c.setRequestProperty("Authorization","Bearer "+key);
                int status=c.getResponseCode();
                if(status==302||status==307){u=new URL(u,c.getHeaderField("Location"));continue;}
                if(status!=200||c.getContentLengthLong()>max)throw new IOException();
                try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
                    byte[] buf=new byte[32768];int count;
                    while((count=in.read(buf))!=-1){
                        if(out.size()+count>max)throw new IOException();
                        out.write(buf,0,count);
                    }
                    return out.toByteArray();
                }
            }finally{c.disconnect();}
        }
        throw new IOException();
    }
    static void check(Activity a,boolean manual){
        if(!busy.compareAndSet(false,true))return;
        if(manual)toast(a,"正在检查版本…");
        new Thread(()->{
            try{
                String key=Vault.read(a,"github");
                if(key.isEmpty())return;
                last=android.os.SystemClock.elapsedRealtime();status="正在检查更新";
                JSONObject release=new JSONObject(new String(get("latest",key,1048576),"UTF-8"));
                if(release.getBoolean("draft")||release.getBoolean("prerelease"))throw new IOException();
                JSONArray list=release.getJSONArray("assets");
                for(int j=0;j<list.length();j++){
                    JSONObject asset=list.getJSONObject(j);
                    String name=asset.getString("name");
                    if(!name.matches("CodexBox-[0-9]+\\.[0-9]+\\.[0-9]+\\.apk"))continue;
                    String next=name.substring(9,name.length()-4);
                    String current=a.getPackageManager().getPackageInfo(a.getPackageName(),0).versionName;
                    if(!newer(next,current)){status="已是最新版本";if(manual)toast(a,"已是最新版本");return;}
                    status="发现新版本 "+next;
                    a.runOnUiThread(()->{
                        if(a.isFinishing()||a.isDestroyed())return;
                        new AlertDialog.Builder(a).setTitle("发现新版本 "+next)
                        .setMessage("当前版本 "+current+"。下载校验后由系统确认安装。")
                        .setNegativeButton("稍后",null).setPositiveButton("立即更新",(d,i)->install(a,key,asset,next)).show();
                    });
                    return;
                }
                throw new IOException();
            }catch(Exception e){last=0;status="检查失败，请检查网络与私库权限";if(manual)toast(a,"无法检查更新，请检查网络和私库只读权限");}
            finally{busy.set(false);}
        },"Release check").start();
    }
    private static boolean newer(String v,String old){
        String[] a=v.split("\\."),b=old.split("\\.");
        for(int i=0;i<3;i++){
            int x=Integer.parseInt(a[i]),y=Integer.parseInt(b[i]);
            if(x!=y)return x>y;
        }return false;
    }
    @SuppressWarnings("deprecation")
    private static void install(Activity a,String key,JSONObject asset,String version){
        if(!a.getPackageManager().canRequestPackageInstalls()){
            toast(a,"允许本应用安装更新后，返回再次点击检查更新");
            try{a.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+a.getPackageName())));}catch(Exception ignored){}
            return;
        }
        if(!busy.compareAndSet(false,true))return;
        toast(a,"正在下载并验证安装包…");
        new Thread(()->{
            try{
                byte[] bytes=get("assets/"+asset.getLong("id"),key,33554432);
                StringBuilder sum=new StringBuilder("sha256:");
                for(byte b:MessageDigest.getInstance("SHA-256").digest(bytes))sum.append(String.format(Locale.ROOT,"%02x",b&255));
                if(!asset.getString("digest").equals(sum.toString())||bytes.length!=asset.getLong("size"))throw new IOException();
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
            finally{busy.set(false);}
        },"APK update").start();
    }
}
