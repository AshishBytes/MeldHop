package dev.nexrelay.sender;
import java.io.*;
import java.net.*;
import java.nio.file.*;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.Arrays;

public class DownloadTest {
    static int mode;
    static final byte[] content = new byte[150123];
    static class Response extends HttpURLConnection {
        Response(URL url) { super(url); }
        int offset() { return getRequestProperty("Range")==null || mode==1 ? 0 : 65536; }
        public void disconnect() {}
        public boolean usingProxy() {return false;}
        public void connect() {}
        public int getResponseCode(){return offset()==0?200:206;}
        public String getHeaderField(String name){
            if ("ETag".equals(name)) return mode==2?"\"changed\"":"\"v1\"";
            if ("Content-Range".equals(name)) return mode==3?"bytes 0-7/8":"bytes 65536-150122/150123";
            return null;
        }
        public long getContentLengthLong(){return content.length-offset();}
        public InputStream getInputStream(){return new ByteArrayInputStream(content,offset(),content.length-offset());}
    }
    @org.junit.Test
    public void runChecks() throws Exception {
        main(new String[0]);
    }

    public static void main(String[] args) throws Exception {
        new java.util.Random(4).nextBytes(content);
        File dir=Files.createTempDirectory("meldhop-http").toFile();
        URL url=new URL(null,"https://example.invalid/file",new URLStreamHandler(){
            protected URLConnection openConnection(URL u){return new Response(u);}
        });
        AtomicBoolean pause=new AtomicBoolean();
        ManagedDownload.run(url,dir,false,pause,(n,t)->pause.set(true));
        pause.set(false);
        ManagedDownload.Prefix p = ManagedDownload.verified(url,dir);
        File incoming = new File(dir,"incoming");
        File received = new File(dir,"received");
        Files.copy(new File(dir,"content.part").toPath(), incoming.toPath());
        for (String bad : new String[]{"", "W/"+p.validator, "\"a\r\nx\""}) {
            try { ManagedDownload.adopt(url,received,incoming,p.length,p.total,bad,p.sha256); throw new AssertionError(); }
            catch (IOException expected) { if (received.exists()) throw new AssertionError(); }
        }
        try { ManagedDownload.adopt(url,received,incoming,p.length,p.total,p.validator,"bad"); throw new AssertionError(); }
        catch (IOException expected) { if (received.exists()) throw new AssertionError(); }
        ManagedDownload.adopt(url,received,incoming,p.length,p.total,p.validator,p.sha256);
        try { ManagedDownload.verified(new URL("https://example.invalid/other"), received); throw new AssertionError(); }
        catch (IOException expected) { /* URL binding */ }
        ManagedDownload.run(url,received,false,pause,(n,t)->{});
        if(!Arrays.equals(content,Files.readAllBytes(new File(received,"download").toPath()))) throw new AssertionError();
        Files.delete(new File(received,"download").toPath());
        Files.delete(received.toPath());
        for (mode=1;mode<=3;mode++) {
            try { ManagedDownload.run(url,dir,false,pause,(n,t)->{}); throw new AssertionError("invalid response accepted"); }
            catch (IOException expected) { if(new File(dir,"content.part").length()!=65536) throw new AssertionError(); }
        }
        mode=0;
        ManagedDownload.run(url,dir,false,pause,(n,t)->{});
        File result=new File(dir,"download");
        if(!Arrays.equals(content,Files.readAllBytes(result.toPath()))) throw new AssertionError();
        Files.delete(result.toPath());
        Files.delete(dir.toPath());
        System.out.println("Passed: pause, ignored Range, changed ETag, malformed Content-Range, resume and byte equality");
    }
}
