package box.mobile;

import java.util.regex.*;

/** One signed APK per stable GitHub release. Never accept arbitrary download paths. */
final class ReleaseInfo {
    private static final Pattern APK=Pattern.compile("^([0-9a-f]{64})  CodexBox-([0-9]{1,6}\\.[0-9]{1,6}\\.[0-9]{1,6})\\.apk$",Pattern.MULTILINE);
    final String digest,version;
    long asset;
    private ReleaseInfo(String digest,String version){this.digest=digest;this.version=version;}
    static ReleaseInfo parse(String manifest){
        Matcher m=APK.matcher(manifest);
        if(!m.find())throw new IllegalArgumentException("Missing APK");
        ReleaseInfo release=new ReleaseInfo(m.group(1),m.group(2));
        if(m.find())throw new IllegalArgumentException("Ambiguous APK");
        return release;
    }
    boolean newer(String installed){
        String[] a=version.split("\\."),b=installed.split("\\.");
        for(int i=0;i<3;i++){
            int x=Integer.parseInt(a[i]),y=Integer.parseInt(b[i]);
            if(x!=y)return x>y;
        }
        return false;
    }
    boolean prompt(boolean manual,int installed,int muted,String offered){
        return manual||(installed!=muted&&!version.equals(offered));
    }
}
