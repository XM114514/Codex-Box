package box.mobile;

import android.app.Activity;

import android.widget.Toast;
import java.lang.reflect.Method;
import java.util.concurrent.atomic.AtomicBoolean;

/** Runs only after a tap in the selected account's credit details. */
public final class Redeem {
    public static String creditId(org.json.JSONObject item){
        return ResetCredits.first(item,"credit_id","creditId","id");
    }
    public static void choice(Activity a,android.widget.LinearLayout panel,Object card,Object coupon){
        try{
            if(!(Boolean)coupon.getClass().getMethod("available").invoke(coupon))return;
            String id=(String)coupon.getClass().getField("boxCredit").get(coupon);
            if(id==null||id.isEmpty()||id.length()>512)return;
            Object expiry=read(coupon,"Expiry");
            String until=expiry instanceof Long?"到期时间  "+new java.text.SimpleDateFormat("yyyy-MM-dd HH:mm",java.util.Locale.CHINA)
                .format(new java.util.Date((Long)expiry*1000L)):"无到期时间";
            String title=text(coupon,"Title");
            android.widget.TextView button=Sheet.pill(a,"重置",0x19327cf6,Sheet.BLUE);
            button.setContentDescription("使用这次重置，"+until);
            button.setOnClickListener(v->begin(a,card,id,(title.isEmpty()?"所选重置":title)+"\n"+until));
            Sheet.add(a,panel,button,8);
        }catch(Exception ignored){}
    }
    private static final AtomicBoolean busy=new AtomicBoolean();
    private static boolean alive(Activity a){return !a.isDestroyed()&&!a.isFinishing();}
    private static void notice(Activity a,String text){
        Toast.makeText(a.getApplicationContext(),text,Toast.LENGTH_LONG).show();
    }
    private static Object read(Object o,String key)throws Exception{
        return o.getClass().getMethod("get"+key).invoke(o);
    }
    private static String text(Object o,String key)throws Exception{
        Object v=read(o,key);
        return v instanceof String?(String)v:"";
    }
    private static void refresh(Activity a,Object card){
        if(!alive(a))return;
        try{
            Class<?> base=Class.forName("cn.elaina.codexbox.AccountsActivity");
            for(String name:new String[]{"forgetDetails","refresh","fetchDetails"}){
                boolean fetch=name.equals("fetchDetails");
                Method method=fetch?base.getDeclaredMethod(name,card.getClass(),boolean.class)
                                   :base.getDeclaredMethod(name,card.getClass());
                method.setAccessible(true);
                if(fetch)method.invoke(a,card,true);else method.invoke(a,card);
            }
        }catch(Exception e){notice(a,"请在账号页刷新最新额度");}
    }
    static void begin(Activity a,Object card){begin(a,card,null,"优先使用最早到期的一次");}
    static void begin(Activity a,Object card,String requested,String labelText){
        if(!busy.compareAndSet(false,true)){notice(a,"请等待上次请求完成");return;}
        try{
            Object account=read(card,"Account");
            String id=text(account,"Id"),token=text(account,"Token"),email=text(account,"Email");
            if(id.isEmpty()||token.isEmpty()||(Boolean)account.getClass().getMethod("expired",long.class)
                    .invoke(account,System.currentTimeMillis()/1000))throw new IllegalStateException();
            String label=email.isEmpty()?text(account,"Label"):email;
            String identity=label+" · "+id.substring(Math.max(0,id.length()-6));
            ResetCredits.Transport api=ResetCredits.http(id,token);
            notice(a,"正在查询可用重置次数…");
            new Thread(()->{
                try{
                    String grant=ResetCredits.select(api,System.currentTimeMillis(),requested);
                    a.runOnUiThread(()->{
                        if(!alive(a)||a.isChangingConfigurations()){busy.set(false);return;}
                        AtomicBoolean submitted=new AtomicBoolean();
                        new Sheet.Builder(a).setOnDismissListener(d->{if(!submitted.get())busy.set(false);}).setTitle("确认使用一次重置？")
                            .setMessage(identity+"\n\n"+labelText+"\n成功后将扣除一次重置机会，无法撤回。")
                            .setNegativeButton("取消",(dialog,i)->busy.set(false))
                            .setOnCancelListener(d->busy.set(false))
                            .setPositiveButton("确认重置",(dialog,i)->{
                                submitted.set(true);
                                try{
                                    if(read(card,"Account")!=account)throw new IllegalStateException();
                                }catch(Exception changed){busy.set(false);notice(a,"账号已变化，请重新选择");return;}
                                notice(a,"正在重置，请勿重复提交");
                                new Thread(()->{
                                    String message;
                                    try{ResetCredits.consume(api,grant);message="重置成功，正在刷新额度";}
                                    catch(ResetCredits.Problem reason){message=reason.getMessage();}
                                    catch(Exception uncertain){message="重置结果未知，未自动重试。请先核对剩余次数";}
                                    final String result=message;
                                    a.runOnUiThread(()->{busy.set(false);notice(a,result);refresh(a,card);});
                                },"Confirm reset").start();
                            }).show();
                    });
                }catch(Exception e){
                    busy.set(false);
                    a.runOnUiThread(()->notice(a,e instanceof ResetCredits.Problem?e.getMessage():"无法读取重置次数，未提交重置"));
                }
            },"Check reset availability").start();
        }catch(Exception e){busy.set(false);notice(a,"请先刷新账号登录状态");}
    }
}
