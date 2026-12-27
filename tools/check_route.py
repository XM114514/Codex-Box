"""Verify the actual LocalRoute class with synthetic Android network and display objects."""
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import subprocess

stubs = {
"android/content/SharedPreferences":"public interface SharedPreferences {boolean getBoolean(String key,boolean d);}",
"android/content/Context":"""
public class Context {
    public boolean enable=false;
    public android.net.ConnectivityManager manager=new android.net.ConnectivityManager();
    public <T>T getSystemService(Class<T> kind){return kind.cast(manager);}
    public SharedPreferences getSharedPreferences(String n,int mode){
        assert n.equals("appearance");return (key,d)->key.equals("lanWifi")&&enable;
    }
}""",
"android/app/Activity":"public class Activity extends android.content.Context {}",
"android/net/ConnectivityManager":"""
public class ConnectivityManager {
    public Network[] nets={};
    public Network[] getAllNetworks(){return nets;}
    public NetworkCapabilities getNetworkCapabilities(Network n){return n.cap;}
}""",
"android/net/Network":"""
public class Network {
    public boolean bound;
    final NetworkCapabilities cap;
    public Network(boolean wifi,boolean vpn){cap=new NetworkCapabilities(wifi,vpn);}
    public void bindSocket(java.net.DatagramSocket s){bound=true;}
    public javax.net.SocketFactory getSocketFactory(){bound=true;return javax.net.SocketFactory.getDefault();}
}""",
"android/net/NetworkCapabilities":"""
public class NetworkCapabilities {
    boolean wifi,vpn;
    NetworkCapabilities(boolean w,boolean v){wifi=w;vpn=v;}
    public boolean hasTransport(int kind){assert kind==1;return wifi;}
    public boolean hasCapability(int kind){assert kind==15;return !vpn;}
}""",
"android/os/Build":"public class Build {public static class VERSION {public static int SDK_INT=35;}}",
"android/graphics/Insets":"public class Insets {public int left,right,top;}",
"android/view/WindowInsets":"""
public class WindowInsets {
    public static class Type {public static int displayCutout(){return 128;}}
    public android.graphics.Insets safe=new android.graphics.Insets();
    public android.graphics.Insets getInsetsIgnoringVisibility(int kind){assert kind==128;return safe;}
}""",
"android/view/Gravity":"public class Gravity {public static int getAbsoluteGravity(int g,int dir){return g;}}",
"android/view/View":"""
public class View {
    public int left=80;
    public boolean shown=true;
    public boolean isShown(){return shown;}
    public void setPadding(int l,int t,int r,int b){left=l;}
    public ViewGroup.LayoutParams p;
    public ViewGroup.LayoutParams getLayoutParams(){return p;}
    public void setLayoutParams(ViewGroup.LayoutParams params){p=params;}
}""",
"android/view/ViewGroup":"""
public class ViewGroup extends View {
    public static class LayoutParams { public int width; }
    public java.util.List<View> views=new java.util.ArrayList<>();
    public View getChildAt(int i){return views.get(i);}
    public int getChildCount(){return views.size();}
    public int getLayoutDirection(){return 0;}
}""",
"android/widget/FrameLayout":"""
public class FrameLayout extends android.view.ViewGroup {
    public static class LayoutParams extends android.view.ViewGroup.LayoutParams{
        public int gravity,leftMargin=8,rightMargin=8,topMargin=12;
    }
}""",
"cn/elaina/codexbox/DesktopPane":"public class DesktopPane extends android.widget.FrameLayout {}",
"box/mobile/Link":"class Link {static android.app.Activity a=new android.app.Activity();static android.app.Activity owner(){return a;}}",
"box/mobile/RouteTest":"""
import android.net.Network;
import android.view.*;
import android.widget.FrameLayout.LayoutParams;
import java.net.Proxy;
import javax.net.SocketFactory;
public class RouteTest {
    public static class Client {
        public boolean direct;
        public SocketFactory factory;
        public Client newBuilder(){return new Client();}
        public Client proxy(Proxy proxy){direct=proxy==Proxy.NO_PROXY;return this;}
        public Client socketFactory(SocketFactory f){factory=f;return this;}
        public Client build(){return this;}
    }
    public static void main(String[] args){
        var a=Link.owner();
        var client=new Client();
        var vpn=new Network(true,true);
        var cell=new Network(false,false);
        var wifi=new Network(true,false);
        a.manager.nets=new Network[]{vpn,cell,wifi};
        assert LocalRoute.client(client)==client;
        LocalRoute.discovery(null);assert !wifi.bound;
        a.enable=true;
        var selected=(Client)LocalRoute.client(client);
        assert selected!=client&&selected.direct&&selected.factory!=null&&wifi.bound;
        assert !client.direct&&client.factory==null&&!vpn.bound&&!cell.bound;
        wifi.bound=false;LocalRoute.discovery(null);assert wifi.bound;
        a.manager.nets=new Network[]{vpn,cell};
        assert LocalRoute.client(client)==client;
        var root=new ViewGroup();
        var insets=new WindowInsets();
        insets.safe.left=80;
        assert !LocalRoute.desktopInsets(root,insets)&&root.left==80;
        var desktop=new cn.elaina.codexbox.DesktopPane();
        root.views.add(desktop);
        for(int gravity:new int[]{3,5,3}){
            var v=new View();var p=new LayoutParams();
            p.gravity=gravity;p.width=desktop.views.size()==2?-1:120;
            v.setLayoutParams(p);desktop.views.add(v);
        }
        for(int i=0;i<2;i++)assert LocalRoute.desktopInsets(root,insets);
        var left=(LayoutParams)desktop.views.get(0).p;
        var right=(LayoutParams)desktop.views.get(1).p;
        var surface=(LayoutParams)desktop.views.get(2).p;
        assert root.left==0&&left.leftMargin==88&&right.rightMargin==8&&surface.leftMargin==8;
        insets.safe.left=0;insets.safe.right=90;
        assert LocalRoute.desktopInsets(root,insets);
        assert left.leftMargin==8&&right.rightMargin==98&&surface.rightMargin==8;
        desktop.shown=false;
        assert !LocalRoute.desktopInsets(root,insets);
        System.out.println("Wi-Fi opt-in, VPN fallback, isolated clients, cutout rotation and full surface OK");
    }
}"""
}

sdk = Path(os.environ.get('ANDROID_HOME', 'D:/Program/Code/AndroidSDK'))
cp = os.pathsep.join(['.work/android/java1180', str(sdk/'platforms/android-35/android.jar')])
with TemporaryDirectory(dir='.work') as tmp:
    files = []
    for name, code in stubs.items():
        file = Path(tmp)/(name+'.java')
        file.parent.mkdir(exist_ok=True,parents=True)
        file.write_text('package '+name.rsplit('/',1)[0].replace('/', '.')+';\n'+code, encoding='utf8')
        files.append(str(file))
    subprocess.run(['javac','-encoding','UTF-8','-cp',cp,'-d',tmp,*files],check=True)
    subprocess.run(['java','-ea','-cp',tmp+os.pathsep+cp,'box.mobile.RouteTest'],check=True)
