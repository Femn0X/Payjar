package example;

public class Calculator {
    public long value;
    public Calculator(long value) { this.value = value; }
    public static long add(long a, long b) { return Math.addExact(a, b); }
    public static long[] values() { return new long[]{1, 2, 3}; }
    public static String echo(String text) { return text; }
    public long increment(long amount) { return value = Math.addExact(value, amount); }
    public static void fail() { throw new IllegalStateException("fixture error"); }
}
