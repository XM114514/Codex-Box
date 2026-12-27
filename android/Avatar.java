package box.mobile;

import android.app.Activity;
import android.graphics.*;
import android.graphics.drawable.BitmapDrawable;
import android.widget.TextView;
import java.net.URL;
import java.io.File;
import java.io.FileOutputStream;
import java.security.MessageDigest;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import android.widget.Toast;
import org.json.JSONObject;

/** Profile requests stay on ChatGPT. Image fetches never carry account headers. */
public final class Avatar {
    private static final ExecutorService worker=Executors.newFixedThreadPool(2);
    private static final ExecutorService disk=Executors.newSingleThreadExecutor();
    private static final Map<String,List<Completion>> pending=new HashMap<>();
    private interface Completion { void accept(Bitmap image,String message); }
    // Keys are scoped to both the workspace and the user. Never persist the bearer or a signed URL.
    static File thumb(Activity a,String key)throws Exception{
        byte[] digest=MessageDigest.getInstance("SHA-256").digest(key.getBytes(StandardCharsets.UTF_8));
        return new File(a.getCacheDir(),"portrait-"+android.util.Base64.encodeToString(digest,11)+".png");
    }
    private static void save(Activity a,String key,Bitmap image){
        try{
            File dest=thumb(a,key),tmp=new File(dest.getPath()+".part");
            try(FileOutputStream f=new FileOutputStream(tmp)){
                if(!image.compress(Bitmap.CompressFormat.PNG,100,f))return;
            }
            if(!tmp.renameTo(dest))tmp.delete();
            File[] files=a.getCacheDir().listFiles((dir,name)->name.startsWith("portrait-"));
            if(files!=null)for(File f:files)if(System.currentTimeMillis()-f.lastModified()>604800000L)f.delete();
        }catch(Exception ignored){}
    }
    private static final android.util.LruCache<String,Bitmap> images=new android.util.LruCache<>(32);
    private static final android.util.LruCache<String,Long> failures=new android.util.LruCache<>(64);
    private static final android.util.LruCache<String,String> profilePictures=new android.util.LruCache<>(64);
    public static void remember(JSONObject claims){
        if(claims==null)return;
        Set<String> candidates=new LinkedHashSet<>();
        Portraits.collect(candidates,claims);
        if(candidates.isEmpty())return;
        String url=candidates.iterator().next();
        String email=claims.optString("email","");
        JSONObject auth=claims.optJSONObject("https://api.openai.com/auth");
        if(auth==null||email.isEmpty()||url.isEmpty()||url.length()>4096)return;
        String id=auth.optString("chatgpt_account_id","");
        if(id.isEmpty())return;
        String key=key(id,email);
        profilePictures.put(key,url);
        failures.remove(key);
    }
    private static String field(Object account,String name)throws Exception{
        Object value=account.getClass().getMethod("get"+name).invoke(account);
        return value instanceof String?(String)value:"";
    }
    private static boolean hidden(Activity a){return a.getSharedPreferences("appearance",0).getBoolean("private",false);}
    private static void draw(Activity a,TextView label,Bitmap bitmap){
        if(!hidden(a)&&!a.isDestroyed()&&bitmap!=null){
            label.setText("");
            label.setBackground(new BitmapDrawable(a.getResources(),bitmap));
        }
    }
    private static String key(String id,String email){
        return id+"|"+email.trim().toLowerCase(Locale.ROOT);
    }
    private static final android.util.LruCache<String,Long> checked=new android.util.LruCache<>(32);
    private static final Set<TextView> busy=Collections.newSetFromMap(new WeakHashMap<TextView,Boolean>());
    private static void notice(Activity a,String message){
        if(!a.isDestroyed()&&!a.isFinishing()&&!hidden(a))Toast.makeText(a,message,Toast.LENGTH_SHORT).show();
    }
    public static void bind(Activity a,TextView label,Object card){
        if(hidden(a))return;
        label.setContentDescription("刷新此账号的头像");
        label.setOnClickListener(v->refresh(a,label,card,true));
        refresh(a,label,card,false);
    }
    private static Object current(Object card)throws Exception{
        return card.getClass().getMethod("getAccount").invoke(card);
    }
    private static void refresh(Activity a,TextView label,Object card,boolean manual){
        if(hidden(a)||a.isDestroyed()||a.isFinishing())return;
        if(busy.contains(label)){
            if(manual)notice(a,"正在获取头像");
            return;
        }
        try{
            Object account=current(card);
            String id=field(account,"Id"),token=field(account,"Token"),email=field(account,"Email");
            if(id.isEmpty()||token.isEmpty()){
                if(manual)notice(a,"请先刷新账号登录状态");
                return;
            }
            String key=key(id,email);
            Bitmap cached=images.get(key);
            if(cached!=null)draw(a,label,cached);
            Long last=checked.get(key);
            if(!manual&&cached!=null&&last!=null&&android.os.SystemClock.elapsedRealtime()-last<1800000)return;
            if(manual)notice(a,"正在刷新头像");
            busy.add(label);
            Completion finish=(ready,message)->{
                if(message!=null)busy.remove(label);
                if(a.isDestroyed()||a.isFinishing()||hidden(a))return;
                try{
                    Object next=current(card);
                    if(!key.equals(key(field(next,"Id"),field(next,"Email"))))return;
                    if(message!=null&&!token.equals(field(next,"Token"))&&ready==null){
                        failures.remove(key);
                        refresh(a,label,card,manual);return;
                    }
                }catch(Exception ignored){return;}
                draw(a,label,ready);
                if(manual&&message!=null)notice(a,message);
            };
            List<Completion> same=pending.get(key);
            if(same!=null){same.add(finish);return;}
            List<Completion> callbacks=new ArrayList<>();
            callbacks.add(finish);pending.put(key,callbacks);
            disk.execute(()->{
                if(cached==null&&!hidden(a))try{
                    File file=thumb(a,key);
                    long age=System.currentTimeMillis()-file.lastModified();
                    if(age>=0&&age<604800000L&&file.length()>0&&file.length()<150000){
                        Bitmap local=BitmapFactory.decodeFile(file.getPath());
                        if(local!=null&&local.getWidth()==144&&local.getHeight()==144){
                            images.put(key,local);
                            checked.put(key,android.os.SystemClock.elapsedRealtime()-age);
                            a.runOnUiThread(()->{for(Completion c:callbacks)c.accept(local,null);});
                        }
                    }
                }catch(Exception ignored){}
                worker.execute(()->{
                Bitmap image=images.get(key);
                String result="头像已刷新";
                Long recent=checked.get(key),failed=failures.get(key);
                long now=android.os.SystemClock.elapsedRealtime();
                boolean fresh=image!=null&&recent!=null&&now-recent<1800000;
                boolean retry=failed==null||now-failed>=30000;
                if(!hidden(a)&&(manual||(!fresh&&retry))){
                    try{
                        String known=profilePictures.get(key);
                        // A verified login may already include an avatar. Cold start can skip /me.
                        if(!manual&&image==null&&known!=null)try{
                            URL url=new URL(known);
                            if(Portraits.safe(url))image=decode(Portraits.download(url));
                        }catch(Exception ignored){}
                        if(image==null||manual||!fresh&&recent!=null)image=load(id,email,token,known);
                        images.put(key,image);
                        checked.put(key,now);
                        failures.remove(key);
                        final Bitmap latest=image;
                        disk.execute(()->save(a,key,latest));
                    }catch(Exception ex){
                        failures.put(key,now);
                        result=ex instanceof Portraits.Failure?ex.getMessage():"头像刷新失败，请稍后重试";
                    }
                }
                final Bitmap ready=image;
                final String message=result;
                a.runOnUiThread(()->{
                    pending.remove(key);
                    for(Completion c:callbacks)c.accept(ready,message);
                });
                });
            });
        }catch(Exception ignored){busy.remove(label);if(manual)notice(a,"无法读取账号资料");}
    }
    static Bitmap load(String id,String email,String token,String saved)throws Exception{
        JSONObject claims=null;
        try{
            String payload=token.split("\\.")[1];
            claims=new JSONObject(new String(android.util.Base64.decode(payload,android.util.Base64.URL_SAFE),StandardCharsets.UTF_8));
        }catch(Exception ignored){}
        return Portraits.resolve(email,claims,saved,new Portraits.Source<Bitmap>(){
            public JSONObject profile()throws Exception{return Portraits.profile(id,token);}
            public Bitmap image(URL url)throws Exception{return decode(Portraits.download(url));}
        });
    }
    private static Bitmap decode(byte[] bytes){
        BitmapFactory.Options opts=new BitmapFactory.Options();opts.inJustDecodeBounds=true;
        BitmapFactory.decodeByteArray(bytes,0,bytes.length,opts);
        int size=Math.max(opts.outWidth,opts.outHeight);
        if(size<1||size>8192)return null;
        opts.inJustDecodeBounds=false;opts.inSampleSize=1;
        while(size/opts.inSampleSize>384)opts.inSampleSize*=2;
        Bitmap source=BitmapFactory.decodeByteArray(bytes,0,bytes.length,opts);
        if(source==null)return null;
        Bitmap out=Bitmap.createBitmap(144,144,Bitmap.Config.ARGB_8888);
        BitmapShader shader=new BitmapShader(source,Shader.TileMode.CLAMP,Shader.TileMode.CLAMP);
        float scale=144f/Math.min(source.getWidth(),source.getHeight());
        Matrix matrix=new Matrix();matrix.setScale(scale,scale);
        matrix.postTranslate(72-source.getWidth()*scale/2,72-source.getHeight()*scale/2);
        shader.setLocalMatrix(matrix);
        Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);paint.setShader(shader);
        new Canvas(out).drawCircle(72,72,72,paint);
        return out;
    }
}
