import payjar.Payjar;

public class Smoke {
    public static void main(String[] args) {
        var result = Payjar.runStatements("println(40 + 2);");
        if (!result.ok() || !result.stdout().equals("42\n"))
            throw new AssertionError(result);
        var failure = Payjar.runStatements("sqrt(-1);");
        if (failure.kind() != 3) throw new AssertionError(failure);
        var workspace = Payjar.runWorkspace("main.pj",
            "{\"main.pj\":\"import Demo; public class main(@self) { println(answer()); }\","
            + "\"Demo/init.pj\":\"package Demo; func answer() -> Int { return 73; }\"}");
        if (!workspace.ok() || !workspace.stdout().equals("73\n"))
            throw new AssertionError(workspace);
        var unicode = Payjar.runStatements("println(\"Grüße 🌍\");");
        if (!unicode.ok() || !unicode.stdout().equals("Grüße 🌍\n"))
            throw new AssertionError(unicode);
    }
}
