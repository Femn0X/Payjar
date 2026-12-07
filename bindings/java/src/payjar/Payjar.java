package payjar;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Objects;

/** Restricted native Payjar SDK. Each call creates an independent engine. */
public final class Payjar {
    static {
        String path = System.getProperty("payjar.jni.library");
        if (path == null) System.loadLibrary("payjar_jni");
        else System.load(path);
    }

    private Payjar() {}
    public record Result(int kind, int exitCode, String stdout, String stderr, String message) {
        public boolean ok() { return kind == 0; }
    }

    private static native byte[][] execute(byte[] source, boolean statements, byte[] workspace);

    private static Result runInternal(String source, boolean statements, String workspace) {
        byte[][] data = execute(Objects.requireNonNull(source).getBytes(StandardCharsets.UTF_8),
            statements, workspace == null ? null : workspace.getBytes(StandardCharsets.UTF_8));
        if (data == null || data.length != 4 || data[0].length != 8)
            throw new IllegalStateException("invalid Payjar JNI result");
        ByteBuffer status = ByteBuffer.wrap(data[0]);
        return new Result(status.getInt(), status.getInt(),
            new String(data[1], StandardCharsets.UTF_8),
            new String(data[2], StandardCharsets.UTF_8),
            new String(data[3], StandardCharsets.UTF_8));
    }

    public static Result run(String source) { return runInternal(source, false, null); }
    public static Result runStatements(String source) { return runInternal(source, true, null); }
    public static Result runWorkspace(String entry, String filesJson) {
        return runInternal(entry, false, Objects.requireNonNull(filesJson));
    }
}
