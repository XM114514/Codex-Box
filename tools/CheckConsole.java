package box.mobile;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.util.*;
import javax.net.ssl.*;

/** Uses a disposable loopback TLS fixture, never a real service or pairing. */
public final class CheckConsole {
    public static void main(String[] args)throws Exception{
        if(args.length==2){
            var host=InetAddress.getByName("127.0.0.1");
            var pin=HexFormat.of().parseHex(args[1]);
            var endpoint=new BootLink.Endpoint(host,pin,"a".repeat(64));
            try(var raw=new Socket();var tls=ConsoleTransport.start(raw,endpoint,Integer.parseInt(args[0]))){
                var input=tls.getInputStream();
                var out=tls.getOutputStream();
                byte[] version="RFB 003.008\n".getBytes(StandardCharsets.US_ASCII);
                if(!Arrays.equals(input.readNBytes(12),version))throw new IOException("version");
                out.write(version); out.flush();
                if(!Arrays.equals(input.readNBytes(2),new byte[]{1,2}))throw new IOException("authentication");
                out.write(2);out.flush();
                if(!Arrays.equals(input.readNBytes(16),new byte[16]))throw new IOException("challenge");
                out.write(42);out.flush();
            }
            return;
        }
        KeyStore store=KeyStore.getInstance("PKCS12");
        char[] password="fixture-only".toCharArray();
        try(var input=new FileInputStream(args[0])){store.load(input,password);}
        var manager=KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm());
        manager.init(store,password);
        SSLContext ctx=SSLContext.getInstance("TLS");
        ctx.init(manager.getKeyManagers(),null,null);
        var pin=MessageDigest.getInstance("SHA-256").digest(store.getCertificate("fixture").getEncoded());
        var host=InetAddress.getLoopbackAddress();
        String token="a".repeat(64);
        try(var listener=(SSLServerSocket)ctx.getServerSocketFactory().createServerSocket(0,1,host)){
            listener.setSoTimeout(8000);
            for(boolean valid:new boolean[]{true,false}){
                var testPin=pin.clone();
                if(!valid)testPin[0]^=1;
                var end=new BootLink.Endpoint(host,testPin,token);
                var result=java.util.concurrent.CompletableFuture.supplyAsync(()->{
                    try(var server=(SSLSocket)listener.accept()){
                        server.setSoTimeout(5000);
                        var nonce=new byte[32];new SecureRandom().nextBytes(nonce);
                        server.startHandshake();
                        var challenge=new ByteArrayOutputStream();
                        challenge.write("CodexBox/console/v2".getBytes(StandardCharsets.US_ASCII));
                        challenge.write(pin);challenge.write(nonce);
                        server.getOutputStream().write(nonce);
                        byte[] answer=server.getInputStream().readNBytes(32);
                        if(!Arrays.equals(answer,BootLink.mac(BootLink.key(token,2),challenge.toByteArray())))return false;
                        server.getOutputStream().write("RFB 003.008\n".getBytes(StandardCharsets.US_ASCII));
                        return true;
                    }catch(IOException err){return false;}catch(Exception e){throw new RuntimeException(e);}
                });
                try(Socket raw=new Socket();SSLSocket tls=ConsoleTransport.start(raw,end,listener.getLocalPort())){
                    assert valid;
                    assert new String(tls.getInputStream().readNBytes(12),StandardCharsets.US_ASCII).equals("RFB 003.008\n");
                }catch(SSLHandshakeException mismatch){assert !valid;}
                assert valid==result.get();
            }
        }
        System.out.println("Console transport: Android pin, host challenge, frame handoff and wrong-certificate rejection OK");
    }
}
