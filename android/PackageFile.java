package box.mobile;
import android.content.*;
import android.database.*;
import android.net.Uri;
import android.os.*;
import java.io.*;
public final class PackageFile extends ContentProvider{
    static Uri uri(){return Uri.parse("content://cn.elaina.codexbox.update/CodexBox.apk");}
    static File file(Context c){return new File(c.getCacheDir(),"CodexBox.apk");}
    public boolean onCreate(){return true;}
    public String getType(Uri u){return uri().equals(u)?"application/vnd.android.package-archive":null;}
    public ParcelFileDescriptor openFile(Uri u,String mode)throws FileNotFoundException{
        if(!uri().equals(u)||!"r".equals(mode))throw new FileNotFoundException();
        return ParcelFileDescriptor.open(file(getContext()),ParcelFileDescriptor.MODE_READ_ONLY);
    }
    public Cursor query(Uri u,String[] cols,String sel,String[]args,String sort){
        if(!uri().equals(u))return null;
        MatrixCursor c=new MatrixCursor(new String[]{"_display_name","_size"});
        c.addRow(new Object[]{"CodexBox.apk",file(getContext()).length()});return c;
    }
    public int delete(Uri u,String s,String[]a){throw new UnsupportedOperationException();}
    public int update(Uri u,ContentValues v,String s,String[]a){throw new UnsupportedOperationException();}
    public Uri insert(Uri u,ContentValues v){throw new UnsupportedOperationException();}
}
