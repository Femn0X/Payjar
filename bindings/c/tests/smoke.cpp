#include "payjar.hpp"
#include <cassert>
int main() {
    auto result = payjar::run_statements("println(40 + 2);");
    assert(result.ok() && result.out == "42\n");
    assert(payjar::run_statements("sqrt(-1);").kind == PJ_RUNTIME);
    auto workspace = payjar::run_workspace("main.pj",
        R"({"main.pj":"import Demo; public class main(@self) { println(answer()); }","Demo/init.pj":"package Demo; func answer() -> Int { return 73; }"})");
    assert(workspace.ok() && workspace.out == "73\n");
}
