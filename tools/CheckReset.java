package box.mobile;
import java.io.IOException;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicInteger;
public class CheckReset {
    public static void main(String[] args)throws Exception{
        AtomicInteger writes=new AtomicInteger();
        ResetCredits.Transport api=body->{
            if(body==null)return "{\"data\":{\"credits\":[{\"id\":\"old\",\"expires_at\":100},{\"id\":\"spent\",\"status\":\"redeemed\"},{\"id\":\"late\"},{\"credit_id\":\"next\",\"expires_at\":\"2032-01-02T00:00:00Z\"}]}}";
            assert body.length()==2&&body.getString("credit_id").equals("next");
            UUID.fromString(body.getString("redeem_request_id"));
            writes.incrementAndGet();
            return "{\"outcome\":\"reset\"}";
        };
        String id=ResetCredits.select(api,1700000000000L);
        assert id.equals("next")&&writes.get()==0;
        assert ResetCredits.select(api,1700000000000L,"late").equals("late");
        for(String bad:new String[]{"old","spent","missing",""}){
            try{ResetCredits.select(api,1700000000000L,bad);throw new AssertionError();}
            catch(ResetCredits.Problem expected){}
        }
        assert ResetCredits.select(b->"{\"rate_limit_reset_credits\":{\"credits\":[{\"id\":\"late\"}]}}",1,"late").equals("late");
        assert writes.get()==0;
        ResetCredits.consume(api,id);
        assert writes.get()==1;
        for(String code:new String[]{"no_credit","nothing_to_reset","already_redeemed"}){
            try{ResetCredits.consume(b->"{\"code\":\""+code+"\"}",id);throw new AssertionError();}
            catch(ResetCredits.Problem expected){}
        }
        try{ResetCredits.select(b->"[]",0);throw new AssertionError();}catch(ResetCredits.Problem expected){}
        try{ResetCredits.consume(b->"{\"code\":\"unknown\"}",id);throw new AssertionError();}catch(IOException expected){}
        try{ResetCredits.consume(b->{writes.incrementAndGet();throw new IOException();},id);throw new AssertionError();}catch(IOException expected){}
        assert writes.get()==2;
        System.out.println("Reset list, expiry, selection, request, outcomes and no replay OK");
    }
}
