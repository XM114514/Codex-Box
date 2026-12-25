package box.mobile;

import java.net.InetAddress;

public final class PairCode {
    public final String ip,url,secret,pin;
    private PairCode(String[] fields) {
        ip=fields[1]; url="wss://"+ip+":"+fields[2];
        secret=fields[3]; pin=fields[4];
    }
    public static boolean local(String address){
        if(address==null || !address.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}"))return false;
        for(String segment:address.split("\\.")){
            if(segment.length()>1 && segment.startsWith("0") || Integer.parseInt(segment)>255)return false;
        }
        try {return InetAddress.getByName(address).isSiteLocalAddress();}
        catch(Exception invalid){return false;}
    }
    public static PairCode parse(String raw) {
        if(raw==null || raw.length()>108)return null;
        String[] f=raw.split("\\|",-1);
        if(f.length!=5 || !"CBX1".equals(f[0]) || !f[2].matches("4852[12]") ||
           !local(f[1]) ||
           !f[3].matches("[0-9]{8}") || !f[4].matches("[A-F0-9]{64}"))return null;
        return new PairCode(f);
    }
}
