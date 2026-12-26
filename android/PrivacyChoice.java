package box.mobile;

final class PrivacyChoice {
    static String next(String current,String tapped){
        if(!"displayOff".equals(tapped)&&!"privacyScreen".equals(tapped))throw new IllegalArgumentException();
        return tapped.equals(current)?"normal":tapped;
    }
}
