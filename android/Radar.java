package box.mobile;

import org.json.*;
import java.io.*;
import java.time.Instant;

/** Reads only the public Codex subject from the server-rendered Radar Ultra page. */
final class Radar {
    static final String URL="https://radarultra.com/zh-hans/codex";
    long latest,early,deadline,updated;
    boolean announced;
    int count;
    String type="额度重置",relation="";
    static Object value(JSONObject obj,String key){
        JSONArray pair=obj==null?null:obj.optJSONArray(key);
        return pair==null?null:pair.opt(1);
    }
    static JSONObject object(JSONObject obj,String key){
        Object v=value(obj,key);return v instanceof JSONObject?(JSONObject)v:null;
    }
    static long time(Object date){
        if(!(date instanceof String))return 0;
        try{return Instant.parse((String)date).toEpochMilli();}catch(Exception ignored){return 0;}
    }
    static Radar parse(String page,long now)throws Exception{
        int pos=0;
        while((pos=page.indexOf(" props=\"",pos))>=0){
            pos+=8;
            int end=page.indexOf('"',pos);
            if(end<0)break;
            String data=page.substring(pos,end);pos=end;
            if(!data.contains("initialHomeSummary"))continue;
            data=data.replace("&quot;","\"").replace("&#34;","\"").replace("&#39;","'")
                .replace("&lt;","<").replace("&gt;",">").replace("&amp;","&");
            JSONObject summary=object(new JSONObject(data),"initialHomeSummary");
            JSONArray subjects=(JSONArray)value(summary,"subjects");
            for(int i=0;i<subjects.length();i++){
                JSONObject item=subjects.getJSONArray(i).getJSONObject(1);
                if(!"codex".equals(value(item,"id")))continue;
                JSONObject resets=object(item,"resets");
                if(resets==null||!resets.has("upcoming"))throw new IOException();
                Radar r=new Radar();
                r.updated=time(value(summary,"generatedAt"));
                JSONArray history=(JSONArray)value(resets,"executedAt");
                for(int n=0;n<history.length();n++){
                    long t=time(history.getJSONArray(n).opt(1));
                    if(t<=0||t>now)continue;
                    if(now-t<=30L*86400000)r.count++;
                    r.latest=Math.max(r.latest,t);
                }
                JSONObject next=object(resets,"upcoming");
                r.announced=next!=null;
                if(next!=null){
                    JSONObject plan=object(next,"plannedTiming");
                    JSONObject window=object(plan,"effectiveWindow");
                    r.early=time(value(window,"earliestAt"));r.deadline=time(value(window,"latestAt"));
                    r.relation=String.valueOf(value(plan,"relation"));
                    JSONArray kinds=(JSONArray)value(next,"kinds");
                    if(kinds!=null&&kinds.length()>0){
                        String kind=kinds.getJSONArray(0).optString(1);
                        if("hard".equals(kind))r.type="硬重置";
                        if("credit".equals(kind)||"card".equals(kind))r.type="重置卡发放";
                    }
                }
                return r;
            }
        }
        throw new IOException("No Codex data");
    }
    static byte[] read(InputStream stream,int limit)throws IOException{
        try(InputStream in=stream;ByteArrayOutputStream buf=new ByteArrayOutputStream()){
            byte[] block=new byte[8192];
            int n;
            while((n=in.read(block))!=-1){
                if(buf.size()+n>limit)throw new IOException();
                buf.write(block,0,n);
            }
            return buf.toByteArray();
        }
    }
}
