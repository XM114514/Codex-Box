package box.mobile;

import android.app.Activity;
import android.graphics.*;
import android.graphics.drawable.BitmapDrawable;
import android.widget.TextView;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

/** Profile requests stay on ChatGPT. Image fetches never carry account headers. */
public final class Avatar {
    private static final ExecutorService worker=Executors.newFixedThreadPool(2);
    private static final android.util.LruCache<String,Bitmap> images=new android.util.LruCache<>(32);
    private static final android.util.LruCache<String,Long> failures=new android.util.LruCache<>(64);
    private static final android.util.LruCache<String,String> profilePictures=new android.util.LruCache<>(64);
    public static void remember(JSONObject claims){
        if(claims==null)return;
        String url=picture(claims);
        String email=claims.optString("email","");
        JSONObject auth=claims.optJSONObject("https://api.openai.com/auth");
        if(auth==null||email.isEmpty()||url.isEmpty()||url.length()>4096)return;
        String id=auth.optString("chatgpt_account_id","");
        if(id.isEmpty())return;
        String key=id+"|"+email;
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
    public static void bind(Activity a,TextView label,Object account){
        if(hidden(a))return;
        try{
            String id=field(account,"Id"),token=field(account,"Token");
            if(id.isEmpty()||token.isEmpty())return;
            String key=id+"|"+field(account,"Email");
            Bitmap cached=images.get(key);
            if(cached!=null){draw(a,label,cached);return;}
            worker.execute(()->{
                Bitmap image=images.get(key);
                if(image==null){
                    Long failed=failures.get(key);
                    if(failed!=null&&System.currentTimeMillis()-failed<900000)return;
                    try{
                        image=load(id,token,profilePictures.get(key));
                        if(image==null)throw new java.io.IOException();
                        images.put(key,image);
                    }catch(Exception ignored){failures.put(key,System.currentTimeMillis());return;}
                }
                final Bitmap ready=image;
                a.runOnUiThread(()->draw(a,label,ready));
            });
        }catch(Exception ignored){}
    }
    static String picture(JSONObject obj){
        if(obj==null)return "";
        return ResetCredits.first(obj,"picture","image","profile_picture_url","avatar_url","picture_url");
    }
    static byte[] fetch(URL url,String id,String token)throws Exception{
        HttpsURLConnection conn=(HttpsURLConnection)url.openConnection();
        try{
            conn.setInstanceFollowRedirects(false);conn.setUseCaches(false);
            conn.setConnectTimeout(5000);conn.setReadTimeout(7000);
            if(token!=null){
                conn.setRequestProperty("Authorization","Bearer "+token);
                conn.setRequestProperty("ChatGPT-Account-Id",id);
                conn.setRequestProperty("Accept","application/json");
            }
            if(conn.getResponseCode()!=200)throw new java.io.IOException();
            return Radar.read(conn.getInputStream(),token==null?2097152:262144);
        }finally{conn.disconnect();}
    }
    static Bitmap load(String id,String token,String saved)throws Exception{
        String link="";
        try{
            String payload=token.split("\\.")[1];
            JSONObject claims=new JSONObject(new String(android.util.Base64.decode(payload,android.util.Base64.URL_SAFE),StandardCharsets.UTF_8));
            link=picture(claims);
            if(link.isEmpty())link=picture(claims.optJSONObject("https://api.openai.com/profile"));
        }catch(Exception ignored){}
        if(link.isEmpty()&&saved!=null)link=saved;
        if(link.isEmpty()){
            URL profile=new URL("https://chatgpt.com/backend-api/me");
            JSONObject me=new JSONObject(new String(fetch(profile,id,token),StandardCharsets.UTF_8));
            link=picture(me);
            if(link.isEmpty())link=picture(me.optJSONObject("user"));
        }
        if(link.isEmpty()||link.length()>4096)return null;
        URL src=new URL(link);
        String host=src.getHost().toLowerCase(Locale.ROOT);
        if(!"https".equals(src.getProtocol())||src.getUserInfo()!=null||src.getPort()!=-1||
                !(host.equals("chatgpt.com")||host.endsWith(".openai.com")||host.endsWith(".oaistatic.com")||
                host.endsWith(".oaiusercontent.com")||host.endsWith(".googleusercontent.com")||
                host.equals("avatars.githubusercontent.com")||host.equals("s.gravatar.com")))return null;
        byte[] bytes=fetch(src,null,null);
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
