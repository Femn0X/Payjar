#ifndef PAYJAR_HPP
#define PAYJAR_HPP

#include "payjar.h"
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>

namespace payjar {
struct Result {
    int32_t kind, exit_code;
    std::string out, err, message;
    bool ok() const noexcept { return kind == PJ_OK; }
};

inline std::string copy(pj_bytes value) {
    return value.len ? std::string(reinterpret_cast<const char*>(value.data), value.len)
                     : std::string{};
}

// One engine per call; never move thread-affine engine handles between threads.
inline Result execute(std::string_view source, bool statements,
                      const std::string_view* workspace = nullptr) {
    if (pj_abi_version() != 1) throw std::runtime_error("unsupported Payjar ABI");
    std::unique_ptr<pj_engine, decltype(&pj_engine_free)> engine(pj_engine_new(), pj_engine_free);
    if (!engine) throw std::runtime_error("cannot allocate Payjar engine");
    const auto* data = reinterpret_cast<const uint8_t*>(source.data());
    pj_result* raw = workspace
        ? pj_run_workspace(engine.get(), data, source.size(),
            reinterpret_cast<const uint8_t*>(workspace->data()), workspace->size())
        : pj_run(engine.get(), data, source.size(), statements ? 1 : 0);
    std::unique_ptr<pj_result, decltype(&pj_result_free)> result(raw, pj_result_free);
    if (!result) throw std::runtime_error("Payjar returned no result");
    return {pj_result_kind(result.get()), pj_result_exit_code(result.get()),
        copy(pj_result_stdout(result.get())), copy(pj_result_stderr(result.get())),
        copy(pj_result_message(result.get()))};
}
inline Result run(std::string_view source) { return execute(source, false); }
inline Result run_statements(std::string_view source) { return execute(source, true); }
inline Result run_workspace(std::string_view entry, std::string_view files_json) {
    return execute(entry, false, &files_json);
}
}
#endif
