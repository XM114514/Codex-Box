package box.mobile;
import java.nio.file.*;
import java.time.Instant;
import java.io.IOException;

public class CheckRadar {
    public static void main(String[] args)throws Exception{
        String template="<astro-island props=\"{&quot;initialHomeSummary&quot;:[0,{&quot;subjects&quot;:[1,[[0,{&quot;id&quot;:[0,&quot;codex&quot;],&quot;resets&quot;:[0,{&quot;executedAt&quot;:[1,[]],&quot;upcoming&quot;:[0,null]}]}]]]}]}\">";
        Radar none=Radar.parse(template,System.currentTimeMillis());
        assert !none.announced&&none.count==0;
        try{Radar.parse(template.replace("codex","other"),0);throw new AssertionError();}
        catch(IOException expected){}
        String timing="{\"plannedTiming\":[0,{\"effectiveWindow\":[0,{\"latestAt\":[0,\"2030-03-12T10:25:00.000Z\"]}]}]}";
        Radar forecast=Radar.parse(template.replace("null",timing.replace("\"","&quot;")),0);
        assert forecast.announced&&forecast.deadline==Instant.parse("2030-03-12T10:25:00Z").toEpochMilli();
        if(args.length>0){
            Radar real=Radar.parse(Files.readString(Path.of(args[0])),System.currentTimeMillis());
            assert real.latest>0;
            System.out.println("Live page · last 30 days "+real.count+" · upcoming "+real.announced+" · cutoff "+Instant.ofEpochMilli(real.deadline));
        }
        System.out.println("Forecast and no-announcement cases OK");
    }
}
