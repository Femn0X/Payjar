package example;

public class Calculator {
    public long value;
    public Calculator(long value) { this.value = value; }
    public static long add(long a, long b) { return Math.addExact(a, b); }
    public static long[] values() { return new long[]{1, 2, 3}; }
    public static String echo(String text) { return text; }
    public long increment(long amount) { return value = Math.addExact(value, amount); }
    public static String payjarAnswer() throws Exception {
        String executable = System.getenv("PAYJAR_EXECUTABLE");
        if (executable == null || executable.isEmpty())
            throw new IllegalStateException("PAYJAR_EXECUTABLE is not configured");
        Process process = new ProcessBuilder(executable, "run", "--bin", "helper")
            .redirectError(ProcessBuilder.Redirect.INHERIT).start();
        try {
            process.getOutputStream().close();
            String output = new String(process.getInputStream().readAllBytes(), java.nio.charset.StandardCharsets.UTF_8);
            if (process.waitFor() != 0) throw new IllegalStateException("Payjar helper failed");
            return output.strip();
        } finally {
            if (process.isAlive()) process.destroyForcibly();
        }
    }
    public static void fail() { throw new IllegalStateException("fixture error"); }
}
