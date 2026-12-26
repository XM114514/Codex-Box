package box.mobile;

import java.io.*;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.time.OffsetDateTime;
import java.util.*;
import javax.net.ssl.HttpsURLConnection;
import org.json.*;

/** A confirmation always identifies one specific grant. POST is never replayed. */
final class ResetCredits {
    static final String BASE="https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";
    interface Transport { String request(JSONObject body) throws Exception; }
    static class Problem extends Exception { Problem(String message){super(message);} }
    static Transport http(String account,String token){
        return body->{
            HttpsURLConnection c=(HttpsURLConnection)new URL(BASE+(body==null?"":"/consume")).openConnection();
            try{
                c.setInstanceFollowRedirects(false);
                c.setUseCaches(false);
                c.setConnectTimeout(9000);
                c.setReadTimeout(15000);
                c.setRequestProperty("Accept","application/json");
                c.setRequestProperty("Authorization","Bearer "+token);
                c.setRequestProperty("ChatGPT-Account-Id",account);
                c.setRequestProperty("OpenAI-Beta","codex-1");
                c.setRequestProperty("Originator","codex_box");
                c.setRequestProperty("User-Agent","CodexBox/1.10.2 (Android)");
                if(body!=null){
                    byte[] bytes=body.toString().getBytes(StandardCharsets.UTF_8);
                    c.setRequestMethod("POST");
                    c.setDoOutput(true);
                    c.setFixedLengthStreamingMode(bytes.length);
                    c.setRequestProperty("Content-Type","application/json");
                    try(OutputStream out=c.getOutputStream()){out.write(bytes);}
                }
                int status=c.getResponseCode();
                if(status==401||status==403)throw new Problem("登录已过期或没有权限，请刷新该账号后再试");
                if(status==429)throw new Problem("请求过于频繁，请稍后刷新");
                boolean ok=status>=200&&status<300;
                try(InputStream in=ok?c.getInputStream():c.getErrorStream()){
                    if(in==null)throw new IOException();
                    ByteArrayOutputStream data=new ByteArrayOutputStream();
                    byte[] buf=new byte[4096];int n;
                    while((n=in.read(buf))!=-1){
                        if(data.size()+n>524288)throw new IOException();
                        data.write(buf,0,n);
                    }
                    String payload=data.toString("UTF-8");
                    if(!ok){
                        if(body!=null)failure(outcome(payload));
                        throw new IOException();
                    }
                    return payload;
                }
            }finally{c.disconnect();}
        };
    }
    static String first(JSONObject row,String... fields){
        for(String key:fields)if(!row.isNull(key))return row.optString(key,"").trim();
        return "";
    }
    static long expiry(String raw){
        if(raw.isEmpty())return Long.MAX_VALUE;
        try{
            if(raw.matches("[0-9]+")){
                long v=Long.parseLong(raw);
                return v<100000000000L?v*1000:v;
            }
            return OffsetDateTime.parse(raw).toInstant().toEpochMilli();
        }catch(Exception invalid){return 0;}
    }
    static String select(Transport api,long now)throws Exception{return select(api,now,null);}
    static String select(Transport api,long now,String requested)throws Exception{
        Object value=new JSONTokener(api.request(null)).nextValue();
        for(int depth=0;depth<4 && value instanceof JSONObject;depth++){
            JSONObject envelope=(JSONObject)value;
            value=envelope.opt("data");
            for(String child:new String[]{"rate_limit_reset_credits","rateLimitResetCredits","reset_credits","resetCredits"})
                if(envelope.optJSONObject(child)!=null){value=envelope.optJSONObject(child);break;}
            for(String key:new String[]{"credits","reset_credits","resetCredits","rate_limit_reset_credits","rateLimitResetCredits","items"}){
                if(envelope.optJSONArray(key)!=null){value=envelope.optJSONArray(key);break;}
            }
        }
        if(!(value instanceof JSONArray))throw new IOException();
        JSONArray rows=(JSONArray)value;
        String selected=null;long earliest=Long.MAX_VALUE;
        for(int i=0;i<rows.length();i++){
            JSONObject item=rows.optJSONObject(i);if(item==null)continue;
            String state=first(item,"status","state","outcome").toLowerCase(Locale.ROOT);
            if(state.matches("consumed|used|redeemed|redeeming|expired|unavailable|disabled|revoked")||
                item.optBoolean("consumed")||item.optBoolean("redeemed")||!item.optBoolean("available",true))continue;
            String id=first(item,"credit_id","creditId","id");
            long until=expiry(first(item,"expires_at","expiresAt","expiration_at","expirationAt"));
            if((requested==null||requested.equals(id))&&!id.isEmpty()&&id.length()<=512&&until>now&&(selected==null||until<earliest)){
                earliest=until;selected=id;
            }
        }
        if(selected==null)throw new Problem(requested==null?"当前账号没有可用重置次数":"所选重置已失效，请刷新明细。未使用其他次数");
        return selected;
    }
    static String outcome(String raw)throws Exception{
        Object value=new JSONTokener(raw).nextValue();
        String code=value instanceof JSONObject?first((JSONObject)value,"code","outcome","status","result","type"):String.valueOf(value);
        return code.toLowerCase(Locale.ROOT).replaceAll("[^a-z]","");
    }
    static void failure(String code)throws Problem{
        if(code.equals("nothingtoreset"))throw new Problem("当前没有已耗尽的额度，无需重置");
        if(code.equals("nocredit")||code.equals("nocredits"))throw new Problem("当前没有可用重置次数");
        if(code.equals("alreadyredeemed"))throw new Problem("这次重置已使用，请查看最新额度");
    }
    static void consume(Transport api,String grant)throws Exception{
        JSONObject body=new JSONObject().put("credit_id",grant).put("redeem_request_id",UUID.randomUUID().toString());
        String code=outcome(api.request(body));
        failure(code);
        if(!"reset".equals(code))throw new IOException();
    }
}
