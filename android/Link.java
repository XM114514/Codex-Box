package box.mobile;

import android.app.Activity;
import android.app.AlertDialog;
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
    static void status(TextView view){
        view.addOnAttachStateChangeListener(new android.view.View.OnAttachStateChangeListener(){
            final Runnable tick=new Runnable(){
                public void run(){
                    if(!view.isAttachedToWindow())return;
                    Object server=live.get();
                    if(view.isShown()&&view.getWindowVisibility()==0){
                        boolean online=false;
                        try{online=server!=null&&(Boolean)server.getClass().getMethod("getReady").invoke(server);}
                        catch(Exception ignored){}
                        long now=android.os.SystemClock.elapsedRealtime();
                        if(online&&!waiting&&(now-lastPoll>=5000||lastPoll==0)){
                            lastPoll=now;poll(server);
                        }
                        SharedPreferences prefs=view.getContext().getSharedPreferences("appearance",0);
                        String url=online?endpoint:prefs.getString("host","");
                        String name=online?computer:prefs.getString("lastComputer","");
                        String label=(online?"设备名称　":"最近设备　")+(name.isEmpty()?"尚未获取":name)
                            +"\n连接地址　"+(url.isEmpty()?"尚未配对":url)
                            +"\nCodex　"+(online?running:"未连接电脑");
                        if(!label.contentEquals(view.getText()))view.setText(label);
                    }
                    view.postDelayed(this,1000);
                }
            };
            public void onViewAttachedToWindow(android.view.View v){view.post(tick);}
            public void onViewDetachedFromWindow(android.view.View v){view.removeCallbacks(tick);}
        });
    }
    static String state(JSONObject obj){
        return obj==null||obj.isNull("codexRunning")?"状态未知":obj.optBoolean("codexRunning")?"已启动":"未启动";
    }
    static void poll(Object server){
        final int generation=connectionEpoch;
        waiting=true;
        try{
            Class<?> callback=Class.forName("kotlin.jvm.functions.Function2");
            Object unit=Class.forName("kotlin.Unit").getField("INSTANCE").get(null);
            Object proxy=java.lang.reflect.Proxy.newProxyInstance(callback.getClassLoader(),new Class<?>[]{callback},(p,m,args)->{
                if(m.getName().equals("invoke")&&generation==connectionEpoch){
                    waiting=false;running=state(args[0] instanceof JSONObject?(JSONObject)args[0]:null);
                }
                if(m.getName().equals("equals"))return p==args[0];
                if(m.getName().equals("hashCode"))return System.identityHashCode(p);
                if(m.getName().equals("toString"))return "Status";
                return unit;
            });
            server.getClass().getMethod("rpc",String.class,JSONObject.class,callback).invoke(server,"box/status",new JSONObject(),proxy);
        }catch(Exception e){waiting=false;running="状态未知";}
    }
    public static void start(Activity a,Object server) {
        screen=new WeakReference<>(a);
        live=new WeakReference<>(server);Options.load(a);Updater.boot(a);
        try{
            if((Boolean)server.getClass().getMethod("getConfigured").invoke(server))return;
            String saved=Vault.read(a,"pair");if(saved.isEmpty())return;
            JSONObject pair=new JSONObject(saved);
            String url=pair.getString("url"),token=pair.getString("token"),key=pair.getString("key");
            if(!token.matches("[a-f0-9]{64}")||key.length()<32||!PairCode.local(URI.create(url).getHost()))return;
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
    private static String offered = "";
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
        if(!PairCode.local(ip) || !"wss".equals(uri.getScheme()) ||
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
            AlertDialog dialog = new AlertDialog.Builder(activity)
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
                        new AlertDialog.Builder(a).setTitle("选择电脑")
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

    public static void desktop(Object request){
        String ticket=desktopTicket;
        if(!resume.isEmpty())try{
            request.getClass().getMethod("header",String.class,String.class).invoke(request,"Authorization","Bearer "+resume);
        }catch(Exception ignored){}
        if(!ticket.matches("[a-f0-9]{32}"))return;
        try {
            request.getClass().getMethod("header",String.class,String.class)
              .invoke(request,"X-Box-Desktop",ticket);
        }catch(Exception ignored){ /* A missing ticket fails closed on the PC. */ }
    }
    public static void connected(JSONObject info) {
        connectionEpoch++;
        desktopTicket=info.optString("desktopTicket","");
        Options.device(info);
        waiting=false;running=state(info);lastPoll=0;
        computer=info.optString("name","").trim();
        if(computer.isEmpty())computer=info.optString("ipv4",target);
        Activity owner=screen.get();
        if(owner!=null&&!endpoint.isEmpty()&&!trusted.isEmpty()){
            owner.getSharedPreferences("appearance",0).edit().putString("host",endpoint).putString("lastComputer",computer).apply();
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
                if(!Vault.save(app,"pair",data))android.widget.Toast.makeText(app,"无法保存配对，请检查系统密钥库",1).show();
            }catch(Exception ignored){}
        }
        String ip = info.optString("ipv4","");
        String mac = info.optString("mac","");
        if (!ip.equals(target) || trusted.isEmpty() || !mac.matches("([0-9A-F]{2}:){5}[0-9A-F]{2}")) return;
        ui.post(() -> {
            Activity a = screen.get();
            if (a==null || a.isFinishing() || a.isDestroyed() || !target.equals(ip) || offered.equals(ip+mac)) return;
            SharedPreferences p = a.getSharedPreferences("appearance",0);
            if (ip.equals(p.getString("wakeIp","")) && mac.equals(p.getString("wakeMac",""))) return;
            offered = ip+mac;
            new AlertDialog.Builder(a).setTitle("已连接 · 保存唤醒地址？")
                .setMessage("IPv4    "+ip+"\nMAC    "+mac+"\n\n只更新唤醒配置的 IP 与 MAC，名称由你填写。\n\n如需控制电脑，请先在电脑面板信任这部手机。")
                .setNegativeButton("暂不",null)
                .setPositiveButton("保存",(d,w) -> p.edit().putString("wakeIp",ip).putString("wakeMac",mac).apply())
                .show();
        });
    }
}
