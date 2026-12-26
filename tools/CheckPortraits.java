package box.mobile;
import java.net.URL;
import java.io.IOException;
import org.json.JSONObject;
import java.util.*;

public class CheckPortraits {
    static class Fake implements Portraits.Source<String>{
        JSONObject me=new JSONObject();
        List<String> fetched=new ArrayList<>();
        int calls;
        public JSONObject profile()throws IOException{
            calls++;
            if(me==null)throw new Portraits.Failure("denied");
            return me;
        }
        public String image(URL url)throws IOException{
            String path=url.getPath();
            fetched.add(path);
            if(path.equals("/expired"))throw new IOException();
            return path;
        }
    }
    public static void main(String[] args)throws Exception{
        Fake a=new Fake(),b=new Fake();
        String one="first@example.org",two="second@example.org";
        a.me.put("email",one).put("picture","https://lh3.googleusercontent.com/first");
        b.me.put("user",new JSONObject().put("email",two).put("picture","https://chatgpt.com/expired")
            .put("avatar",new JSONObject().put("url","https://cdn.auth0.com/second")));
        JSONObject claims=new JSONObject().put("image","https://chatgpt.com/cached");
        assert Portraits.resolve(one,claims,null,a).equals("/first");
        assert Portraits.resolve(two,null,null,b).equals("/second");
        assert a.calls==1 && b.calls==1 && b.fetched.equals(Arrays.asList("/expired","/second"));
        assert Portraits.resolve(two,claims,null,a).equals("/cached");
        assert a.fetched.equals(Arrays.asList("/first","/cached"));
        b.me=null;
        assert Portraits.resolve(two,null,"https://lh3.googleusercontent.com/fallback",b).equals("/fallback");
        try{Portraits.resolve(two,null,null,b);throw new AssertionError();}
        catch(Portraits.Failure fail){assert fail.getMessage().equals("denied");}
        b.me=new JSONObject();
        try{Portraits.resolve(two,null,null,b);throw new AssertionError();}
        catch(Portraits.Failure fail){assert fail.getMessage().contains("未提供");}
        for(String url:new String[]{"https://chatgpt.com.example.org/bad","http://chatgpt.com/x","https://127.0.0.1/x","https://foo@chatgpt.com/x"}){
            assert !Portraits.safe(new URL(url));
        }
        System.out.println("Account separation / profile first / nested fields / fallback / mismatch / missing / safe URLs OK");
    }
}
