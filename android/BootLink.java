package box.mobile;

import android.app.Activity;
import android.os.SystemClock;
import android.widget.TextView;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Arrays;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/** Authenticated discovery, with no control fallback to a v1 installation. */
final class BootLink {
    private static boolean running;
    private static long last,confirmed;
    private static Endpoint current;
    static final class Endpoint {
        final InetAddress host;
        final byte[] pin;
        final String owner;
        Endpoint(InetAddress address,byte[] fp,String id){host=address;pin=fp;owner=id;}
        boolean valid(){return Link.bound()&&!Link.paused()&&!Link.online()&&owner.equals(Link.token());}
    }
    static void watch(Activity a,TextView status,TextView button){
        status.post(new Runnable(){
            public void run(){
                if(!status.isAttachedToWindow()||a.isFinishing()||a.isDestroyed()||
                    !Link.bound()||Link.paused()||Link.online())return;
                long now=SystemClock.elapsedRealtime();
                if(status.isShown()&&a.hasWindowFocus()&&!running&&(last==0||now-last>=3600)){
                    running=true;last=now;
                    String url=Link.url(a),token=Link.token();
                    new Thread(()->{
                        Endpoint response=ping(url,token);
                        a.runOnUiThread(()->{
                            running=false;
                            if(response!=null&&response.valid()){
                                confirmed=SystemClock.elapsedRealtime();
                                current=response;
                            }
                        });
                    },"Box sign-in status").start();
                }
                if(current!=null&&(!current.valid()||now-confirmed>=9500))current=null;
                boolean available=current!=null&&current.pin!=null;
                status.setText(available?"等待 Windows 登录":current!=null?"在线 · 请升级开机连接":"等待电脑上线");
                status.setTextColor(current!=null?0xff16ab82:Sheet.color(a,"Text",0xff17191d));
                button.setVisibility(available?android.view.View.VISIBLE:android.view.View.GONE);
                button.setOnClickListener(v->{
                    Endpoint target=current;
                    if(target!=null&&target.pin!=null&&target.valid()&&SystemClock.elapsedRealtime()-confirmed<9500)
                        ConsoleView.open(a,target);
                });
                status.postDelayed(this,640);
            }
        });
    }
    static byte[] mac(byte[] key,byte[] data)throws Exception{
        Mac h=Mac.getInstance("HmacSHA256");
        h.init(new SecretKeySpec(key,"HmacSHA256"));
        return h.doFinal(data);
    }
    static byte[] key(String token,int v)throws Exception{
        return mac(token.getBytes(StandardCharsets.US_ASCII),("CodexBox/boot/v"+v).getBytes(StandardCharsets.US_ASCII));
    }
    static boolean verify(byte[] data,byte[] nonce,byte[] secret)throws Exception{
        int size=nonce[0]==3?49:17;
        if(data.length!=size+32||data[0]!=nonce[0]+1)return false;
        for(int i=1;i<17;i++)if(data[i]!=nonce[i])return false;
        return MessageDigest.isEqual(mac(secret,Arrays.copyOf(data,size)),Arrays.copyOfRange(data,size,data.length));
    }
    static Endpoint ping(String url,String token){
        if(token==null||!token.matches("[a-f0-9]{64}"))return null;
        try(DatagramSocket socket=new DatagramSocket()){
            String host=URI.create(url).getHost();
            if(!PairCode.local(host))return null;
            LocalRoute.discovery(socket);
            socket.setBroadcast(true);
            byte[] nonce=new byte[17];new SecureRandom().nextBytes(nonce);
            for(int v=2;v>=1;v--){
                byte[] secret=key(token,v);
                nonce[0]=(byte)(v==2?3:1);
                byte[] send=Arrays.copyOf(nonce,49);
                System.arraycopy(mac(secret,nonce),0,send,17,32);
                for(String ip:new String[]{host,"255.255.255.255"}){
                    try{socket.send(new DatagramPacket(send,send.length,InetAddress.getByName(ip),48523));}
                    catch(java.io.IOException ignored){}
                }
                socket.setSoTimeout(720);
                for(int i=0;i<4;i++){
                    byte[] bytes=new byte[82];
                    DatagramPacket packet=new DatagramPacket(bytes,bytes.length);
                    try{socket.receive(packet);}catch(java.io.IOException timeout){break;}
                    if(packet.getPort()==48523&&PairCode.local(packet.getAddress().getHostAddress())&&
                        verify(Arrays.copyOf(bytes,packet.getLength()),nonce,secret)){
                        return new Endpoint(packet.getAddress(),v==2?Arrays.copyOfRange(bytes,17,49):null,token);
                    }
                }
            }
        }catch(Exception ignored){}
        return null;
    }
}
