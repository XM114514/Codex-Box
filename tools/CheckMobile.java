package box.mobile;

/** java -ea with compiled mobile classes, SDK android.jar and Kotlin stdlib. */
public final class CheckMobile {
    public static void main(String[] args) throws Exception {
        // Cross-check the boot status protocol against the disposable host fixture.
        byte[] challenge=new byte[17];java.util.Arrays.fill(challenge,(byte)1);
        byte[] probe=new byte[17];
        probe[0]=3;
        byte[] proof=new byte[81];
        proof[0]=4;
        byte[] scope=BootLink.key("fixture",2);
        System.arraycopy(BootLink.mac(scope,java.util.Arrays.copyOf(proof,49)),0,proof,49,32);
        assert BootLink.verify(proof,probe,scope);
        proof[22]^=1;
        assert !BootLink.verify(proof,probe,scope);
        assert !BootLink.verify(new byte[0],probe,scope);
        byte[] key=BootLink.mac("fixture".getBytes("UTF-8"),"CodexBox/boot/v1".getBytes("UTF-8"));
        assert java.util.HexFormat.of().formatHex(BootLink.mac(key,challenge)).equals("3e9dd47817aa71c4bd86ad77fda650534a2ecd440441f111226215dfedbd9832");
        String hash=String.join("",java.util.Collections.nCopies(64,"a"));
        String manifest=hash+"  CodexBox.exe\r\n"+hash+"  CodexBox-1.12.0.apk\r\n";
        ReleaseInfo found=ReleaseInfo.parse(manifest);
        assert found.digest.equals(hash)&&found.version.equals("1.12.0");
        assert found.newer("1.9.0")&&!found.newer("1.12.0")&&!found.newer("2.0.0");
        assert found.prompt(false,20,-1,"");
        assert !found.prompt(false,20,-1,"1.12.0");
        assert !found.prompt(false,20,20,"");
        ReleaseInfo later=ReleaseInfo.parse(manifest.replace("1.12.0","2.0.0"));
        assert !later.prompt(false,20,20,"1.12.0");
        assert later.prompt(true,20,20,"2.0.0");
        assert later.prompt(false,21,20,"");
        for(String bad:new String[]{manifest+manifest,manifest.replace("1.12.0","../1.0"),"bad size",""}){
            try{ReleaseInfo.parse(bad);throw new AssertionError("accepted invalid manifest");}
            catch(IllegalArgumentException expected){}
        }
        for(String current:new String[]{"normal","displayOff","privacyScreen"}){
            for(String tapped:new String[]{"displayOff","privacyScreen"}){
                String next=PrivacyChoice.next(current,tapped);
                assert next.equals(current.equals(tapped)?"normal":tapped);
            }
        }
        assert ClipboardSync.valid("复制🫧") && ClipboardSync.valid("a".repeat(8192));
        assert !ClipboardSync.valid("中".repeat(3000)) && !ClipboardSync.valid("x\0y");
        assert !ClipboardSync.valid("") && !ClipboardSync.valid(null);
        assert Motion.ENTER.getInterpolation(0f)==0f && Motion.PRESS.getInterpolation(1f)==1f;
        assert Motion.PRESS.getInterpolation(.5f)<.5f && Motion.ENTER.getInterpolation(.5f)>.5f;
        for(String hook:new String[]{"settings","about","spin","privacy"}){
            assert java.lang.reflect.Modifier.isStatic(Mobile.class.getMethod(hook,android.app.Activity.class).getModifiers());
        }
        System.out.println("Manifest, update suppression, six display transitions, clipboard limits, Miuix easing and Kotlin hooks OK");
    }
}
