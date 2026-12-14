package dev.nexrelay.sender;

import java.io.*;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.concurrent.atomic.AtomicBoolean;

/** User-initiated HTTPS only. Never trusts an offset advertised by a handoff. */
public final class ManagedDownload {
    private ManagedDownload() {}
    public interface Progress { void update(long done, long total); }
    private static final long MAX = 64L << 30;

    private static byte[] hash(File file) throws IOException {
        try (InputStream in = new FileInputStream(file)) {
            MessageDigest digest = MessageDigest.getInstance("SHA-256");
            byte[] buffer = new byte[65536];
            int n;
            while ((n = in.read(buffer)) != -1) digest.update(buffer,0,n);
            return digest.digest();
        } catch (NoSuchAlgorithmException e) { throw new IOException(e); }
    }

    public static void run(URL url, File dir, boolean restart, AtomicBoolean pause, Progress progress) throws IOException {
        if (!"https".equals(url.getProtocol()) || url.getUserInfo() != null) throw new IOException("HTTPS link required");
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("Cannot create download folder");
        File partial = new File(dir,"content.part"), state = new File(dir,"validator");
        File result = new File(dir,"download");
        if (result.exists()) { progress.update(result.length(),result.length()); return; }
        long offset = restart ? 0 : partial.length();
        String validator = "";
        long total = -1;
        if (offset > 0) {
            if (!state.isFile()) throw new IOException("No checkpoint. Restart to download again.");
            try (DataInputStream in = new DataInputStream(new FileInputStream(state))) {
                String source = in.readUTF();
                validator = in.readUTF();
                total = in.readLong();
                byte[] digest = new byte[32];
                in.readFully(digest);
                if (!url.toExternalForm().equals(source) || validator.isEmpty() || offset >= total ||
                        total > MAX || !MessageDigest.isEqual(digest,hash(partial)))
                    throw new IOException("Checkpoint changed. Restart to download again.");
            }
        }
        HttpURLConnection http = (HttpURLConnection) url.openConnection();
        http.setConnectTimeout(10000);
        http.setReadTimeout(15000);
        http.setInstanceFollowRedirects(false);
        http.setRequestProperty("Accept-Encoding","identity");
        if (offset > 0) {
            http.setRequestProperty("Range","bytes=" + offset + "-");
            http.setRequestProperty("If-Range",validator);
        }
        try {
            int code = http.getResponseCode();
            long length = http.getContentLengthLong();
            String etag = http.getHeaderField("ETag");
            String encoding = http.getContentEncoding();
            if (encoding != null && !"identity".equalsIgnoreCase(encoding)) throw new IOException("Encoded response");
            if (offset > 0) {
                String expected = "bytes " + offset + "-" + (total-1) + "/" + total;
                if (code != 206 || !validator.equals(etag) || length != total-offset ||
                        !expected.equals(http.getHeaderField("Content-Range")))
                    throw new IOException("Resource changed or Range ignored. Restart for a clean copy.");
            } else {
                if (code != 200 || length < 0 || length > MAX) throw new IOException("Direct HTTPS file with known length required");
                total = length;
                validator = etag != null && etag.matches("\"[^\"]+\"") ? etag : "";
            }
            if (dir.getUsableSpace() < length) throw new IOException("Not enough storage");
            long done = offset;
            try (InputStream in = http.getInputStream(); FileOutputStream out = new FileOutputStream(partial, offset>0)) {
                byte[] buffer = new byte[65536];
                while (done < total && !pause.get()) {
                    int n = in.read(buffer,0,(int)Math.min(total-done,buffer.length));
                    if (n < 0) throw new EOFException("Interrupted download");
                    out.write(buffer,0,n);
                    done += n;
                    progress.update(done,total);
                }
                out.getFD().sync();
                if (done==total && in.read()!=-1) throw new IOException("Unexpected extra bytes");
            } finally {
                if (partial.exists() && partial.length()<total) {
                    try (DataOutputStream out = new DataOutputStream(new FileOutputStream(state))) {
                        out.writeUTF(url.toExternalForm());
                        out.writeUTF(validator);
                        out.writeLong(total);
                        out.write(hash(partial));
                    }
                }
            }
            if (done==total) {
                if (result.exists() || !partial.renameTo(result)) throw new IOException("Cannot publish file");
                state.delete();
            }
        } finally { http.disconnect(); }
    }
}
