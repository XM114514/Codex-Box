package box.mobile;

import android.app.Activity;
import android.content.ContentResolver;
import android.graphics.*;
import android.net.Uri;
import java.io.*;
import java.util.zip.Deflater;
import java.util.zip.DeflaterOutputStream;

/** Only the selected clipboard content URI, never a file path, intent or network URL. */
final class ClipImage {
    final byte[] bytes;
    final int width,height;
    final long tag;
    int at;
    ClipImage(byte[] bytes,int w,int h){
        this.bytes=bytes;width=w;height=h;tag=1+(System.nanoTime()&0xFFFFFFFFFFFFL);
    }
    static ClipImage read(Activity a,Uri uri)throws IOException{
        if(!"content".equals(uri.getScheme()))throw new IOException();
        ContentResolver resolver=a.getContentResolver();
        String mime=resolver.getType(uri);
        if(mime==null||!mime.startsWith("image/"))throw new IOException();
        BitmapFactory.Options opts=new BitmapFactory.Options();
        opts.inJustDecodeBounds=true;
        try(InputStream in=resolver.openInputStream(uri)){BitmapFactory.decodeStream(in,null,opts);}
        if(opts.outWidth<1||opts.outHeight<1||opts.outWidth>32768||opts.outHeight>32768)throw new IOException();
        opts.inJustDecodeBounds=false;opts.inSampleSize=1;opts.inPreferredConfig=Bitmap.Config.ARGB_8888;
        while((long)opts.outWidth*opts.outHeight>4194304L*opts.inSampleSize*opts.inSampleSize||
                Math.max(opts.outWidth,opts.outHeight)>8192*opts.inSampleSize)opts.inSampleSize*=2;
        Bitmap b;
        try(InputStream in=resolver.openInputStream(uri)){b=BitmapFactory.decodeStream(in,null,opts);}
        if(b==null)throw new IOException();
        try{
            int w=b.getWidth(),h=b.getHeight();
            if((long)w*h>4194304||w>8192||h>8192)throw new IOException();
            int[] pixels=new int[w];
            ByteArrayOutputStream data=new ByteArrayOutputStream();
            Deflater z=new Deflater(1);
            try(DeflaterOutputStream stream=new DeflaterOutputStream(data,z)){
                byte[] row=new byte[(w*3+3)&~3];
                for(int y=h-1;y>=0;y--){
                    b.getPixels(pixels,0,w,0,y,w,1);
                    int i=0;
                    for(int pixel:pixels){
                        int alpha=pixel>>>24;
                        for(int shift=0;shift<=16;shift+=8){
                            row[i++]=(byte)((((pixel>>>shift)&255)*alpha+127)/255+255-alpha);
                        }
                    }
                    stream.write(row);
                }
            }finally{z.end();}
            return new ClipImage(data.toByteArray(),w,h);
        }finally{b.recycle();}
    }
}
