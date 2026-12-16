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

    static boolean strong(String etag) {
        if (etag == null || etag.length() < 3 || etag.length() > 512 ||
                etag.charAt(0) != '"' || etag.charAt(etag.length()-1) != '"') return false;
        for (int i=1; i<etag.length()-1; i++) {
            char c = etag.charAt(i);
            if (c < 33 || c > 126 || c == '"') return false;
        }
        return true;
    }

    static final class Prefix {
        final String validator, sha256;
        final long length, total;
        Prefix(String validator, byte[] hash, long length, long total) {
            this.validator = validator;
            this.length = length;
            this.total = total;
            StringBuilder out = new StringBuilder();
            for (byte b : hash) out.append(String.format("%02x", b & 255));
            this.sha256 = out.toString();
        }
    }

    static Prefix verified(URL url, File dir) throws IOException {
        File part = new File(dir, "content.part");
        try (DataInputStream in = new DataInputStream(new FileInputStream(new File(dir,"validator")))) {
            String source = in.readUTF();
            String etag = in.readUTF();
            long total = in.readLong();
            byte[] digest = new byte[32];
            in.readFully(digest);
            if (!url.toExternalForm().equals(source) || !strong(etag) || part.length() <= 0
                    || part.length() >= total || total > MAX || !MessageDigest.isEqual(digest,hash(part)))
                throw new IOException("Checkpoint changed. Restart to download again.");
            return new Prefix(etag, digest, part.length(), total);
        }
    }

    static void adopt(URL url, File dir, File staged, long bytes, long total,
                      String etag, String expectedHash) throws IOException {
        if (!"https".equals(url.getProtocol()) || url.getUserInfo()!=null || url.getHost().isEmpty()
                || url.getRef()!=null || !strong(etag) || bytes<=0 || bytes>=total || total>MAX
                || staged.length()!=bytes) throw new IOException("Invalid download checkpoint");
        byte[] digest = hash(staged);
        if (!new Prefix(etag,digest,bytes,total).sha256.equals(expectedHash))
            throw new IOException("Partial digest mismatch");
        if (!dir.mkdirs()) throw new IOException("Download folder already exists");
        File state = new File(dir,"validator");
        try {
            try (DataOutputStream out = new DataOutputStream(new FileOutputStream(state))) {
                out.writeUTF(url.toExternalForm());
                out.writeUTF(etag);
                out.writeLong(total);
                out.write(digest);
            }
            if (!staged.renameTo(new File(dir,"content.part"))) throw new IOException("Cannot install checkpoint");
        } catch (IOException e) {
            state.delete();
            dir.delete();
            throw e;
        }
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
            Prefix prefix = verified(url,dir);
            validator = prefix.validator;
            total = prefix.total;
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
                validator = strong(etag) ? etag : "";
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
