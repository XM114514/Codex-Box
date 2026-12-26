package box.mobile;
import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import javax.imageio.ImageIO;
import java.io.File;

// Decode rendered test fixtures with the same QR decoder and parser as the APK.
public class CheckQr {
    public static void main(String[] args) throws Exception {
        for(String path:args) {
            var img=ImageIO.read(new File(path));
            int w=img.getWidth(),h=img.getHeight();
            var lum=new RGBLuminanceSource(w,h,img.getRGB(0,0,w,h,null,0,w));
            String raw=new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(lum))).getText();
            if(path.endsWith("wake.png")){
                String[] fields=Wake.parse(raw);
                if(fields==null||!fields[1].equals("192.168.10.20")||!fields[2].equals("02:10:20:30:40:50")||PairCode.parse(raw)!=null)
                    throw new AssertionError("WOL fields");
                for(String bad:new String[]{raw+"|",raw.replace("192.168","8.8"),raw.replace("02:","03:"),raw.replace("CBW1","CBX1"),raw.replace(fields[2],"00:00:00:00:00:00")})
                    if(Wake.parse(bad)!=null)throw new AssertionError("Invalid WOL");
                System.out.println("WOL QR OK");
                continue;
            }
            if(Wake.parse(raw)!=null)throw new AssertionError("Unexpected WOL code");
            var pair=PairCode.parse(raw);
            if(pair==null || !pair.url.equals("wss://192.168.10.20:48521") || !pair.secret.equals("48219536") ||
                !pair.pin.equals("13DA712C5F19002A".repeat(4)))throw new AssertionError("Unexpected decoded fields");
            for(String bad:new String[]{raw+"|",raw.replace("192.168","8.8"),raw.replace("48521","443"),raw.substring(0,raw.length()-1),"https://invalid.invalid"})
                if(PairCode.parse(bad)!=null)throw new AssertionError("Accepted invalid code");
            if(PairCode.parse(raw.replace("48521","48522"))==null)throw new AssertionError("Fallback port rejected");
            System.out.println("QR OK: "+path);
        }
    }
}
