package payjar

import "testing"

func TestRun(t *testing.T) {
    r, err := RunStatements("println(40 + 2);")
    if err != nil || !r.OK() || r.Stdout != "42\n" {
        t.Fatalf("execution: %+v %v", r, err)
    }
    r, err = RunStatements("sqrt(-1);")
    if err != nil || r.Kind != 3 {
        t.Fatalf("runtime error: %+v %v", r, err)
    }
    r, err = RunWorkspace("main.pj", `{"main.pj":"import Demo; public class main(@self) { println(answer()); }","Demo/init.pj":"package Demo; func answer() -> Int { return 73; }"}`)
    if err != nil || !r.OK() || r.Stdout != "73\n" {
        t.Fatalf("workspace: %+v %v", r, err)
    }
}
