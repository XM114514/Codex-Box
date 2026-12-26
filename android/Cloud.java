package box.mobile;

import android.app.Activity;
import java.lang.reflect.Method;
import java.io.*;
import java.net.*;
import java.util.*;
import java.util.concurrent.*;
import javax.net.ssl.HttpsURLConnection;
import org.json.*;
import static box.mobile.Remote.args;

/** Only the phone's own matching signed-in card may make requests to the ChatGPT origin. */
final class Cloud{
    private final Activity phone;
    private final Map<String,String> ids=new ConcurrentHashMap<>();
    // Signed download URLs stay in native memory, never in the document.
    private final Map<String,URL> downloads=new ConcurrentHashMap<>();
    void clear(){ids.clear();downloads.clear();}
    JSONObject file(JSONObject who,String key)throws Exception{
        String id=ids.get(key);
        if(id==null)throw new IOException();
        JSONObject body=getJson("files/"+id+"/download",who.getString("id"),token(who));
        URL url=new URL(body.getString("download_url"));
        if(!Portraits.safe(url))throw new IOException();
        HttpsURLConnection c=source(url,"bytes=0-31");
        try{
            String type=c.getContentType().split(";")[0].toLowerCase(Locale.ROOT);
            if(!Arrays.asList("image/png","image/jpeg","image/webp","image/gif","video/mp4","video/webm").contains(type))throw new IOException();
            long size=c.getContentLengthLong();
            if(c.getResponseCode()==206){
                String header=c.getHeaderField("Content-Range");size=Long.parseLong(header.substring(header.lastIndexOf('/')+1));
            }
            if(size<1)throw new IOException();
            downloads.put(key,url);return args("id",key,"mime",type,"size",size,"cloud",true);
        }finally{c.disconnect();}
    }
    static HttpsURLConnection source(URL url,String range)throws Exception{
        HttpsURLConnection c=(HttpsURLConnection)url.openConnection();
        c.setUseCaches(false);c.setInstanceFollowRedirects(false);c.setConnectTimeout(9000);c.setReadTimeout(15000);
        c.setRequestProperty("Range",range);c.setRequestProperty("Accept-Encoding","identity");
        int status=c.getResponseCode();
        if(status!=200&&status!=206){c.disconnect();throw new IOException();}
        return c;
    }
    InputStream stream(String key,long start,long end)throws Exception{
        HttpsURLConnection c=source(downloads.get(key),"bytes="+start+"-"+end);
        if(start>0&&c.getResponseCode()!=206){c.disconnect();throw new IOException();}
        return new FilterInputStream(c.getInputStream()){
            public void close()throws IOException{try{super.close();}finally{c.disconnect();}}
        };
    }
    Cloud(Activity a){phone=a;}
    private static String field(Object o,String name)throws Exception{
        Object s=o.getClass().getMethod("get"+name).invoke(o);
        return s instanceof String?(String)s:"";
    }
    static boolean matches(JSONObject who,String email,String account){
        String id=who.optString("id","");
        return !email.isEmpty()&&!account.isEmpty()&&email.equalsIgnoreCase(who.optString("email",""))&&account.equals(id);
    }
    String token(JSONObject who)throws Exception{
        FutureTask<String> task=new FutureTask<>(()->{
            Method m=Class.forName("cn.elaina.codexbox.AccountsActivity").getDeclaredMethod("getModel");
            m.setAccessible(true);Object model=m.invoke(phone);
            for(Object card:(List<?>)model.getClass().getMethod("getCards").invoke(model)){
                Object a=card.getClass().getMethod("getAccount").invoke(card);
                if(matches(who,field(a,"Email"),field(a,"Id")))return field(a,"Token");
            }
            return "";
        });
        phone.runOnUiThread(task);return task.get(4,TimeUnit.SECONDS);
    }
    static JSONObject getJson(String path,String account,String token)throws Exception{
        HttpsURLConnection c=(HttpsURLConnection)new URL("https://chatgpt.com/backend-api/"+path).openConnection();
        try{
            c.setConnectTimeout(8000);c.setReadTimeout(15000);c.setInstanceFollowRedirects(false);c.setUseCaches(false);
            c.setRequestProperty("Authorization","Bearer "+token);c.setRequestProperty("ChatGPT-Account-Id",account);
            c.setRequestProperty("Accept","application/json");
            int status=c.getResponseCode();
            if(status!=200)return args("error","当前登录未能读取 Chat 云端记录（HTTP "+status+"），本地 Codex 仍可查看");
            try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
                byte[] b=new byte[16384];int n;
                while((n=in.read(b))!=-1){if(out.size()+n>32*1024*1024)throw new IOException();out.write(b,0,n);}
                return new JSONObject(out.toString("UTF-8"));
            }
        }finally{c.disconnect();}
    }
    JSONObject get(JSONObject who,String id,long off,boolean thread)throws Exception{
        String token=token(who);
        if(token.isEmpty())return args("error","请在手机主页添加并刷新电脑当前登录的同一 ChatGPT 账号");
        if(thread&&(id==null||!id.matches("[a-zA-Z0-9-]{8,90}")))throw new IOException();
        JSONObject d=getJson(thread?"conversation/"+id:"conversations?order=updated&limit=50&offset="+off,who.getString("id"),token);
        if(d.has("error"))return d;
        if(thread){
            clear();JSONObject tree=messages(d);JSONArray items=tree.getJSONArray("items");
            for(int i=0;i<items.length();i++){
                JSONObject message=items.getJSONObject(i);JSONArray files=message.getJSONArray("media");
                for(int n=0;n<files.length();n++){
                    JSONObject ref=files.getJSONObject(n);
                    String key=UUID.randomUUID().toString();
                    ids.put(key,ref.getString("id"));ref.put("id",key);
                }
            }
            return tree;
        }
        JSONArray rows=d.getJSONArray("items"),out=new JSONArray();
        for(int i=0;i<rows.length();i++){
            JSONObject row=rows.getJSONObject(i);
            if(row.optBoolean("is_archived")||row.optBoolean("is_deleted")||!row.optBoolean("is_visible",true)||!row.isNull("deleted_at"))continue;
            String time=row.optString("update_time","");
            long at=0;try{at=java.time.Instant.parse(time).toEpochMilli();}catch(Exception ignored){}
            out.put(args("id",row.optString("id"),"title",row.optString("title","Chat"),"time",at,"cloud",true,"project","ChatGPT"));
        }
        long next=off+rows.length();
        return args("items",out,"next",next,"more",rows.length()>0&&next<d.optLong("total",rows.length()==50?next+1:next));
    }
    static JSONObject messages(JSONObject d)throws Exception{
        JSONObject nodes=d.getJSONObject("mapping");
        Set<String> seen=new HashSet<>();List<JSONObject> path=new ArrayList<>();
        for(String key=d.optString("current_node");nodes.has(key)&&seen.add(key);){
            JSONObject node=nodes.getJSONObject(key);key=node.optString("parent","");
            JSONObject m=node.optJSONObject("message");if(m==null)continue;
            String role=m.getJSONObject("author").optString("role");
            JSONObject meta=m.optJSONObject("metadata"),c=m.optJSONObject("content");
            if(c==null||(!"user".equals(role)&&!"assistant".equals(role))||meta!=null&&meta.optBoolean("is_visually_hidden_from_conversation"))continue;
            JSONArray files=new JSONArray();Set<String> keys=new HashSet<>();JSONArray parts=c.optJSONArray("parts");StringBuilder body=new StringBuilder();
            if(parts!=null)for(int i=0;i<parts.length();i++){
                Object p=parts.get(i);
                if(p instanceof String)body.append(p);
                else if(p instanceof JSONObject){
                    JSONObject part=(JSONObject)p;
                    String pointer=part.optString("asset_pointer","").replaceFirst("^file-service://","");
                    if(pointer.matches("file[-_][a-zA-Z0-9_-]{5,128}")&&keys.add(pointer))
                        files.put(args("id",pointer,"cloud",true,"mime",part.optString("content_type","").contains("video")?"video/mp4":"image/png"));
                    else body.append(part.optString("text","[云端附件]"));
                }
            }
            JSONArray attached=meta==null?null:meta.optJSONArray("attachments");
            if(attached!=null)for(int i=0;i<attached.length();i++){
                JSONObject part=attached.optJSONObject(i);if(part==null)continue;
                String id=part.optString("id",""),mime=part.optString("mime_type","");
                if(id.matches("file[-_][a-zA-Z0-9_-]{5,128}")&&(mime.startsWith("image/")||mime.startsWith("video/"))&&keys.add(id))
                    files.put(args("id",id,"cloud",true,"mime",mime));
            }
            if(body.length()==0)body.append(c.optString("text",""));
            path.add(args("kind",role.equals("user")?"userMessage":"agentMessage","key",m.optString("id"),"text",body.toString(),
                "media",files,"time",(long)(1000*m.optDouble("create_time",0)),"phase","final_answer"));
        }
        Collections.reverse(path);return args("items",new JSONArray(path),"more",false);
    }
}
