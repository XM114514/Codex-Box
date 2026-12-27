package box.mobile;

import android.app.*;
import android.net.Uri;
import android.os.Bundle;
import android.util.Base64;
import android.view.*;
import android.webkit.*;
import java.io.*;
import java.net.*;
import java.util.concurrent.*;
import javax.net.ssl.*;

/** One connection per foreground dialog. No generic URL, JS interface or clipboard bridge. */
final class ConsoleView extends WebViewClient implements Application.ActivityLifecycleCallbacks {
    static final String ORIGIN="https://console.invalid", PAGE=ORIGIN+"/index.html";
    private final Activity activity;
    private final BootLink.Endpoint endpoint;
    private final Dialog dialog;
    private final WebView web;
    private volatile boolean closed;
    private boolean connected;
    private volatile Socket socket;
    private WebMessagePort bridge;
    private final Semaphore window=new Semaphore(12);
    private final ArrayBlockingQueue<byte[]> out=new ArrayBlockingQueue<>(160);
    private static ConsoleView active;

    static void open(Activity a,BootLink.Endpoint e){
        if(active==null&&e.valid())active=new ConsoleView(a,e);
    }
    @SuppressWarnings("SetJavaScriptEnabled")
    private ConsoleView(Activity a,BootLink.Endpoint e){
        activity=a;endpoint=e;
        dialog=new Dialog(a,android.R.style.Theme_Material_NoActionBar);
        web=new WebView(a);web.setBackgroundColor(0xff090e16);
        web.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        WebSettings s=web.getSettings();
        s.setJavaScriptEnabled(true);s.setAllowFileAccess(false);s.setAllowContentAccess(false);
        s.setDomStorageEnabled(false);s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        web.setWebViewClient(this);
        web.setOnLongClickListener(v->true);
        dialog.setContentView(web);
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        dialog.setOnDismissListener(d->close());
        dialog.show();
        a.getApplication().registerActivityLifecycleCallbacks(this);
        web.loadUrl(PAGE);
        web.postDelayed(new Runnable(){
            public void run(){
                if(closed)return;
                if(Link.online()&&endpoint.owner.equals(Link.token())){
                    dialog.dismiss();
                    if(connected)webHandoff(a);
                }else if(!endpoint.valid())dialog.dismiss();
                else web.postDelayed(this,400);
            }
        },400);
    }
    private static void webHandoff(Activity a){
        a.getWindow().getDecorView().postDelayed(()->{
            if(!Link.online()||a.isFinishing()||a.isDestroyed())return;
            try{
                java.lang.reflect.Method open=Remote.base().getDeclaredMethod("openDesktop");
                open.setAccessible(true);open.invoke(a);
            }catch(Exception fallback){Remote.show(a,"电脑已连接，请点「电脑控制」继续");}
        },400);
    }
    private void close(){
        if(closed)return;
        closed=true;active=null;
        activity.getApplication().unregisterActivityLifecycleCallbacks(this);
        if(bridge!=null)bridge.close();
        out.clear();window.release(12);
        try{if(socket!=null)socket.close();}catch(IOException ignored){}
        web.stopLoading();web.destroy();
    }
    public void onActivityPaused(Activity a){if(a==activity)dialog.dismiss();}
    public void onActivityDestroyed(Activity a){if(a==activity)dialog.dismiss();}
    public void onActivityCreated(Activity a,Bundle b){}
    public void onActivityStarted(Activity a){}
    public void onActivityStopped(Activity a){}
    public void onActivityResumed(Activity a){}
    public void onActivitySaveInstanceState(Activity a,Bundle b){}
    @Override public boolean shouldOverrideUrlLoading(WebView v,WebResourceRequest r){return true;}
    @Override public WebResourceResponse shouldInterceptRequest(WebView v,WebResourceRequest r){
        String url=r.getUrl().toString();
        boolean page=PAGE.equals(url);
        if(!closed&&(page||url.equals(ORIGIN+"/console.js"))){
            try{return new WebResourceResponse(page?"text/html":"application/javascript","UTF-8",
                activity.getAssets().open(page?"console/index.html":"console/console.js"));}
            catch(IOException ignored){}
        }
        return new WebResourceResponse("text/plain","UTF-8",new ByteArrayInputStream(new byte[0]));
    }
    @Override public void onPageFinished(WebView v,String url){
        if(closed||bridge!=null||!PAGE.equals(url))return;
        WebMessagePort[] pair=v.createWebMessageChannel();
        bridge=pair[0];
        bridge.setWebMessageCallback(new WebMessagePort.WebMessageCallback(){
            @Override public void onMessage(WebMessagePort port,WebMessage msg){
                if(closed)return;
                String text=msg.getData();
                if("connected".equals(text)){connected=true;return;}
                if("exit".equals(text)){dialog.dismiss();return;}
                if("ack".equals(text)){if(window.availablePermits()<12)window.release();return;}
                if(text!=null&&text.startsWith("b")&&text.length()<=65537){
                    try{if(out.offer(Base64.decode(text.substring(1),Base64.NO_WRAP)))return;}
                    catch(IllegalArgumentException ignored){}
                }
                dialog.dismiss();
            }
        });
        v.postWebMessage(new WebMessage("console",new WebMessagePort[]{pair[1]}),Uri.parse(ORIGIN));
        new Thread(this::connect,"Box console display").start();
    }
    private void emit(String frame){
        activity.runOnUiThread(()->{if(!closed)bridge.postMessage(new WebMessage(frame));});
    }
    private void connect(){
        boolean started=false;
        try(Socket raw=LocalRoute.openConsole()){
            socket=raw;
            if(closed)return;
            try(SSLSocket tls=ConsoleTransport.start(raw,endpoint,48524)){
                DataInputStream input=new DataInputStream(tls.getInputStream());
                OutputStream output=tls.getOutputStream();
                new Thread(()->{
                    try{
                        while(!closed&&!raw.isClosed()){
                            byte[] next=out.poll(1,TimeUnit.SECONDS);
                            if(next!=null){output.write(next);output.flush();}
                        }
                    }catch(Exception e){try{raw.close();}catch(IOException ignored){}}
                },"Box console input").start();
                byte[] buffer=new byte[24576];
                while(!closed){
                    int size=input.read(buffer);
                    if(size<0)break;
                    if(!started){started=true;tls.setSoTimeout(310000);}
                    if(!window.tryAcquire(8,TimeUnit.SECONDS))break;
                    emit("b"+Base64.encodeToString(buffer,0,size,Base64.NO_WRAP));
                }
            }
        }catch(Exception ignored){}
        if(!closed)emit(started?"end":"unavailable");
    }
}
