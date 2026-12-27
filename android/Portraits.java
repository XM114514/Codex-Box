package box.mobile;

import java.io.IOException;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.*;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

/** Separate authenticated profile lookups from anonymous image downloads. */
final class Portraits {
    static final String ME="https://chatgpt.com/backend-api/me";
    static final class Failure extends IOException {
        Failure(String message){super(message);}
    }
    interface Source<T>{
        JSONObject profile() throws Exception;
        T image(URL url) throws Exception;
    }
    private static final String[] FIELDS={"picture","profile_picture_url","avatar_url","image_url","profile_image_url",
        "picture_url","profile_picture","avatar","image","avatarUrl","pictureUrl","profileImageUrl","profilePictureUrl"};
    private static void add(Set<String> out,Object raw){
        if(!(raw instanceof String)||out.size()>=10)return;
        String path=((String)raw).trim();
        if(path.startsWith("/")&&!path.startsWith("//"))path="https://chatgpt.com"+path;
        if(!path.isEmpty()&&path.length()<=4096&&path.startsWith("https://"))out.add(path);
    }
    static void collect(Set<String> out,JSONObject data){
        if(data==null)return;
        for(String key:new String[]{null,"user","profile","https://api.openai.com/profile","data"}){
            JSONObject row=key==null?data:data.optJSONObject(key);
            if(row==null)continue;
            for(String name:FIELDS){
                add(out,row.opt(name));
                JSONObject nested=row.optJSONObject(name);
                if(nested!=null){
                    add(out,nested.opt("url"));add(out,nested.opt("src"));
                }
            }
        }
    }
    static boolean safe(URL url){
        String host=url.getHost().toLowerCase(Locale.ROOT);
        if(!"https".equals(url.getProtocol())||url.getUserInfo()!=null||(url.getPort()!=-1&&url.getPort()!=443)
                ||url.toExternalForm().length()>4096||url.toExternalForm().contains("\\"))return false;
        return host.equals("chatgpt.com")||host.endsWith(".chatgpt.com")||host.endsWith(".openai.com")||
            host.endsWith(".oaistatic.com")||host.endsWith(".oaiusercontent.com")||host.endsWith(".googleusercontent.com")||
            host.equals("avatars.githubusercontent.com")||host.equals("gravatar.com")||host.endsWith(".gravatar.com")||
            host.equals("cdn.auth0.com")||host.equals("secure.gravatar.com");
    }
    static <T>T resolve(String email,JSONObject claims,String saved,Source<T> source)throws Failure{
        Set<String> links=new LinkedHashSet<>();
        String reason="账号资料未提供头像";
        try{
            JSONObject me=source.profile();
            String actual=me.optString("email","");
            if(actual.isEmpty()&&me.optJSONObject("user")!=null)actual=me.optJSONObject("user").optString("email","");
            if(email.isEmpty()||actual.isEmpty()||actual.equalsIgnoreCase(email))collect(links,me);
            else reason="资料与当前账号不匹配，已忽略";
        }catch(Failure error){reason=error.getMessage();}
        catch(Exception ignored){reason="暂时无法读取账号资料，请稍后重试";}
        collect(links,claims);
        add(links,saved);
        boolean attempted=false;
        for(String link:links){
            try{
                URL url=new URL(link);
                if(!safe(url))continue;
                attempted=true;
                T image=source.image(url);
                if(image!=null)return image;
            }catch(Exception ignored){}
        }
        if(attempted)reason="头像链接失效或图片加载失败，请稍后重试";
        else if(!links.isEmpty())reason="暂不支持该头像来源";
        throw new Failure(reason);
    }
    private static HttpsURLConnection open(URL url)throws IOException{
        HttpsURLConnection c=(HttpsURLConnection)url.openConnection();
        c.setInstanceFollowRedirects(false);c.setUseCaches(false);
        c.setConnectTimeout(4500);c.setReadTimeout(6500);
        return c;
    }
    static JSONObject profile(String id,String token)throws Exception{
        HttpsURLConnection c=open(new URL(ME));
        try{
            c.setRequestProperty("Authorization","Bearer "+token);
            c.setRequestProperty("ChatGPT-Account-Id",id);
            c.setRequestProperty("Accept","application/json");
            c.setRequestProperty("User-Agent","CodexBox/1.16.0 (Android)");
            int status=c.getResponseCode();
            if(status==401||status==403)throw new Failure("账号资料接口拒绝访问，请先刷新账号登录状态");
            if(status==429)throw new Failure("账号资料接口请求过于频繁，请稍后再试");
            if(status!=200)throw new IOException();
            return new JSONObject(new String(Radar.read(c.getInputStream(),524288),StandardCharsets.UTF_8));
        }finally{c.disconnect();}
    }
    static byte[] download(URL url)throws Exception{
        for(int hop=0;hop<=3;hop++){
            if(!safe(url))throw new IOException();
            HttpsURLConnection c=open(url);
            try{
                c.setRequestProperty("Accept","image/png,image/jpeg,image/webp,image/*");
                int status=c.getResponseCode();
                if(status==200)return Radar.read(c.getInputStream(),4194304);
                if(status!=301&&status!=302&&status!=303&&status!=307&&status!=308)throw new IOException();
                String next=c.getHeaderField("Location");
                if(next==null)throw new IOException();
                url=new URL(url,next);
            }finally{c.disconnect();}
        }
        throw new IOException();
    }
}
