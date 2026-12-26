package box.mobile;

public final class Wake {
    public static boolean valid(String ip,String mac){
        return PairCode.local(ip)&&mac!=null&&mac.matches("[0-9A-F][02468ACE](:[0-9A-F]{2}){5}")&&!mac.equals("00:00:00:00:00:00");
    }
    public static String[] parse(String raw){
        if(raw==null||raw.length()>48)return null;
        String[] fields=raw.split("\\|",-1);
        return fields.length==3&&"CBW1".equals(fields[0])&&valid(fields[1],fields[2])?fields:null;
    }
}
