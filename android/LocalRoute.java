package box.mobile;

import android.content.Context;
import android.net.*;
import android.os.Build;
import android.view.*;
import android.widget.FrameLayout;
import java.net.DatagramSocket;
import java.net.Proxy;
import javax.net.SocketFactory;

/** Opt-in Wi-Fi routing for local Box sockets. Never bind the process or any account request. */
public final class LocalRoute {
    private static Network network(Context a){
        if(a==null||!a.getSharedPreferences("appearance",0).getBoolean("lanWifi",false))return null;
        try{
            ConnectivityManager manager=a.getSystemService(ConnectivityManager.class);
            for(Network n:manager.getAllNetworks()){
                NetworkCapabilities cap=manager.getNetworkCapabilities(n);
                if(cap!=null&&cap.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)&&cap.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN))return n;
            }
        }catch(Exception ignored){}
        return null;
    }
    public static Object client(Object client){
        Network n=network(Link.owner());
        if(n==null)return client;
        try{
            Object b=client.getClass().getMethod("newBuilder").invoke(client);
            b.getClass().getMethod("proxy",Proxy.class).invoke(b,Proxy.NO_PROXY);
            b.getClass().getMethod("socketFactory",SocketFactory.class).invoke(b,n.getSocketFactory());
            return b.getClass().getMethod("build").invoke(b);
        }catch(Exception ignored){return client;}
    }
    static java.net.Socket openConsole()throws java.io.IOException{
        Network n=network(Link.owner());
        return n==null?new java.net.Socket(java.net.Proxy.NO_PROXY):n.getSocketFactory().createSocket();
    }
    static void discovery(DatagramSocket socket){
        Network n=network(Link.owner());
        if(n!=null)try{n.bindSocket(socket);}catch(Exception ignored){}
    }
    // The host normally pads the entire root for bars, IME and the cutout.
    // During control only move buttons away from the camera, keeping the surface edge to edge.
    private static final java.util.WeakHashMap<View,int[]> original=new java.util.WeakHashMap<>();
    public static boolean desktopInsets(View root,WindowInsets insets){
        if(!(root instanceof ViewGroup)||Build.VERSION.SDK_INT<30)return false;
        ViewGroup group=(ViewGroup)root;
        for(int i=group.getChildCount()-1;i>=0;i--){
            View child=group.getChildAt(i);
            if(!child.getClass().getName().equals("cn.elaina.codexbox.DesktopPane")||!child.isShown())continue;
            root.setPadding(0,0,0,0);
            android.graphics.Insets safe=insets.getInsetsIgnoringVisibility(WindowInsets.Type.displayCutout());
            ViewGroup pane=(ViewGroup)child;
            for(int k=0;k<pane.getChildCount();k++){
                View v=pane.getChildAt(k);
                if(!(v.getLayoutParams() instanceof FrameLayout.LayoutParams))continue;
                FrameLayout.LayoutParams p=(FrameLayout.LayoutParams)v.getLayoutParams();
                if(p.width==-1||p.gravity<0)continue;
                int[] def=original.computeIfAbsent(v,x->new int[]{p.leftMargin,p.topMargin,p.rightMargin});
                int side=Gravity.getAbsoluteGravity(p.gravity,pane.getLayoutDirection())&Gravity.HORIZONTAL_GRAVITY_MASK;
                int left=def[0]+(side==Gravity.LEFT?safe.left:0);
                int right=def[2]+(side==Gravity.RIGHT?safe.right:0);
                int top=def[1]+((p.gravity&Gravity.VERTICAL_GRAVITY_MASK)==Gravity.TOP?safe.top:0);
                if(p.leftMargin!=left||p.rightMargin!=right||p.topMargin!=top){
                    p.leftMargin=left;p.rightMargin=right;p.topMargin=top;v.setLayoutParams(p);
                }
            }
            return true;
        }
        return false;
    }
    public static void immersive(android.app.Activity a,boolean active){
        Window w=a.getWindow();
        if(Build.VERSION.SDK_INT>=28){
            WindowManager.LayoutParams params=w.getAttributes();
            params.layoutInDisplayCutoutMode=active?(Build.VERSION.SDK_INT>=30?3:1):0;
            w.setAttributes(params);
        }
        w.getDecorView().requestApplyInsets();
    }
}
