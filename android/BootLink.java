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

/** Login status is separate from the desktop transport and never grants control. */
final class BootLink {
    private static boolean running;
    private static long last,confirmed;
    private static int epoch=-1;
    static void watch(Activity a,TextView status){
        status.post(new Runnable(){
            public void run(){
                if(!status.isAttachedToWindow()||a.isFinishing()||a.isDestroyed()||
                    !Link.bound()||Link.paused()||Link.online())return;
                long now=SystemClock.elapsedRealtime();
                if(epoch!=Link.epoch()){epoch=Link.epoch();confirmed=last=0;}
                if(status.isShown()&&a.hasWindowFocus()&&!running&&(last==0||now-last>=3600)){
                    running=true;last=now;
                    final int id=epoch;
                    String url=Link.url(a),token=Link.token();
                    new Thread(()->{
                        boolean ok=ping(url,token);
                        a.runOnUiThread(()->{
                            running=false;
                            if(ok&&Link.epoch()==id)confirmed=SystemClock.elapsedRealtime();
                        });
                    },"Box sign-in status").start();
                }
                boolean connected=confirmed!=0&&now-confirmed<9500;
                status.setText(connected?"已连接 · 等待 Windows 登录":"等待电脑上线");
                status.setTextColor(connected?0xff16ab82:Sheet.color(a,"Text",0xff17191d));
                status.postDelayed(this,640);
            }
        });
    }
    static byte[] mac(byte[] key,byte[] data)throws Exception{
        Mac h=Mac.getInstance("HmacSHA256");
        h.init(new SecretKeySpec(key,"HmacSHA256"));
        return h.doFinal(data);
    }
    static boolean ping(String url,String token){
        if(!token.matches("[a-f0-9]{64}"))return false;
        try(DatagramSocket socket=new DatagramSocket()){
            String host=URI.create(url).getHost();
            if(!PairCode.local(host))return false;
            byte[] key=mac(token.getBytes(StandardCharsets.US_ASCII),"CodexBox/boot/v1".getBytes(StandardCharsets.US_ASCII));
            byte[] head=new byte[17];new SecureRandom().nextBytes(head);head[0]=1;
            byte[] send=Arrays.copyOf(head,49);
            System.arraycopy(mac(key,head),0,send,17,32);
            LocalRoute.discovery(socket);
            socket.setBroadcast(true);socket.setSoTimeout(850);
            socket.send(new DatagramPacket(send,send.length,InetAddress.getByName(host),48523));
            socket.send(new DatagramPacket(send,send.length,InetAddress.getByName("255.255.255.255"),48523));
            head[0]=2;
            byte[] expected=Arrays.copyOf(head,49);
            System.arraycopy(mac(key,head),0,expected,17,32);
            for(int i=0;i<3;i++){
                byte[] bytes=new byte[50];
                DatagramPacket packet=new DatagramPacket(bytes,bytes.length);socket.receive(packet);
                if(packet.getLength()==49&&packet.getPort()==48523&&MessageDigest.isEqual(expected,Arrays.copyOf(bytes,49)))return true;
            }
        }catch(Exception ignored){}
        return false;
    }
}
