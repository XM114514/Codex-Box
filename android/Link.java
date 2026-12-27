package box.mobile;

import android.app.Activity;

import android.content.SharedPreferences;
import android.graphics.Color;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.lang.ref.WeakReference;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;
import javax.net.ssl.*;
import org.json.JSONObject;

/** Restricted to the Box transport. Does not change the platform or account HTTP clients. */
public final class Link implements X509TrustManager {
    private static final Handler ui = new Handler(Looper.getMainLooper());
    private static volatile WeakReference<Activity> screen = new WeakReference<>(null);
    private static volatile String target = "";
    private static volatile String trusted = "";
    private static volatile String desktopTicket="";
    private static volatile String resume="",endpoint="",pinnedKey="",verifiedKey="";
    private static volatile int connectionEpoch;
    private static WeakReference<Object> live=new WeakReference<>(null);
    private static String computer="",running="未检测";
    private static long lastPoll;
    private static boolean waiting;
    private static boolean bound,paused,canRemove;
    static boolean bound(){return bound;}
    static boolean paused(){return paused;}
    static Activity owner(){return screen.get();}
    static boolean online(){return flag("getReady");}
    static boolean flag(String method){
        try{Object server=live.get();return server!=null&&(Boolean)server.getClass().getMethod(method).invoke(server);}
        catch(Exception ignored){return false;}
    }
    static String label(Activity a){
        return online()?computer:a.getSharedPreferences("appearance",0).getString("lastComputer","已绑定的电脑");
    }
    static String url(Activity a){
        return online()?endpoint:a.getSharedPreferences("appearance",0).getString("host","待连接");
    }
    public static String currentStatus(){return running;}
    private static JSONObject detail;
    private static void updateRows(TextView view,TextView account,TextView channel){
        boolean ready=online();
        JSONObject info=ready?detail:null;
        String status=ready?state(info):"未连接电脑";
        if(!status.contentEquals(view.getText()))view.setText(status);
        account.setText(login(info));
        channel.setText(route(info));
    }
    static void status(TextView view,TextView account,TextView channel){
        updateRows(view,account,channel);
        android.view.View.OnAttachStateChangeListener observer=new android.view.View.OnAttachStateChangeListener(){
            final Runnable tick=new Runnable(){
                public void run(){
                    if(!view.isAttachedToWindow())return;
                    if(view.isShown()&&view.getWindowVisibility()==0){
                        boolean ready=online();
                        long now=android.os.SystemClock.elapsedRealtime();
                        if(ready&&(now-lastPoll>=3000||lastPoll==0)&&(!waiting||now-lastPoll>10000)){
                            lastPoll=now;waiting=true;
                            final int generation=connectionEpoch;
                            rpc("box/status",info->ui.post(()->{
                                if(generation!=connectionEpoch||lastPoll!=now)return;
                                waiting=false;
                                detail=info;running=state(info);
                                if(online()&&view.isAttachedToWindow())updateRows(view,account,channel);
                            }));
                        }
                        updateRows(view,account,channel);
                    }
                    view.postDelayed(this,1000);
                }
            };
            public void onViewAttachedToWindow(android.view.View v){view.post(tick);}
            public void onViewDetachedFromWindow(android.view.View v){view.removeCallbacks(tick);}
        };
        view.addOnAttachStateChangeListener(observer);
        if(view.isAttachedToWindow())observer.onViewAttachedToWindow(view);
    }
    static void pause(Activity a){
        paused=true;detail=null;connectionEpoch++;
        a.getSharedPreferences("appearance",0).edit().putBoolean("pauseBox",true).commit();
        try{Object server=live.get();server.getClass().getMethod("disconnect").invoke(server);}
        catch(Exception ignored){Toast(a,"暂停失败，请重启应用");}
    }
    static void resume(Activity a){
        Object server=live.get();if(server==null)return;
        paused=false;
        a.getSharedPreferences("appearance",0).edit().remove("pauseBox").commit();
        start(a,server);
        try{server.getClass().getMethod("resume").invoke(server);}catch(Exception ignored){}
    }
    static void refreshVideo(Object pane){
        Object server=live.get();if(server==null||!online())return;
        try{
            pane.getClass().getMethod("suspendVideo").invoke(pane);
            ui.postDelayed(()->{
                try{if(online()&&live.get()==server)pane.getClass().getMethod("resume",server.getClass()).invoke(pane,server);}
                catch(Exception ignored){}
            },300);
        }catch(Exception ignored){}
    }
    static void Toast(Activity a,String text){android.widget.Toast.makeText(a,text,1).show();}
    static void unpair(Activity a){
        boolean both=online()&&canRemove;
        new Sheet.Builder(a).danger().setTitle("解除与这台电脑的配对？")
            .setMessage(label(a)+"\n\n"+(both?"将断开连接并撤销电脑端授权。":"仅移除手机记录。请在电脑的设置中解除配对，以便再次添加。")+"下次使用需要重新扫码。")
            .setNegativeButton("取消",null).setPositiveButton("解除配对",(d,w)->{
                if(!both){clearPair(a);return;}
                if(!online()){Toast(a,"连接已断开，请重新确认");return;}
                rpc("box/unpair",info->{
                    if(info!=null&&info.optBoolean("removed"))clearPair(a);
                    else Toast(a,"未收到电脑确认，请检查两端状态");
                });
            }).show();
    }
    private static void clearPair(Activity a){
        if(!Vault.save(a,"pair","")){Toast(a,"无法删除配对记录");return;}
        detail=null;connectionEpoch++;bound=false;paused=false;resume="";pinnedKey="";verifiedKey="";trusted="";endpoint="";target="";
        desktopTicket="";computer="";Options.machine="请先连接电脑";
        SharedPreferences prefs=a.getSharedPreferences("appearance",0);
        SharedPreferences.Editor edit=prefs.edit().remove("host").remove("lastComputer").remove("pauseBox").remove("lastHardware");
        if(!prefs.getBoolean("customWake",false)&&prefs.getString("autoWake","").equals(prefs.getString("wakeMac","-")))
            edit.remove("wakeIp").remove("wakeMac");
        edit.remove("customWake").remove("autoWake").commit();
        try{
            java.lang.reflect.Method forget=Class.forName("cn.elaina.codexbox.ConsoleActivity").getDeclaredMethod("forget");
            forget.setAccessible(true);forget.invoke(a);
        }catch(Exception ex){Toast(a,"配对已移除，请重新打开应用");}
    }
    static String state(JSONObject obj){
        if(obj==null||!(obj.opt("codexRunning") instanceof Boolean))return "状态未知";
        if(!obj.optBoolean("codexRunning"))return "未启动";
        return "已启动";
    }
    static String login(JSONObject obj){
        if(obj==null||!obj.optBoolean("codexRunning"))return "—";
        switch(obj.optString("login","")){
            case "custom":
            case "openai":
            case "api":return "API 密钥";
            case "chatgpt":
                String account=obj.optString("email","");
                Activity a=screen.get();
                boolean hide=a!=null&&a.getSharedPreferences("appearance",0).getBoolean("private",false);
                return hide?"已隐藏":account.isEmpty()?"已登录":account;
            default:return "未确认";
        }
    }
    static String route(JSONObject obj){
        if(obj==null||!obj.optBoolean("codexRunning"))return "—";
        switch(obj.optString("route","")){
            case "official":return "OpenAI 官方（配置）";
            case "thirdParty":return "第三方 API（配置）";
            case "ccOfficial":return "官方（CCswitch）";
            case "ccProxyOfficial":return "CCswitch · 官方";
            case "ccProxyCustom":return "CCswitch · 第三方 API";
            case "ccProxy":return "CCswitch · 上游未知";
            case "ccUnconfirmed":return "CCswitch 在运行 · 路由未确认";
            case "magpie":return "Magpie · 上游未知";
            case "local":return "本地网关 · 上游未知";
            case "offline":return "本地网关未监听";
            case "unknown":return "未确认";
            default:return obj.has("login")?"需更新电脑端":"检测中…";
        }
    }
    static void rememberDisplay(String mode){
        Object server=live.get();
        if(server!=null)try{
            Object caps=server.getClass().getMethod("getCapabilities").invoke(server);
            if(caps instanceof JSONObject)((JSONObject)caps).put("displayMode",mode);
        }catch(Exception ignored){}
    }
    private static int displayWatch;
    public static void watchDisplay(Activity activity,String expected){
        final int serial=++displayWatch;
        if("normal".equals(expected))return;
        final int epoch=connectionEpoch;
        WeakReference<Activity> holder=new WeakReference<>(activity);
        ui.postDelayed(new Runnable(){
            @Override public void run(){
                Activity a=holder.get();
                if(serial!=displayWatch||epoch!=connectionEpoch||!online()||a==null||a.isDestroyed()||a.isFinishing())return;
                boolean visible=a.getWindow().getDecorView().getWindowVisibility()==android.view.View.VISIBLE;
                call("box/display",Remote.args("renew",visible?expected:""),info->ui.post(()->{
                    if(serial!=displayWatch||epoch!=connectionEpoch||a.isDestroyed()||info==null)return;
                    String current=info.optString("displayMode","");
                    if(expected.equals(current)){ui.postDelayed(this,1800);return;}
                    if(!"normal".equals(current))return;
                    try{
                        Class<?> base=Class.forName("cn.elaina.codexbox.ConsoleActivity");
                        java.lang.reflect.Field mode=base.getDeclaredField("panelMode");mode.setAccessible(true);
                        if(!expected.equals(mode.get(a)))return;
                        rememberDisplay("normal");
                        mode.set(a,"normal");
                        java.lang.reflect.Field desk=base.getDeclaredField("desk");desk.setAccessible(true);
                        Object pane=desk.get(a);
                        if(pane!=null)pane.getClass().getMethod("syncControls").invoke(pane);
                        java.lang.reflect.Field overview=base.getDeclaredField("overview");overview.setAccessible(true);
                        Object update=overview.get(a);
                        if(update!=null)Class.forName("kotlin.jvm.functions.Function0").getMethod("invoke").invoke(update);
                    }catch(Exception ignored){}
                }));
            }
        },1200);
    }
    static void rpc(String method,java.util.function.Consumer<JSONObject> receive){
        JSONObject params=new JSONObject();
        try{if(method.equals("box/status"))params.put("identity",true);}catch(Exception ignored){}
        call(method,params,receive);
    }
    static int epoch(){return connectionEpoch;}
    static void call(String method,JSONObject params,java.util.function.Consumer<JSONObject> receive){
        callOn(live.get(),method,params,receive);
    }
    static void callOn(Object server,String method,JSONObject params,java.util.function.Consumer<JSONObject> receive){
        final int generation=connectionEpoch;
        try{
            Class<?> callback=Class.forName("kotlin.jvm.functions.Function2");
            Object unit=Class.forName("kotlin.Unit").getField("INSTANCE").get(null);
            Object proxy=java.lang.reflect.Proxy.newProxyInstance(callback.getClassLoader(),new Class<?>[]{callback},(p,m,args)->{
                if(m.getName().equals("invoke")&&generation==connectionEpoch){
                    receive.accept(args[0] instanceof JSONObject?(JSONObject)args[0]:null);
                }
                if(m.getName().equals("equals"))return p==args[0];
                if(m.getName().equals("hashCode"))return System.identityHashCode(p);
                if(m.getName().equals("toString"))return "Status";
                return unit;
            });

            server.getClass().getMethod("rpc",String.class,JSONObject.class,callback).invoke(server,method,params,proxy);
        }catch(Exception e){receive.accept(null);}
    }
    public static void start(Activity a,Object server) {
        screen=new WeakReference<>(a);
        live=new WeakReference<>(server);Options.load(a);Updater.boot(a);
        try{
            if((Boolean)server.getClass().getMethod("getConfigured").invoke(server))return;
            String saved=Vault.read(a,"pair");if(saved.isEmpty()){bound=false;return;}
            JSONObject pair=new JSONObject(saved);
            String url=pair.getString("url"),token=pair.getString("token"),key=pair.getString("key");
            if(!token.matches("[a-f0-9]{64}")||key.length()<32||!PairCode.local(URI.create(url).getHost()))return;
            bound=true;
            SharedPreferences prefs=a.getSharedPreferences("appearance",0);
            prefs.edit().putString("host",url).apply();
            paused=prefs.getBoolean("pauseBox",false);
            // Restoring a paused binding may follow the first render. Refresh without opening a socket.
            if(paused){server.getClass().getMethod("disconnect").invoke(server);return;}
            final int id=++connectionEpoch;
            reconnect(server,url,token,key);
            ui.postDelayed(()->{
                if(id!=connectionEpoch || a.isFinishing() || a.isDestroyed())return;
                new Thread(()->{
                    List<String> found=discover();
                    ui.post(()->{
                        if(id!=connectionEpoch||a.isFinishing()||a.isDestroyed()||found.size()!=1)return;
                        String other="wss://"+found.get(0);
                        if(!other.equals(url)){
                            try{reconnect(server,other,token,key);}catch(Exception ignored){}
                        }
                    });
                },"Find trusted computer").start();
            },4500);
        }catch(Exception e){android.widget.Toast.makeText(a,"自动重连失败，请检查配对记录",1).show();}
    }
    static void reconnect(Object server,String url,String token,String key)throws Exception{
        endpoint=url;target=URI.create(url).getHost();trusted="";pinnedKey=key;resume=token;
        server.getClass().getMethod("configure",String.class,String.class).invoke(server,url,token);
    }
    public static void disconnect(){connectionEpoch++;}
    public static String token(){return resume;}

