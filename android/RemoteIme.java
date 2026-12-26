package box.mobile;

import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.content.ContextWrapper;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.text.*;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.*;
import org.json.*;
import java.lang.reflect.Method;

/** Use the selected system IME. Hold composing spans locally until a candidate is committed. */
public final class RemoteIme extends EditText {
    private final View pane;
    private final Method send;
    private boolean clearing;

    private RemoteIme(Activity a,View pane) throws Exception {
        super(a);
        this.pane=pane;
        send=pane.getClass().getDeclaredMethod("send",JSONObject.class);
        send.setAccessible(true);
        setSingleLine(true);
        setInputType(InputType.TYPE_CLASS_TEXT);
        setImeOptions(EditorInfo.IME_ACTION_SEND|EditorInfo.IME_FLAG_NO_EXTRACT_UI|EditorInfo.IME_FLAG_NO_FULLSCREEN);
        setSaveEnabled(false);
        setHint("输入后直接发送到电脑");
        setTextSize(15);
        setTextColor(Sheet.dark(a)?Color.WHITE:Color.BLACK);
        setHintTextColor(0xff858997);
        setOnEditorActionListener((v,id,e)->{
            if(e==null||e.getAction()==KeyEvent.ACTION_DOWN){flush();key("Enter");}
            return true;
        });
        addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){}
            public void afterTextChanged(Editable e){if(!clearing)post(RemoteIme.this::flush);}
        });
    }
    private void input(JSONObject obj){
        if(!pane.isShown()||!isAttachedToWindow())return;
        try{send.invoke(pane,obj);}catch(Exception ignored){setError("输入通道不可用");}
    }
    private void key(String name){
        input(Remote.args("type","chord","keys",new JSONArray().put(name)));
    }
    private void flush(){
        Editable e=getText();
        if(clearing||e==null||e.length()==0||BaseInputConnection.getComposingSpanStart(e)>=0)return;
        String value=e.toString();
        clearing=true;
        try{e.clear();}finally{clearing=false;}
        for(int start=0;start<value.length();){
            int end=Math.min(start+1024,value.length());
            if(end<value.length()&&Character.isHighSurrogate(value.charAt(end-1)))end--;
            input(Remote.args("type","text","text",value.substring(start,end)));
            start=end;
        }
    }
    @Override public InputConnection onCreateInputConnection(EditorInfo info){
        InputConnection base=super.onCreateInputConnection(info);
        if(base==null)return null;
        return new InputConnectionWrapper(base,false){
            @Override public boolean finishComposingText(){
                boolean ok=super.finishComposingText();
                post(RemoteIme.this::flush);
                return ok;
            }
            @Override public boolean deleteSurroundingText(int before,int after){
                if(length()==0&&before>0&&after==0){key("Backspace");return true;}
                return super.deleteSurroundingText(before,after);
            }
            @Override public boolean deleteSurroundingTextInCodePoints(int before,int after){
                if(length()==0&&before>0&&after==0){key("Backspace");return true;}
                return super.deleteSurroundingTextInCodePoints(before,after);
            }
        };
    }
    @Override public boolean onKeyDown(int code,KeyEvent event){
        if(code==KeyEvent.KEYCODE_DEL&&length()==0){key("Backspace");return true;}
        return super.onKeyDown(code,event);
    }
    public static void open(View target){
        Context context=target.getContext();
        while(context instanceof ContextWrapper&&!(context instanceof Activity))context=((ContextWrapper)context).getBaseContext();
        if(!(context instanceof Activity))return;
        Activity a=(Activity)context;
        try{
            Dialog d=new Dialog(a);
            d.requestWindowFeature(Window.FEATURE_NO_TITLE);
            Window w=d.getWindow();
            w.setGravity(Gravity.BOTTOM);w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
            w.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
            w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE|WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
            LinearLayout row=new LinearLayout(a);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setBackground(Sheet.round(a,Sheet.dark(a)?0xff22242b:0xfffafafa,20));
            int pad=Sheet.dp(a,10);row.setPadding(pad,pad,pad,pad);
            RemoteIme edit=new RemoteIme(a,target);
            row.addView(edit,new LinearLayout.LayoutParams(0,Sheet.dp(a,46),1));
            for(String name:new String[]{"⋯","↵","完成"}){
                TextView button=Sheet.pill(a,name,0x202f80ff,Sheet.BLUE);
                button.setPadding(0,0,0,0);
                button.setContentDescription("⋯".equals(name)?"电脑快捷键":"↵".equals(name)?"回车":name);
                button.setOnClickListener(v->{
                    if("完成".equals(name))d.dismiss();
                    else if("⋯".equals(name)){
                        d.dismiss();
                        try{
                            Method panel=target.getClass().getDeclaredMethod("showPanel",String.class);
                            panel.setAccessible(true);panel.invoke(target,"shortcuts");
                        }catch(Exception ignored){Remote.show(a,"快捷键不可用");}
                    }else edit.key("Enter");
                });
                row.addView(button,new LinearLayout.LayoutParams(Sheet.dp(a,"完成".equals(name)?65:49),Sheet.dp(a,44)));
            }
            d.setContentView(row);d.show();
            w.setLayout(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT);
            edit.requestFocus();
            edit.post(()->a.getSystemService(InputMethodManager.class).showSoftInput(edit,InputMethodManager.SHOW_IMPLICIT));
        }catch(Exception e){Remote.show(a,"无法打开系统键盘");}
    }
}
