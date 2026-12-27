package box.mobile;

import android.app.Activity;
import android.content.Context;
import android.content.ContextWrapper;
import android.graphics.Color;
import android.text.*;
import android.view.*;
import android.view.inputmethod.*;
import org.json.*;
import java.lang.reflect.Method;

/** Window-local IME target. No dialog, editable widget, extracted text, or visible input bar. */
public final class RemoteIme extends View {
    private final View pane;
    private final Method send;
    private boolean shown,waitingForWindow;
    private int generation;
    private final InputMethodManager manager;
    private RemoteIme(Activity a,View pane) throws Exception{
        super(a);
        this.pane=pane;
        send=pane.getClass().getDeclaredMethod("send",JSONObject.class);
        send.setAccessible(true);
        manager=a.getSystemService(InputMethodManager.class);
        setFocusableInTouchMode(true);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        setSaveEnabled(false);
        if(android.os.Build.VERSION.SDK_INT>=26)setImportantForAutofill(IMPORTANT_FOR_AUTOFILL_NO);
    }
    public static void open(View target){
        Context c=target.getContext();
        while(c instanceof ContextWrapper&&!(c instanceof Activity))c=((ContextWrapper)c).getBaseContext();
        if(!(c instanceof Activity)||!(target instanceof ViewGroup))return;
        Activity a=(Activity)c;
        try{
            ViewGroup parent=(ViewGroup)target;
            RemoteIme sink=parent.findViewWithTag("box.remote.ime");
            if(sink==null){
                sink=new RemoteIme(a,target);sink.setTag("box.remote.ime");
                parent.addView(sink,new ViewGroup.LayoutParams(1,1));
            }
            sink.toggle();
        }catch(Exception e){Remote.show(a,"无法打开系统键盘");}
    }
    private void toggle(){
        WindowInsets insets=getRootWindowInsets();
        boolean open=android.os.Build.VERSION.SDK_INT>=30&&insets!=null?insets.isVisible(WindowInsets.Type.ime()):shown;
        if(open&&hasFocus()){
            manager.hideSoftInputFromWindow(getWindowToken(),0);
            waitingForWindow=shown=false;generation++;clearFocus();return;
        }
        requestFocus();
        waitingForWindow=true;
        requestKeyboard(++generation,0);
    }
    @Override public void onWindowFocusChanged(boolean focused){
        super.onWindowFocusChanged(focused);
        if(focused&&waitingForWindow&&hasFocus())requestKeyboard(++generation,0);
    }
    private void requestKeyboard(int serial,int attempts){
        postDelayed(()->{
            if(serial!=generation||!isAttachedToWindow()||!waitingForWindow||!hasFocus())return;
            // First-use immersive help or an IME transition can own window focus temporarily.
            if(!hasWindowFocus())return;
            if(manager.isActive(this)){
                if(manager.showSoftInput(this,InputMethodManager.SHOW_IMPLICIT)){
                    waitingForWindow=false;shown=true;return;
                }
            }
            if(attempts<6)requestKeyboard(serial,attempts+1);
            else waitingForWindow=false;
        },attempts==0?0:80);
    }
    private void input(JSONObject obj){
        if(!isAttachedToWindow()||!hasWindowFocus()||!hasFocus()||!pane.isShown())return;
        try{send.invoke(pane,obj);}catch(Exception ignored){}
    }
    private void key(String name){
        input(Remote.args("type","chord","keys",new JSONArray().put(name)));
    }
    private void commit(CharSequence value){
        if(value==null)return;
        String text=value.toString();
        for(int start=0;start<text.length();){
            int end=Math.min(start+1024,text.length());
            if(end<text.length()&&Character.isHighSurrogate(text.charAt(end-1)))end--;
            input(Remote.args("type","text","text",text.substring(start,end)));
            start=end;
        }
    }
    @Override public boolean onCheckIsTextEditor(){return true;}
    @Override public InputConnection onCreateInputConnection(EditorInfo info){
        info.inputType=InputType.TYPE_CLASS_TEXT;
        info.imeOptions=EditorInfo.IME_ACTION_NONE|EditorInfo.IME_FLAG_NO_EXTRACT_UI|EditorInfo.IME_FLAG_NO_FULLSCREEN|EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING;
        info.initialSelStart=info.initialSelEnd=0;
        return new BaseInputConnection(this,true){
            // The IME owns candidates. Never send composing text or synthesize a commit on dismissal.
            private boolean composing;
            @Override public boolean setComposingText(CharSequence t,int pos){
                composing=t!=null&&t.length()>0;
                return super.setComposingText(t,pos);
            }
            @Override public boolean finishComposingText(){
                composing=false;getEditable().clear();return super.finishComposingText();
            }
            @Override public boolean commitText(CharSequence t,int pos){
                String confirmed=t==null?"":t.toString();
                composing=false;getEditable().clear();commit(confirmed);return true;
            }
            @Override public boolean performEditorAction(int action){if(!composing)key("Enter");return true;}
            @Override public boolean deleteSurroundingText(int before,int after){
                if(composing)return super.deleteSurroundingText(before,after);
                for(int i=0;i<Math.min(32,before);i++)key("Backspace");
                for(int i=0;i<Math.min(32,after);i++)key("Delete");
                return true;
            }
            @Override public boolean deleteSurroundingTextInCodePoints(int before,int after){return deleteSurroundingText(before,after);}
            @Override public boolean sendKeyEvent(KeyEvent e){
                if(e.getAction()!=KeyEvent.ACTION_DOWN||composing)return true;
                switch(e.getKeyCode()){
                    case KeyEvent.KEYCODE_DEL:key("Backspace");break;
                    case KeyEvent.KEYCODE_ENTER:key("Enter");break;
                    case KeyEvent.KEYCODE_TAB:key("Tab");break;
                    default:int ch=e.getUnicodeChar();if(ch>0&&Character.isValidCodePoint(ch))commit(new String(Character.toChars(ch)));
                }
                return true;
            }
        };
    }
    @Override protected void onDetachedFromWindow(){
        waitingForWindow=false;generation++;
        if(hasFocus())manager.hideSoftInputFromWindow(getWindowToken(),0);
        super.onDetachedFromWindow();
    }
    public static void shortcuts(View pane){
        try{
            Method panel=pane.getClass().getDeclaredMethod("showPanel",String.class);
            panel.setAccessible(true);panel.invoke(pane,"shortcuts");
        }catch(Exception ignored){}
    }
}
