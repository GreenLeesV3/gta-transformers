#include "fault_trace.h"
#include <cstdio>
#include <cstdarg>
#include <cwchar>

namespace {
struct NativeCall {
    std::uint64_t sequence, hash, args[3];
    unsigned count, complete;
};
struct Trace {
    NativeCall calls[32];
    std::uint64_t sequence;
    bool waiting;
};
thread_local Trace trace{};
wchar_t fault_path[MAX_PATH] = L"GtaTransformersFault.log";
volatile LONG reported = 0;

void append(char* output, size_t capacity, size_t& used, const char* format, ...) {
    if (used >= capacity - 1) return;
    va_list args;
    va_start(args, format);
    const int count = vsnprintf(output + used, capacity - used, format, args);
    va_end(args);
    if (count > 0) used += (static_cast<size_t>(count) < capacity - used)
        ? static_cast<size_t>(count) : capacity - used - 1;
}
void exception_stack(CONTEXT context, char* output, size_t capacity, size_t& used) {
    // Unwind from the exception context, not the logger's stack. Malformed
    // unwind state must not obscure the original exception.
    __try {
        for (unsigned i = 0; i < 32 && context.Rip && context.Rsp; ++i) {
            append(output, capacity, used, "stack[%u]=0x%016llx\r\n", i, context.Rip);
            const DWORD64 previous = context.Rsp;
            DWORD64 base = 0;
            auto entry = RtlLookupFunctionEntry(context.Rip, &base, nullptr);
            if (entry) {
                void* data = nullptr;
                DWORD64 frame = 0;
                RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, context.Rip, entry, &context, &data, &frame, nullptr);
            } else {
                context.Rip = *reinterpret_cast<const DWORD64*>(context.Rsp);
                context.Rsp += sizeof(DWORD64);
            }
            if (context.Rsp <= previous || context.Rsp - previous > 1024 * 1024) break;
        }
    } __except (EXCEPTION_EXECUTE_HANDLER) {}
}
}

void tf_fault_path(const wchar_t* path) {
    wcsncpy_s(fault_path, path, _TRUNCATE);
}
std::uint64_t tf_native_begin(std::uint64_t hash, const std::uint64_t* args, unsigned count) {
    const auto sequence = ++trace.sequence;
    auto& call = trace.calls[(sequence - 1) % 32];
    call = {};
    call.sequence = sequence;
    call.hash = hash;
    call.count = count;
    for (unsigned i = 0; i < count && i < 3; ++i) call.args[i] = args[i];
    return sequence;
}
void tf_native_end(std::uint64_t sequence) {
    auto& call = trace.calls[(sequence - 1) % 32];
    if (call.sequence == sequence) call.complete = 1;
}
void tf_native_wait(bool waiting) { trace.waiting = waiting; }
LONG tf_fault_filter(EXCEPTION_POINTERS* exception) {
    if (!exception || InterlockedCompareExchange(&reported, 1, 0)) return EXCEPTION_CONTINUE_SEARCH;
    char output[12288]{};
    size_t used = 0;
    const auto base = reinterpret_cast<std::uintptr_t>(GetModuleHandleW(nullptr));
    SYSTEMTIME now{};
    GetSystemTime(&now);
    append(output, sizeof(output), used,
        "GTA Transformers fault UTC %04u-%02u-%02u %02u:%02u:%02u pid=%lu tid=%lu\r\n"
        "code=0x%08lx rip=0x%016llx image_base=0x%016llx waiting=%u\r\n",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond,
        GetCurrentProcessId(), GetCurrentThreadId(), exception->ExceptionRecord->ExceptionCode,
        exception->ContextRecord->Rip, static_cast<unsigned long long>(base), trace.waiting ? 1u : 0u);
    const auto first = trace.sequence > 32 ? trace.sequence - 31 : 1;
    for (auto i = first; i <= trace.sequence; ++i) {
        const auto& c = trace.calls[(i - 1) % 32];
        append(output, sizeof(output), used,
            "native seq=%llu hash=0x%016llx argc=%u completed=%u args=%016llx,%016llx,%016llx\r\n",
            c.sequence, c.hash, c.count, c.complete, c.args[0], c.args[1], c.args[2]);
    }
    exception_stack(*exception->ContextRecord, output, sizeof(output), used);
    const HANDLE file = CreateFileW(fault_path, GENERIC_WRITE, FILE_SHARE_READ, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file != INVALID_HANDLE_VALUE) {
        DWORD written = 0;
        WriteFile(file, output, static_cast<DWORD>(used), &written, nullptr);
        CloseHandle(file);
    }
    // Diagnostics only. ScriptHook retains its exception handling policy.
    return EXCEPTION_CONTINUE_SEARCH;
}