    private static volatile String scannedPin = "";
    private static WeakReference<EditText> addressField=new WeakReference<>(null);
    private static WeakReference<EditText> codeField=new WeakReference<>(null);
    private static WeakReference<android.view.View> submit=new WeakReference<>(null);
    private static int epoch;

    private static final int PORT = 48521;

    public static void secure(Object builder) {
        try {
            Link verifier = new Link();
            SSLContext context = SSLContext.getInstance("TLS");
            context.init(null, new TrustManager[]{verifier}, null);
            // Use the original OkHttp builder, including its hostname verifier and reconnect policy.
            builder.getClass().getMethod("sslSocketFactory", SSLSocketFactory.class, X509TrustManager.class)
                .invoke(builder, context.getSocketFactory(), verifier);
        } catch (Exception ex) { throw new IllegalStateException("Box TLS", ex); }
    }

    public static void before(String url, String code) {
        URI uri=URI.create(url);
        String ip=uri.getHost();
        if(bound||!PairCode.local(ip) || !"wss".equals(uri.getScheme()) ||
           (uri.getPort()!=PORT && uri.getPort()!=PORT+1) || !code.matches("[0-9]{8}") ||
           (!uri.getPath().isEmpty() && !"/".equals(uri.getPath()))) throw new IllegalArgumentException();
        connectionEpoch++;endpoint=url;resume="";pinnedKey="";verifiedKey="";
        target = ip;
        desktopTicket="";
        trusted = scannedPin.startsWith(ip + "/") ? scannedPin : "";
        scannedPin = "";
    }

