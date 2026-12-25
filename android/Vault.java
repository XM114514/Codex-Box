package box.mobile;

import android.content.Context;
import android.security.keystore.*;
import android.util.Base64;
import java.security.KeyStore;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/** The key is non-exportable and the ciphertext remains in app-private preferences. */
final class Vault {
    private static final String ALIAS="CodexBoxLocal1";
    private static synchronized SecretKey key() throws Exception {
        KeyStore store=KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if(store.containsAlias(ALIAS))return (SecretKey)store.getKey(ALIAS,null);
        KeyGenerator gen=KeyGenerator.getInstance("AES","AndroidKeyStore");
        gen.init(new KeyGenParameterSpec.Builder(ALIAS,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return gen.generateKey();
    }
    static boolean save(Context c,String slot,String text){
        try{
            android.content.SharedPreferences.Editor ed=c.getSharedPreferences("vault",0).edit();
            if(text.isEmpty())return ed.remove(slot).commit();
            Cipher enc=Cipher.getInstance("AES/GCM/NoPadding");enc.init(Cipher.ENCRYPT_MODE,key());
            enc.updateAAD(slot.getBytes(StandardCharsets.UTF_8));
            byte[] ct=enc.doFinal(text.getBytes(StandardCharsets.UTF_8)),iv=enc.getIV();
            if(iv.length!=12)return false;
            byte[] blob=Arrays.copyOf(iv,12+ct.length);System.arraycopy(ct,0,blob,12,ct.length);
            return ed.putString(slot,Base64.encodeToString(blob,Base64.NO_WRAP)).commit();
        }catch(Exception e){return false;}
    }
    static String read(Context c,String slot){
        try{
            String value=c.getSharedPreferences("vault",0).getString(slot,"");
            if(value.isEmpty())return "";
            byte[] b=Base64.decode(value,Base64.NO_WRAP);
            Cipher dec=Cipher.getInstance("AES/GCM/NoPadding");
            dec.init(Cipher.DECRYPT_MODE,key(),new GCMParameterSpec(128,b,0,12));
            dec.updateAAD(slot.getBytes(StandardCharsets.UTF_8));
            return new String(dec.doFinal(b,12,b.length-12),StandardCharsets.UTF_8);
        }catch(Exception e){return "";}
    }
}
