package box.mobile;

import android.app.*;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.provider.MediaStore;
import android.view.*;
import android.webkit.*;
import android.util.Base64;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;
import static box.mobile.Remote.args;

/** One isolated, local-origin document per viewing session. A same-origin message channel carries typed actions. No file access. */
final class Reader extends WebViewClient {
    private final Activity a;
    private final Dialog dialog;
    private final WebView view;
    private final int epoch=Link.epoch();
    private volatile boolean closed;
    private final Map<String,JSONObject> media=new ConcurrentHashMap<>();
    private final Cloud cloud;
    private volatile String identity;
    private JSONObject account()throws Exception{
        JSONObject reply=request(args("op","account"));
        if(reply.has("error"))throw new IOException();
        JSONObject who=reply.optJSONObject("account");
        String current=String.valueOf(who);
        if(identity!=null&&!identity.equals(current)){
            a.runOnUiThread(()->{dialog.dismiss();Remote.show(a,"电脑登录已变化，请重新打开对话");});
            throw new IOException();
        }
        identity=current;
        return who;
    }
    private static java.lang.ref.WeakReference<Reader> listening=new java.lang.ref.WeakReference<>(null);
    private static final String SPEECH=android.speech.RecognizerIntent.ACTION_RECOGNIZE_SPEECH;
    private void dictate(){
        try{
            listening=new java.lang.ref.WeakReference<>(this);
            a.startActivityForResult(new Intent(SPEECH).putExtra(android.speech.RecognizerIntent.EXTRA_LANGUAGE_MODEL,
                android.speech.RecognizerIntent.LANGUAGE_MODEL_FREE_FORM),8494);
        }catch(Exception e){listening.clear();Remote.show(a,"系统未提供听写服务，请使用输入法的语音键");}
    }
    static void dictation(Activity activity,int result,Intent data){
        Reader r=listening.get();listening.clear();
        if(r==null||r.closed||r.a!=activity||r.epoch!=Link.epoch()||result!=Activity.RESULT_OK||data==null)return;
        ArrayList<String> words=data.getStringArrayListExtra(android.speech.RecognizerIntent.EXTRA_RESULTS);
        if(words!=null&&!words.isEmpty()&&r.port!=null)
            r.port.postMessage(new WebMessage(args("dictation",words.get(0)).toString()));
    }
    private static final String HOST="reader.invalid";
    private static final String BASE="https://"+HOST;
    static void open(Activity a){new Reader(a);}
    @SuppressWarnings("SetJavaScriptEnabled")
    private Reader(Activity a){
        this.a=a;cloud=new Cloud(a);
        dialog=new Dialog(a,Sheet.dark(a)?android.R.style.Theme_Material_NoActionBar:android.R.style.Theme_Material_Light_NoActionBar);
        view=new WebView(a);
        view.setBackgroundColor(Sheet.dark(a)?0xff121316:0xfffafafa);
        WebSettings s=view.getSettings();s.setJavaScriptEnabled(true);s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);s.setDomStorageEnabled(false);s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        view.setWebViewClient(this);
        dialog.setContentView(view);
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        dialog.setOnKeyListener((d,k,e)->{
            if(k!=KeyEvent.KEYCODE_BACK)return false;
            if(e.getAction()==KeyEvent.ACTION_UP)view.evaluateJavascript("window.boxBack&&window.boxBack()",v->{if(!"true".equals(v))dialog.dismiss();});
            return true;
        });
        dialog.setOnDismissListener(d->{closed=true;if(port!=null)port.close();view.stopLoading();view.destroy();media.clear();cloud.clear();});
        dialog.show();
        if(dialog.getWindow()!=null)dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        view.loadUrl(BASE+"/index.html?dark="+Sheet.dark(a)+"&host="+Uri.encode(Link.label(a)));
        view.postDelayed(new Runnable(){public void run(){
            if(closed)return;
            if(identity!=null)Link.call("box/library",args("op","account"),d->{
                if(!closed&&(d==null||d.has("error")||!identity.equals(String.valueOf(d.optJSONObject("account"))))){
                    dialog.dismiss();Remote.show(a,"账号或读取授权已变化，请重新打开对话");
                }
            });
            view.postDelayed(this,5000);
        }},5000);
        view.postDelayed(new Runnable(){public void run(){
            if(closed)return;
            if(epoch!=Link.epoch()||!Link.online()||a.isFinishing()||a.isDestroyed()){dialog.dismiss();return;}
            view.postDelayed(this,1200);
        }},1200);
    }
    private WebMessagePort port;
    @Override public void onPageFinished(WebView w,String url){
        if(closed||!url.startsWith(BASE+"/index.html?")||port!=null)return;
        WebMessagePort[] pair=w.createWebMessageChannel();
        port=pair[0];
        port.setWebMessageCallback(new WebMessagePort.WebMessageCallback(){
            @Override public void onMessage(WebMessagePort target,WebMessage message){
                if(closed||epoch!=Link.epoch()||!Link.online())return;
                try{
                    String raw=message.getData();
                    if(raw==null||raw.length()>17000)return;
                    JSONObject data=new JSONObject(raw);
                    int serial=data.getInt("serial");
                    String op=data.getString("op");
                    if(!Arrays.asList("models","send","stop","status").contains(op))return;
                    if("send".equals(op)&&data.toString().getBytes(StandardCharsets.UTF_8).length>14900){
                        respond(serial,args("error","消息过长，请分段发送"));return;
                    }
                    Link.call("box/agent",data,d->respond(serial,d==null?args("error","未收到回应，请检查电脑端版本或连接"):d));
                }catch(Exception ignored){}
            }
        });
        w.postWebMessage(new WebMessage("codex-control",new WebMessagePort[]{pair[1]}),Uri.parse(BASE));
    }
    private void respond(int serial,JSONObject result){
        if(!closed&&epoch==Link.epoch()&&port!=null)
            port.postMessage(new WebMessage(args("serial",serial,"value",result).toString()));
    }
    private static WebResourceResponse reply(String mime,byte[] bytes){
        return new WebResourceResponse(mime,"UTF-8",new ByteArrayInputStream(bytes));
    }
    static WebResourceResponse json(JSONObject data){
        WebResourceResponse r=reply("application/json",data.toString().getBytes(StandardCharsets.UTF_8));
        r.setResponseHeaders(Collections.singletonMap("Cache-Control","no-store"));return r;
    }
    private JSONObject request(JSONObject data)throws Exception{
        if(closed||epoch!=Link.epoch())throw new IOException();
        return Remote.fetch("box/library",data,epoch);
    }
    private static boolean own(Uri uri){return "https".equals(uri.getScheme())&&HOST.equals(uri.getAuthority());}
    @Override public boolean shouldOverrideUrlLoading(WebView v,WebResourceRequest r){
        Uri uri=r.getUrl();
        if(!r.isForMainFrame())return true;
        if(own(uri)){
            if("/close".equals(uri.getPath()))dialog.dismiss();
            if(r.hasGesture()&&"/dictate".equals(uri.getPath()))dictate();
            if(r.hasGesture()&&uri.getPath().startsWith("/save/"))save(uri.getLastPathSegment());
        }else if(r.hasGesture()&&"https".equals(uri.getScheme())){
            try{a.startActivity(new Intent(Intent.ACTION_VIEW,uri));}catch(Exception ignored){}
        }
        return true;
    }
    @Override public WebResourceResponse shouldInterceptRequest(WebView v,WebResourceRequest r){
        Uri u=r.getUrl();String p=u.getPath();
        try{
            if(closed||!own(u)||!"GET".equals(r.getMethod()))throw new IOException();
            if(p.matches("/[a-zA-Z0-9_.-]+\\.(html|js|css|woff2?|ttf)")){
                String type=p.endsWith(".html")?"text/html":p.endsWith(".js")?"application/javascript":p.endsWith(".css")?"text/css":"font/woff2";
                return new WebResourceResponse(type,type.startsWith("font")?null:"UTF-8",a.getAssets().open("reader"+p));
            }
            if(p.equals("/api")){
                String op=u.getQueryParameter("op"),id=u.getQueryParameter("id");
                long offset=Long.parseLong(u.getQueryParameter("offset"));
                if(offset<0)throw new IOException();
                JSONObject out;
                if("list".equals(op)||"open".equals(op)||"check".equals(op)){
                    out=request(args("op",op,"id",id,"offset",offset));
                    if("list".equals(op)){
                        JSONObject acct=out.optJSONObject("account");out.remove("account");
                        out.put("chat",acct!=null);
                        if(!out.has("error")){
                            if(identity!=null&&!identity.equals(String.valueOf(acct)))cloud.clear();
                            identity=String.valueOf(acct);
                        }
                    }
                }else if("chat".equals(op)||"thread".equals(op)){
                    JSONObject acct=account();
                    if(acct==null)return json(args("error","电脑当前没有可确认的 ChatGPT 登录"));
                    out=cloud.get(acct,id,offset,"thread".equals(op));
                    if(!acct.toString().equals(String.valueOf(account())))
                        return json(args("error","登录身份已变化，请刷新"));
                }else if("file".equals(op)){
                    JSONObject f=cloud.file(account(),id);
                    media.put(id,f);return json(f);
                }else throw new IOException();
                JSONArray items=out.optJSONArray("items");
                if(items!=null)for(int i=0;i<items.length();i++){
                    JSONArray files=items.getJSONObject(i).optJSONArray("media");
                    if(files!=null)for(int n=0;n<files.length();n++){
                        JSONObject file=files.getJSONObject(n);media.put(file.getString("id"),file);
                    }
                }
                return json(out);
            }
            if(p.startsWith("/media/")){
                String id=u.getLastPathSegment();JSONObject f=media.get(id);
                if(f==null)throw new IOException();
                long size=f.getLong("size"),start=0,end=size-1;
                String range=null;
                for(Map.Entry<String,String> header:r.getRequestHeaders().entrySet())
                    if(header.getKey().equalsIgnoreCase("Range"))range=header.getValue();
                boolean partial=range!=null&&range.matches("bytes=[0-9]+-[0-9]*");
                if(partial){
                    String[] limits=range.substring(6).split("-",-1);
                    start=Long.parseLong(limits[0]);if(!limits[1].isEmpty())end=Math.min(end,Long.parseLong(limits[1]));
                }
                if(start>end)throw new IOException();
                Map<String,String> h=new HashMap<>();
                h.put("Accept-Ranges","bytes");h.put("Cache-Control","no-store");h.put("Content-Length",""+(end-start+1));
                if(partial)h.put("Content-Range","bytes "+start+"-"+end+"/"+size);
                return new WebResourceResponse(f.getString("mime"),null,partial?206:200,partial?"Partial Content":"OK",h,input(f,id,start,end+1));
            }
        }catch(Exception ignored){
            if("/api".equals(p))return json(args("error","读取失败，请检查电脑版本、授权和网络"));
        }
        return new WebResourceResponse("text/plain","UTF-8",404,"Not Found",Collections.emptyMap(),new ByteArrayInputStream(new byte[0]));
    }
    private InputStream input(JSONObject file,String id,long start,long end)throws Exception{
        if(file.optBoolean("cloud")){account();return cloud.stream(id,start,end-1);}
        return new Stream(id,start,end);
    }
    final class Stream extends InputStream{
        final String id;long at,end;int pos;byte[] chunk=new byte[0];volatile boolean stop;
        Stream(String key,long start,long limit){id=key;at=start;end=limit;}
        public void close(){stop=true;}
        public int read()throws IOException{byte[] one=new byte[1];return read(one,0,1)<0?-1:one[0]&255;}
        public int read(byte[] b,int off,int count)throws IOException{
            if(count==0)return 0;
            if(at>=end)return -1;
            if(stop||closed)throw new IOException();
            if(pos==chunk.length){
                try{
                    JSONObject r=request(args("op","media","id",id,"offset",at));
                    chunk=Base64.decode(r.getString("data"),Base64.DEFAULT);pos=0;
                    if(chunk.length==0)throw new IOException();
                }catch(Exception ex){throw new IOException("媒体已失效");}
            }
            int n=(int)Math.min(end-at,Math.min(count,chunk.length-pos));
            System.arraycopy(chunk,pos,b,off,n);at+=n;pos+=n;return n;
        }
    }
    private void notice(String s){a.runOnUiThread(()->Remote.show(a,s));}
    private void save(String id){
        JSONObject f=media.get(id);if(f==null)return;
        notice("正在保存，请保持对话打开");
        new Thread(()->{
            Uri uri=null;ContentResolver resolver=a.getContentResolver();
            try{
                String mime=f.getString("mime"),name="CodexBox-"+System.currentTimeMillis()+"."+mime.substring(mime.indexOf('/')+1);
                long size=f.getLong("size");ContentValues values=new ContentValues();
                values.put("_display_name",name);values.put("mime_type",mime);
                if(Build.VERSION.SDK_INT>=29){
                    values.put("is_pending",1);values.put("relative_path","Download/CodexBox");
                    uri=resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI,values);
                    if(uri==null)throw new IOException();
                }
                File local=new File(a.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS),name);
                try(InputStream in=input(f,id,0,size);OutputStream out=uri==null?new FileOutputStream(local):resolver.openOutputStream(uri)){
                    byte[] buf=new byte[65536];int n;while((n=in.read(buf))!=-1)out.write(buf,0,n);
                }
                if(uri!=null){values.clear();values.put("is_pending",0);resolver.update(uri,values,null,null);}
                notice(uri!=null?"已保存到 Download/CodexBox":"已保存到 "+local);
            }catch(Exception ex){
                if(uri!=null)try{resolver.delete(uri,null,null);}catch(Exception ignored){}
                notice("下载中断，请保持连接并重新打开对话");
            }
        },"media-save").start();
    }
}
