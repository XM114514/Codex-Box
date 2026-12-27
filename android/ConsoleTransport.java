package box.mobile;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.security.cert.*;
import javax.net.ssl.*;

/** Explicit socket ownership lets the caller cancel during handshake. */
final class ConsoleTransport {
    static SSLSocket start(Socket raw,BootLink.Endpoint endpoint,int port)throws Exception{
        raw.connect(new InetSocketAddress(endpoint.host,port),5000);
        raw.setTcpNoDelay(true);raw.setSoTimeout(12000);
        SSLContext ctx=SSLContext.getInstance("TLS");
        ctx.init(null,new TrustManager[]{new X509TrustManager(){
            public X509Certificate[] getAcceptedIssuers(){return new X509Certificate[0];}
            public void checkClientTrusted(X509Certificate[] c,String a)throws CertificateException{throw new CertificateException();}
            public void checkServerTrusted(X509Certificate[] chain,String auth)throws CertificateException{
                try{
                    if(chain!=null&&chain.length==1&&MessageDigest.isEqual(endpoint.pin,
                        MessageDigest.getInstance("SHA-256").digest(chain[0].getEncoded())))return;
                }catch(GeneralSecurityException ignored){}
                throw new CertificateException("Unpaired host");
            }
        }},null);
        SSLSocket tls=(SSLSocket)ctx.getSocketFactory().createSocket(raw,"console.invalid",port,true);
        tls.setSoTimeout(12000);
        tls.startHandshake();
        DataInputStream input=new DataInputStream(tls.getInputStream());
        OutputStream output=tls.getOutputStream();
        byte[] challenge=new byte[32];input.readFully(challenge);
        ByteArrayOutputStream proof=new ByteArrayOutputStream();
        proof.write("CodexBox/console/v2".getBytes(StandardCharsets.US_ASCII));
        proof.write(endpoint.pin);proof.write(challenge);
        output.write(BootLink.mac(BootLink.key(endpoint.owner,2),proof.toByteArray()));output.flush();
        return tls;
    }
}
