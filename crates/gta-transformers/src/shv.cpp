// The glue to ScriptHookV. Taken over from the author's own gta-skate-bridge (see THIRD-PARTY-NOTICES.md).
#include "main.h"
#include <cstdint>
#include <cwchar>
#include "fault_trace.h"

extern "C" void tf_script_main();
extern "C" void tf_key(std::uint32_t key);
static void keyboard(DWORD key, WORD, BYTE, BOOL, BOOL, BOOL wasDown, BOOL up) {
    if (!up && !wasDown) tf_key(key);
}
static void guarded() {
    __try { tf_script_main(); }
    __except (tf_fault_filter(GetExceptionInformation())) {}
}
extern "C" void shv_register(HMODULE module) {
    wchar_t path[MAX_PATH]{};
    if (GetModuleFileNameW(module, path, MAX_PATH) < MAX_PATH) {
        auto slash = wcsrchr(path, L'\\');
        if (slash && static_cast<size_t>(slash - path) + 50 < MAX_PATH) {
            swprintf_s(slash + 1, MAX_PATH - (slash + 1 - path), L"GtaTransformers\\fault.log");
            tf_fault_path(path);
        }
    }
    scriptRegister(module, guarded);
    keyboardHandlerRegister(keyboard);
}
extern "C" void shv_unregister(HMODULE module) {
    keyboardHandlerUnregister(keyboard);
    scriptUnregister(module);
}
extern "C" void shv_wait() {
    tf_native_wait(true);
    scriptWait(0);
    tf_native_wait(false);
}
extern "C" const std::uint64_t* shv_call(std::uint64_t hash, const std::uint64_t* args, unsigned count) {
    const auto sequence = tf_native_begin(hash, args, count);
    nativeInit(hash);
    for (unsigned i = 0; i < count; ++i) nativePush64(args[i]);
    const auto result = nativeCall();
    tf_native_end(sequence);
    return result;
}
// Everyone (1), every vehicle (2) or every object (3) that GTA has in its world now.
extern "C" int shv_all(int what, int* out, int size) {
    return what == 1 ? worldGetAllPeds(out, size) : what == 2 ? worldGetAllVehicles(out, size) : worldGetAllObjects(out, size);
}
// One of the numbers GTA's scripts share, or nothing. Asked for by name, so that a ScriptHookV without it costs the telephone's app and not the mod.
extern "C" std::uint64_t* shv_global(int index) {
    static const auto get = reinterpret_cast<std::uint64_t* (*)(int)>(GetProcAddress(GetModuleHandleW(L"ScriptHookV.dll"), "?getGlobalPtr@@YAPEA_KH@Z"));
    return get ? get(index) : nullptr;
}
// The worker threads run this module's code, so it may never be unloaded.
extern "C" int shv_pin() {
    HMODULE module = nullptr;
    return GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
        reinterpret_cast<LPCWSTR>(&shv_pin), &module);
}
