package box.mobile;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.ImageFormat;
import android.hardware.Camera;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Private scan screen. Only luminance bytes are decoded, entirely on the phone. */
@SuppressWarnings("deprecation")
public final class ScanActivity extends Activity implements SurfaceHolder.Callback {
    private Camera camera;
    private SurfaceView preview;
    private TextView hint;
    private boolean resumed,ready,done;
    private int width,height;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        LinearLayout page=new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setBackgroundColor(Color.rgb(12,20,34));
        TextView title=label(getIntent().getBooleanExtra("wake",false)?"扫描远程开机二维码":"扫描电脑上的配对二维码",20);
        page.addView(title);
        FrameLayout frame=new FrameLayout(this);
        preview=new SurfaceView(this);
        frame.addView(preview,new FrameLayout.LayoutParams(-1,-1,Gravity.CENTER));
        page.addView(frame,new LinearLayout.LayoutParams(-1,0,1));
        hint=label(getIntent().getBooleanExtra("wake",false)?"对准电脑设置中的开机码，仅保存唤醒地址":"对准自己的电脑，识别后将自动配对",15);
        page.addView(hint);
        TextView back=label("返回手动连接",16);
        back.setTextColor(Color.rgb(130,186,255));
        back.setOnClickListener(v->finish());
        page.addView(back);
        setContentView(page);
        preview.getHolder().addCallback(this);
        if(checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED)
            requestPermissions(new String[]{Manifest.permission.CAMERA},47);
    }
    private TextView label(String s,int size){
        TextView t=new TextView(this);
        t.setGravity(Gravity.CENTER);t.setTextColor(Color.WHITE);t.setText(s);t.setTextSize(size);
        int pad=(int)(getResources().getDisplayMetrics().density*17);
        t.setPadding(pad,pad,pad,pad);
        return t;
    }
    @Override public void onRequestPermissionsResult(int id,String[] permissions,int[] results){
        super.onRequestPermissionsResult(id,permissions,results);
        if(id==47 && results.length>0 && results[0]==PackageManager.PERMISSION_GRANTED)openCamera();
        else hint.setText("扫码需要相机权限，也可返回使用口令连接。");
    }
    @Override public void onResume(){super.onResume();resumed=true;openCamera();}
    @Override public void onPause(){resumed=false;closeCamera();super.onPause();}
    @Override public void onDestroy(){worker.shutdownNow();super.onDestroy();}
    @Override public void surfaceCreated(SurfaceHolder holder){ready=true;openCamera();}
    @Override public void surfaceChanged(SurfaceHolder h,int format,int w,int height){}
    @Override public void surfaceDestroyed(SurfaceHolder holder){ready=false;closeCamera();}
    private void closeCamera(){
        Camera c=camera;camera=null;
        if(c!=null){try{c.setPreviewCallback(null);c.stopPreview();}catch(Exception ignored){}finally{c.release();}}
    }
    private void openCamera(){
        if(done || camera!=null || !ready || !resumed || checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED)return;
        try{
            int id=0;
            Camera.CameraInfo info=new Camera.CameraInfo();
            for(int n=0;n<Camera.getNumberOfCameras();n++){
                Camera.getCameraInfo(n,info);
                if(info.facing==Camera.CameraInfo.CAMERA_FACING_BACK){id=n;break;}
            }
            Camera.getCameraInfo(id,info);
            camera=Camera.open(id);
            Camera.Parameters p=camera.getParameters();
            int best=Integer.MAX_VALUE;
            for(Camera.Size s:p.getSupportedPreviewSizes()){
                int diff=Math.abs(s.width-1280)+Math.abs(s.height-720);
                if(diff<best){width=s.width;height=s.height;best=diff;}
            }
            p.setPreviewSize(width,height);
            p.setPreviewFormat(ImageFormat.NV21);
            if(p.getSupportedFocusModes().contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE))
                p.setFocusMode(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE);
            camera.setParameters(p);
            int rotation=(info.orientation+360-90*getWindowManager().getDefaultDisplay().getRotation())%360;
            camera.setDisplayOrientation(rotation);
            FrameLayout parent=(FrameLayout)preview.getParent();
            float ratio=rotation%180==0?(float)width/height:(float)height/width;
            int w=Math.min(parent.getWidth(),Math.round(parent.getHeight()*ratio));
            if(w>0)preview.setLayoutParams(new FrameLayout.LayoutParams(w,Math.round(w/ratio),Gravity.CENTER));
            camera.setPreviewDisplay(preview.getHolder());
            camera.startPreview();
            next();
        }catch(Exception e){closeCamera();hint.setText("相机不可用，请检查权限或返回手动连接。");}
    }
    private void next(){
        if(camera==null||done||!resumed)return;
        camera.setOneShotPreviewCallback((data,src)->{
            if(src!=camera||done||!resumed)return;
            final int w=width,h=height;
            worker.execute(()->{
                String raw=null;
                try{
                    LuminanceSource y=new PlanarYUVLuminanceSource(data,w,h,0,0,w,h,false);
                    raw=new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(y))).getText();
                }catch(Exception ignored){}
                final String value=raw;
                runOnUiThread(()->{
                    if(camera!=src || done || !resumed)return;
                    if(getIntent().getBooleanExtra("wake",false)?Wake.parse(value)!=null:PairCode.parse(value)!=null){
                        done=true;
                        setResult(RESULT_OK,new Intent().putExtra("box",value));
                        finish();
                    }else{
                        if(value!=null)hint.setText("请扫描 Codex Box 管理面板生成的二维码");
                        preview.postDelayed(this::next,100);
                    }
                });
            });
        });
    }
}