    public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }
    public void checkClientTrusted(X509Certificate[] c,String auth) throws CertificateException {
        throw new CertificateException("No client certificates");
    }
    public void checkServerTrusted(X509Certificate[] chain, String auth) throws CertificateException {
        final String ip = target;
        if (chain == null || chain.length != 1 || ip.isEmpty()) throw new CertificateException("Box leaf required");
        X509Certificate leaf = chain[0];
        try {
            leaf.checkValidity();
            leaf.verify(leaf.getPublicKey());
            if (leaf.getBasicConstraints() >= 0) throw new CertificateException("Not an end entity");
            Collection<List<?>> names = leaf.getSubjectAlternativeNames();
            if (names == null || names.size()!=1 || !names.contains(Arrays.asList(7, ip)))
                throw new CertificateException("Address mismatch");
            byte[] digest = MessageDigest.getInstance("SHA-256").digest(leaf.getEncoded());
            StringBuilder hex = new StringBuilder();
            for (byte b: digest) hex.append(String.format(Locale.ROOT,"%02X",b & 255));
            String pin = ip + "/" + hex;
            String key=android.util.Base64.encodeToString(leaf.getPublicKey().getEncoded(),android.util.Base64.NO_WRAP);
            if(!pinnedKey.isEmpty()){
                if(!key.equals(pinnedKey)||!ip.equals(target))throw new CertificateException("Computer identity changed");
                verifiedKey=key;trusted=pin;return;
            }
            verifiedKey=key;
            String prior = trusted;
            if (!prior.isEmpty()) {
                if (!pin.equals(prior)) throw new CertificateException("Certificate changed");
                return;
            }
            if (Looper.myLooper() == Looper.getMainLooper()) throw new CertificateException("TLS on UI thread");
            String code = hex.substring(0,16).replaceAll("(.{4})(?!$)","$1  ");
            if (!verifyWithUser(ip, code) || !target.equals(ip)) throw new CertificateException("Not confirmed");
            trusted = pin;
        } catch (Exception e) { throw new CertificateException("Box identity not confirmed",e); }
    }

    private static boolean verifyWithUser(String ip, String code) throws InterruptedException {
        CountDownLatch done = new CountDownLatch(1);
        AtomicBoolean ok = new AtomicBoolean(false);
        ui.post(() -> {
            Activity activity = screen.get();
            if (activity == null || activity.isFinishing() || activity.isDestroyed() || !target.equals(ip)) {
                done.countDown(); return;
            }
            Sheet dialog = new Sheet.Builder(activity)
                .setTitle("核对电脑证书")
                .setMessage(ip + "\n\n" + code + "\n\n请逐组对照电脑上的证书指纹。全部一致后才会发送口令。")
                .setNegativeButton("取消",null)
                .setPositiveButton("一致，连接",(d,w) -> ok.set(true))
                .setOnDismissListener(d -> done.countDown()).show();
            ui.postDelayed(() -> { if (dialog.isShowing()) dialog.dismiss(); }, 40000);
        });
        return done.await(42,TimeUnit.SECONDS) && ok.get();
    }

    public static void attach(Activity a, LinearLayout panel, EditText host, EditText token) {
        screen = new WeakReference<>(a);
        addressField=new WeakReference<>(host);
        codeField=new WeakReference<>(token);
        epoch++;
        token.setHint("电脑上的 8 位连接口令");
        token.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO);
        host.setImportantForAutofill(android.view.View.IMPORTANT_FOR_AUTOFILL_NO);
        token.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(8)});
        token.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        TextView find = new TextView(a);
        find.setTextColor(Color.rgb(48,132,245));
        find.setTextSize(15);
        int dp = (int)(a.getResources().getDisplayMetrics().density*12);
        find.setPadding(dp,dp,dp,dp);
        find.setText("搜索电脑");
        TextView scan=new TextView(a);
        scan.setText("扫码配对");
        scan.setTextSize(15);
        scan.setGravity(android.view.Gravity.CENTER);
        scan.setTextColor(Color.WHITE);
        scan.setPadding(dp,dp,dp,dp);
        android.graphics.drawable.GradientDrawable bg=new android.graphics.drawable.GradientDrawable();
        bg.setColor(Color.rgb(40,115,248));
        bg.setCornerRadius(dp);
        scan.setBackground(bg);
        scan.setOnClickListener(v -> {
            epoch++;
            find.setEnabled(true);
            find.setText("搜索电脑");
            a.startActivityForResult(new android.content.Intent(a, ScanActivity.class),8492);
        });
        find.setGravity(android.view.Gravity.CENTER);
        find.setOnClickListener(v -> {
            find.setEnabled(false);
            find.setText("正在搜索…");
            final int generation=++epoch;
            String old = host.getText().toString();
            new Thread(() -> {
                List<String> ips = discover();
                ui.post(() -> {
                    if (generation!=epoch || !find.isAttachedToWindow() || a.isFinishing()) return;
                    find.setEnabled(true);
                    if (ips.isEmpty()) { find.setText("未找到 · 重试"); return; }
                    if (ips.size()==1 && old.equals(host.getText().toString())) {
                        host.setText("wss://"+ips.get(0));
                        find.setText("已找到 · 重搜");
                    } else {
                        find.setText("重新搜索");
                        new Sheet.Builder(a).setTitle("选择电脑")
                            .setItems(ips.toArray(new String[0]),(d,i) -> host.setText("wss://"+ips.get(i)))
                            .show();
                    }
                });
            },"Box discovery").start();
        });
        LinearLayout row=new LinearLayout(a);
        row.setPadding(0,dp,0,0);
        row.addView(scan,new LinearLayout.LayoutParams(0,-2,1));
        row.addView(find,new LinearLayout.LayoutParams(0,-2,1));
        panel.addView(row);
        find.post(() -> find.performClick());
    }
    public static void submitView(LinearLayout panel){
        submit=new WeakReference<>(panel.getChildAt(panel.getChildCount()-1));
    }
    public static void scanResult(Activity a,int request,int result,android.content.Intent data){
        if(request==8494){Reader.dictation(a,result,data);return;}
        if(request==8493&&result==Activity.RESULT_OK&&data!=null){
            String[] w=Wake.parse(data.getStringExtra("box"));
            if(w!=null){
                a.getSharedPreferences("appearance",0).edit().putString("wakeIp",w[1]).putString("wakeMac",w[2]).putBoolean("customWake",true).apply();
                Toast(a,"已保存远程开机配置");
                try{java.lang.reflect.Method m=a.getClass().getDeclaredMethod("render");m.setAccessible(true);m.invoke(a);}catch(Exception ignored){}
            }else Toast(a,"请扫描电脑设置中的开机二维码");
            return;
        }
        if(request!=8492 || result!=Activity.RESULT_OK || data==null || screen.get()!=a) return;
        PairCode pair=PairCode.parse(data.getStringExtra("box"));
        EditText host=addressField.get(), code=codeField.get();
        android.view.View button=submit.get();
        if(pair==null || host==null || code==null || button==null)return;
        button.post(() -> {
            if(!button.isAttachedToWindow() || screen.get()!=a)return;
            ++epoch;
            host.setText(pair.url);
            code.setText(pair.secret);
            scannedPin=pair.ip+"/"+pair.pin;
            try {button.performClick();} finally {scannedPin="";}
        });
    }
    private static List<String> discover() {
        Set<String> found = new LinkedHashSet<>();
        String nonce = String.format(Locale.ROOT,"%016x",new SecureRandom().nextLong());
        byte[] query = ("CODEXBOX/2 FIND "+nonce).getBytes(StandardCharsets.US_ASCII);
        try (DatagramSocket sock = new DatagramSocket()) {
            LocalRoute.discovery(sock);
            sock.setBroadcast(true);
            sock.setSoTimeout(200);
            Set<InetAddress> targets = new LinkedHashSet<>();
            targets.add(InetAddress.getByName("255.255.255.255"));
            for (NetworkInterface ni: Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!ni.isUp() || ni.isLoopback() || ni.isPointToPoint()) continue;
                for (InterfaceAddress ad: ni.getInterfaceAddresses())
                    if (ad.getBroadcast()!=null && ad.getAddress().isSiteLocalAddress()) targets.add(ad.getBroadcast());
            }
            for(int n=0;n<2;n++) {
                for (InetAddress dest: targets) {
                    for(int port=PORT;port<=PORT+1;port++){
                        try { sock.send(new DatagramPacket(query,query.length,dest,port)); } catch (Exception ignored) {}
                    }
                }
                long until = System.nanoTime()+650000000L;
                while (System.nanoTime()<until && found.size()<12) {
                    DatagramPacket p = new DatagramPacket(new byte[128],128);
                    try { sock.receive(p); } catch (SocketTimeoutException e) { continue; }
                    if ((p.getPort()==PORT || p.getPort()==PORT+1) && p.getAddress() instanceof Inet4Address && p.getAddress().isSiteLocalAddress()
                        && new String(p.getData(),0,p.getLength(),StandardCharsets.US_ASCII).equals("CODEXBOX/2 HERE "+nonce))
                        found.add(p.getAddress().getHostAddress()+":"+p.getPort());
                }
            }
        } catch (Exception ignored) { /* The original manual address field remains available. */ }
        return new ArrayList<>(found);
    }

    private static volatile String control="";
    public static void beginControl(){control=java.util.UUID.randomUUID().toString().replace("-","");}
    public static void endControl(){
        String id=control;control="";
        if(!id.isEmpty()&&online())call("box/exit",Remote.args("control",id,"end",true),ignored->{});
    }
    private static int exitFlags(){
        Activity a=screen.get();
        if(a==null)return 0;
        SharedPreferences p=a.getSharedPreferences("appearance",0);
        return (p.getBoolean("exitMute",false)?1:0)|(p.getBoolean("exitLock",false)?2:0);
    }
    static void exitChanged(){
        int f=exitFlags();
        if(!control.isEmpty()&&online())call("box/exit",Remote.args("control",control,"mute",(f&1)!=0,"lock",(f&2)!=0),ignored->{});
    }
    public static void desktop(Object request){
        String ticket=desktopTicket;
        if(!resume.isEmpty())try{
            request.getClass().getMethod("header",String.class,String.class).invoke(request,"Authorization","Bearer "+resume);
        }catch(Exception ignored){}
        if(!ticket.matches("[a-f0-9]{32}"))return;
        try {
            request.getClass().getMethod("header",String.class,String.class)
              .invoke(request,"X-Box-Desktop",ticket);
            if(!control.isEmpty()){
                java.lang.reflect.Method header=request.getClass().getMethod("header",String.class,String.class);
                header.invoke(request,"X-Box-Control",control);
                header.invoke(request,"X-Box-Exit",String.valueOf(exitFlags()));
            }
        }catch(Exception ignored){ /* A missing ticket fails closed on the PC. */ }
    }
    public static void connected(JSONObject info) {
        connectionEpoch++;
        desktopTicket=info.optString("desktopTicket","");
        Options.device(info);
        canRemove=info.optBoolean("canUnpair",false);
        paused=false;
        final int snapshot=connectionEpoch;
        ui.postDelayed(()->{
            Activity a=screen.get();
            if(snapshot==connectionEpoch&&a!=null&&!a.isDestroyed()&&online())Remote.sync(a);
        },450);
        waiting=false;detail=info;running=state(info);lastPoll=0;
        computer=info.optString("name","").trim();
        if(computer.isEmpty())computer=info.optString("ipv4",target);
        Activity owner=screen.get();
        if(owner!=null&&!endpoint.isEmpty()&&!trusted.isEmpty()){
            owner.getSharedPreferences("appearance",0).edit().putString("host",endpoint).putString("lastComputer",computer).putString("lastHardware",Options.machine).remove("pauseBox").apply();
            try{
                java.lang.reflect.Field field=Class.forName("cn.elaina.codexbox.ConsoleActivity").getDeclaredField("machine");
                field.setAccessible(true);field.set(owner,computer);
            }catch(Exception ignored){}
        }
        String next=info.optString("resumeToken","");
        if(next.matches("[a-f0-9]{64}"))resume=next;
        if(!resume.isEmpty()&&!verifiedKey.isEmpty()&&!trusted.isEmpty()){
            pinnedKey=verifiedKey;
            Activity app=screen.get();
            if(app!=null)try{
                String data=new JSONObject().put("url",endpoint).put("token",resume).put("key",pinnedKey).toString();
                bound=Vault.save(app,"pair",data);
                  if(!bound)android.widget.Toast.makeText(app,"无法保存配对，请检查系统密钥库",1).show();
            }catch(Exception ignored){}
        }
        String ip = info.optString("ipv4","");
        String mac = info.optString("mac","");
        if (!ip.equals(target) || trusted.isEmpty() || !mac.matches("([0-9A-F]{2}:){5}[0-9A-F]{2}")) return;
        if(owner!=null&&bound&&Wake.valid(ip,mac)){
            SharedPreferences prefs=owner.getSharedPreferences("appearance",0);
            String previous=prefs.getString("autoWake","");
            String saved=prefs.getString("wakeMac","");
            if(!prefs.getBoolean("customWake",false)&&(previous.isEmpty()||previous.equals(saved)))
                prefs.edit().putString("wakeIp",ip).putString("wakeMac",mac).putString("autoWake",mac).apply();
        }
    }
}
