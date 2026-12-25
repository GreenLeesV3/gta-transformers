// A stand-in for ScriptHookV.dll with a very small GTA in it, to run the finished plugin outside the game.
// Built twice by Test-Plugin.ps1: with STAGE_DLL as ScriptHookV.dll, without it as the program that plays the scene.
#define NOMINMAX
#include <Windows.h>
#include <timeapi.h>
#pragma comment(lib, "winmm.lib")
#include <algorithm>
#include <atomic>
#include <cmath>
#include <thread>
#include <vector>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <set>
#include <string>
#include <tuple>
typedef void (*KeyboardHandler)(DWORD, WORD, BYTE, BOOL, BOOL, BOOL, BOOL);
typedef std::uint64_t UINT64_;
#ifdef STAGE_DLL
#include "hashes.h"
struct Thing { float at[3]; bool visible, solid, frozen; bool car = false; float speed[3] = { 0, 0, 0 }; float turn[4] = { 0, 0, 0, 1 }; int health = 200; };
static std::set<int> copies;
// How often an arrest still has to be shaken off, and whether the police were told to leave it.
static int cuffs; static bool prevented;
static int seat;
static std::map<int, Thing> things{ { 7, { { 195.f, -934.f, 31.7f }, true, true, false } } };
static void* game; static void* fiber; static void (*body)(); static KeyboardHandler keys;
static std::uint64_t hash_, args[40], out[4]; static unsigned count_; static int next = 100;
static int bullets, sheets, lost; static bool camera, told; static unsigned long long moves; static unsigned pad; static float heading;
static void CALLBACK entry(void*) { body(); SwitchToFiber(game); }
#define EXPORT __declspec(dllexport)
EXPORT void scriptRegister(HMODULE, void (*main)()) { body = main; }
EXPORT void scriptUnregister(HMODULE) {}
EXPORT void scriptWait(DWORD) { SwitchToFiber(game); }
EXPORT int worldGetAllVehicles(int* out, int) { int n = 0; for (auto& [id, t] : things) if (t.car) out[n++] = id; return n; }
static int others(int* out) { int n = 0; for (auto& [id, t] : things) if (id < 70 && !t.car) out[n++] = id; return n; }
// 70 to 99 are loose things.
EXPORT int worldGetAllObjects(int* out, int size) { int n = 0; for (auto& [id, t] : things) if ((id >= 70 && !t.car) && n < size) out[n++] = id; return n; }
EXPORT int worldGetAllPeds(int* out, int) { return others(out); }
EXPORT void keyboardHandlerRegister(KeyboardHandler k) { keys = k; }
EXPORT void keyboardHandlerUnregister(KeyboardHandler) {}
// What GTA's scripts share. The phone: whether it is up, which of its buttons is pressed now, the lit line, and how many lines its list has.
static std::uint64_t shared[1 << 18];
static int phone_up, phone_press, phone_lit, phone_rows, phone_words; static bool phone_row;
EXPORT UINT64* getGlobalPtr(int k) { return k >= 0 && k < 1 << 18 ? &shared[k] : nullptr; }
EXPORT void nativeInit(UINT64 h) { hash_ = h; count_ = 0; }
EXPORT void nativePush64(UINT64 v) { args[count_++] = v; }
static float fl(int k) { float v; memcpy(&v, &args[k], 4); return v; }
static void put(int k, float v) { out[k] = 0; memcpy(&out[k], &v, 4); }
EXPORT PUINT64 nativeCall() {
    memset(out, 0, sizeof out);
    const int e = static_cast<int>(args[0]);
    switch (hash_) {
    case PLAYER_PED_ID: out[0] = 7; break;
    case DOES_ENTITY_EXIST: out[0] = things.count(e); break;
    case IS_SCREEN_FADED_IN: case IS_PLAYER_CONTROL_ON: case IS_MODEL_VALID: case HAS_MODEL_LOADED: case GET_ENTITY_CAN_BE_DAMAGED: out[0] = 1; break;
    case IS_USING_KEYBOARD_AND_MOUSE: out[0] = !pad; break;
    // Pad buttons 201 and up as bits; bit 31 means there is a pad, bit 30 pushes the stick forward.
    case IS_DISABLED_CONTROL_PRESSED: out[0] = args[1] > 200 && args[1] < 230 && pad >> (args[1] - 201) & 1; break;
    case GET_DISABLED_CONTROL_NORMAL: put(0, args[1] == 196 && pad >> 30 & 1 ? -1.f : 0.f); break;
    case GET_ENTITY_HEADING: put(0, heading); break;
    case GET_NUMBER_OF_THREADS_RUNNING_THE_SCRIPT_WITH_THIS_HASH: out[0] = phone_up; break;
    case HAS_SCALEFORM_MOVIE_LOADED: case IS_SCALEFORM_MOVIE_METHOD_RETURN_VALUE_READY: out[0] = 1; break;
    case BEGIN_SCALEFORM_MOVIE_METHOD: out[0] = 1; phone_words = 0; phone_row = !strcmp(reinterpret_cast<const char*>(args[1]), "SET_DATA_SLOT"); break;
    case SCALEFORM_MOVIE_METHOD_ADD_PARAM_INT: if (phone_row && !phone_words++ && args[0] == 13) ++phone_rows; break;
    case GET_SCALEFORM_MOVIE_METHOD_RETURN_VALUE_INT: out[0] = phone_lit; break;
    case IS_CONTROL_JUST_PRESSED: out[0] = phone_press && args[1] == static_cast<UINT64>(phone_press); break;
    case TASK_STAND_STILL: told = true; break;
    case CLEAR_PED_TASKS_IMMEDIATELY: told = false; seat = 0; break;
    case CREATE_VEHICLE: things[++next] = { { fl(1), fl(2), fl(3) }, true, true, false, true }; out[0] = next; break;
    case DELETE_VEHICLE: things.erase(*reinterpret_cast<int*>(args[0])); break;
    case SET_PED_INTO_VEHICLE: seat = static_cast<int>(args[1]); things.at(7).visible = true; break;
    case IS_PED_IN_VEHICLE: out[0] = seat && seat == static_cast<int>(args[1]); break;
    case SET_ENTITY_QUATERNION: for (int k = 0; k < 4; ++k) things.at(e).turn[k] = fl(k + 1); break;
    case GET_ENTITY_QUATERNION: for (int k = 0; k < 4; ++k) *reinterpret_cast<float*>(args[k + 1]) = things.at(e).turn[k]; break;
    // Loose things (70 to 99) never move by themselves here, whatever is done to them: the worst case. People do.
    case GET_PLAYER_RADIO_STATION_INDEX: out[0] = 255; break;
    case GET_TIME_SINCE_PLAYER_HIT_PED: case GET_TIME_SINCE_PLAYER_HIT_VEHICLE: out[0] = ~0ull; break;
    case IS_PED_HUMAN: out[0] = 1; break;
    // As in GTA: whoever gets in is seen.
    case IS_PLAYER_BEING_ARRESTED: out[0] = args[1] && cuffs > 0; break;
    case RESET_PLAYER_ARREST_STATE: if (cuffs) --cuffs; break;
    case PREVENT_ARREST_STATE_THIS_FRAME: prevented = true; break;
    case SET_ENTITY_VELOCITY: for (int k = 0; k < 3; ++k) things.at(e).speed[k] = fl(k + 1); break;
    case APPLY_FORCE_TO_ENTITY: if (e == 50) for (int k = 0; k < 3; ++k) things.at(e).speed[k] += fl(k + 2); break;
    case GET_ENTITY_VELOCITY: for (int k = 0; k < 3; ++k) put(k, things.at(e).speed[k]); break;
    case GET_ENTITY_HEALTH: out[0] = things.at(e).health; break;
    case SET_ENTITY_HEALTH: things.at(e).health = static_cast<int>(args[1]); break;
    case GET_PED_MAX_HEALTH: out[0] = 200; break;
    case GET_VEHICLE_BODY_HEALTH: case GET_VEHICLE_ENGINE_HEALTH: put(0, 1000.f); break;
    case IS_ENTITY_A_PED: out[0] = things.count(e) && e < 70 && !things.at(e).car; break;
    case IS_ENTITY_A_VEHICLE: out[0] = things.count(e) && things.at(e).car; break;
    case IS_ENTITY_DEAD: out[0] = things.count(e) && things.at(e).health < 100; break;
    case GET_MODEL_DIMENSIONS: for (int k = 0; k < 2; ++k) { auto* p = reinterpret_cast<float*>(args[k + 1]); const float s = k ? 1.f : -1.f; p[0] = s; p[2] = 2.4f * s; p[4] = 0.7f * s; } break;
    case HAS_STREAMED_TEXTURE_DICT_LOADED: out[0] = 1; break;
    case DRAW_TEXTURED_POLY: ++sheets; break;
    case ADD_OWNED_EXPLOSION: ++bullets; break;
    case HAS_WEAPON_ASSET_LOADED: out[0] = 1; break;
    case SHOOT_SINGLE_BULLET_BETWEEN_COORDS: ++bullets; break;
    case GET_SCRIPT_TASK_STATUS: out[0] = told ? 1 : 7; break;
    case IS_ENTITY_VISIBLE: out[0] = things.at(e).visible; break;
    case DOES_ENTITY_HAVE_PHYSICS: out[0] = 1; break;
    case GET_ENTITY_HEIGHT_ABOVE_GROUND: put(0, things.at(e).at[2] - 13.9f); break;
    case GET_ENTITY_COORDS: for (int k = 0; k < 3; ++k) put(k, things.at(e).at[k]); break;
    case CREATE_OBJECT_NO_OFFSET: things[++next] = { { fl(1), fl(2), fl(3) }, true, true, false }; if (args[6]) copies.insert(next); out[0] = next; break;
    case DELETE_OBJECT: things.erase(*reinterpret_cast<int*>(args[0])); break;
    case SET_ENTITY_COORDS_NO_OFFSET: for (int k = 0; k < 3; ++k) things.at(e).at[k] = fl(k + 1); ++moves;
        // A leap clears the place, as GTA seems to.
        if (args[6]) for (auto it = things.begin(); it != things.end();) { auto& t = it->second; const bool close = std::hypot(t.at[0] - fl(1), t.at[1] - fl(2), t.at[2] - fl(3)) < 4; if (close && it->first != 7 && it->first < 100) { ++lost; it = things.erase(it); } else ++it; }
        break;
    case SET_ENTITY_VISIBLE: things.at(e).visible = args[1] != 0; break;
    case SET_ENTITY_COLLISION: things.at(e).solid = args[1] != 0; break;
    case FREEZE_ENTITY_POSITION: things.at(e).frozen = args[1] != 0; break;
    case CREATE_CAM: out[0] = 55; break;
    case RENDER_SCRIPT_CAMS: camera = args[0] != 0; break;
    case GET_SHAPE_TEST_RESULT: out[0] = 2; break;
    case ADD_TEXT_COMPONENT_SUBSTRING_PLAYER_NAME: printf("  on screen: %s\n", reinterpret_cast<const char*>(args[0])); break;
    }
    return reinterpret_cast<PUINT64>(out);
}
extern "C" EXPORT void stage_frame() {
    if (!game) { game = ConvertThreadToFiber(nullptr); fiber = CreateFiber(256 * 1024, entry, nullptr); }
    // The simplest car: it goes where it looks, faster with the gas, slower without.
    static LARGE_INTEGER f, last; LARGE_INTEGER now;
    if (!f.QuadPart) { QueryPerformanceFrequency(&f); QueryPerformanceCounter(&last); }
    QueryPerformanceCounter(&now);
    const float dt = std::min(0.1f, float(now.QuadPart - last.QuadPart) / f.QuadPart); last = now;
    if (seat && things.count(seat)) {
        Thing& c = things.at(seat);
        const float x = -2 * c.turn[3] * c.turn[2], y = 1 - 2 * c.turn[2] * c.turn[2];
        float v = c.speed[0] * x + c.speed[1] * y;
        v = std::max(0.f, v + ((pad >> 7 & 1) ? 6.f : -3.f) * dt);
        // The runway is flat: a helicopter lets itself down to it.
        c.speed[0] = v * x; c.speed[1] = v * y; c.speed[2] = (pad >> 29 & 1) && c.at[2] > 14.6f ? -8.f : 0;
        for (int k = 0; k < 3; ++k) { c.at[k] += c.speed[k] * dt; things.at(7).at[k] = c.at[k]; }
    }
    if (things.count(50)) {
        Thing& t = things.at(50); const float floor = things.at(7).at[2] - 0.5f;
        t.speed[2] -= 9.8f * dt;
        for (int k = 0; k < 3; ++k) t.at[k] += t.speed[k] * dt;
        if (t.at[2] < floor) { t.at[2] = floor; t.speed[0] = t.speed[1] = t.speed[2] = 0; }
    }
    SwitchToFiber(fiber);
}
/// 0: no car. 1: it waits unseen. 2: he drives it, and nobody is seen at the wheel.
extern "C" EXPORT int stage_car() {
    for (auto& [id, t] : things) if (t.car && id > 100) return seat == id && t.visible && !t.frozen && t.solid && !things.at(7).visible ? 2 : !t.visible && t.frozen && !t.solid && !seat ? 1 : 3;
    return 0;
}
extern "C" EXPORT void stage_key(DWORD k) { keys(k, 0, 0, 0, 0, 0, 0); keys(k, 0, 0, 0, 0, 1, 1); }
extern "C" EXPORT void stage_look(int* shown, int* all, int* player, float* at) {
    *shown = *all = 0;
    for (auto& [id, t] : things) if (id > 100 && !t.car && !copies.count(id)) { ++*all; *shown += t.visible; }
    auto& p = things.at(7);
    *player = p.visible && p.solid && !p.frozen && !camera && !told;
    memcpy(at, p.at, 12);
}
/// 5: effect triangles drawn. 6: how many vanished. 7: a car stands `ahead`. 8: how fast it goes (cm/s). 9: how far he is from it (cm).
/// 0: someone stands `ahead` of the player. 1: their health. 2: bullets fired. 3: the player is hit for `ahead`. 4: his health.
extern "C" EXPORT int stage_fight(int what, int ahead) {
    auto& p = things.at(7);
    if (what == 0) { Thing t = p; t.at[1] += ahead; t.visible = t.solid = true; t.frozen = false; t.health = 200; things[50] = t; }
    if (what == 3) p.health -= ahead;
    if (what == 5) return sheets;
    if (what == 6) return lost;
    if (what == 7) { Thing t = p; t.at[1] += ahead; t.at[2] -= 0.3f; t.visible = t.solid = t.car = true; t.frozen = false; t.health = 1000; things[60] = t; }
    if (what == 8) return int(100 * std::hypot(things.at(60).speed[0], things.at(60).speed[1]));
    if (what == 9) return int(100 * std::hypot(things.at(60).at[0] - p.at[0], things.at(60).at[1] - p.at[1]));
    // 10: a loose thing stands `ahead`. 11: how high above his feet someone (50), the car (60) or it (70) is, in cm, 12: how fast it goes, 13: whether his hands have it.
    if (what == 10) { Thing t = p; t.at[1] += ahead; t.visible = t.solid = true; t.frozen = false; things[70] = t; }
    if (what == 11) return int(100 * (things.at(ahead).at[2] - p.at[2] + 1));
    if (what == 12) return !things.count(ahead) ? 0 : int(100 * std::hypot(things.at(ahead).speed[0], things.at(ahead).speed[1], things.at(ahead).speed[2]));
    if (what == 13) return things.count(ahead) && things.at(ahead).frozen && !things.at(ahead).solid;
    // How far off the farthest thing is that he could have thrown (cm).
    if (what == 15) { float d = 0; for (auto& [id, t] : things) if ((id == 70 || copies.count(id)) && !t.car) d = std::max(d, std::hypot(t.at[0] - p.at[0], t.at[1] - p.at[1])); return int(100 * d); }
    if (what == 16) { cuffs = ahead; prevented = false; return 0; }
    if (what == 17) return prevented && !cuffs;
    if (what == 14) { things.erase(ahead); return 0; }
    return what == 1 ? things.at(50).health : what == 2 ? bullets : p.health;
}
// 0: the phone is taken out, as the scripts of GTA 1.0.1158.16 leave it. 1: the ninth place is chosen, how many lines the app has then is 2.
// 3: line `which` is lit and the button pressed; 4: the button is let go, 5: whether the phone was put away; that ends it.
extern "C" EXPORT int stage_phone(int what, int which) {
    // A number fills half its slot; GTA has this in the other half.
    constexpr std::uint64_t junk = 593ull << 32;
    const auto put = [](int at, const char* t) { strcpy_s(reinterpret_cast<char*>(shared + at), 32, t); };
    if (what == 0) {
        for (const auto [id, label, script, hash] : { std::tuple{ 0, "CELL_0", "appContacts", 0u }, std::tuple{ 1, "CELL_1", "appTextMessage", 0u } }) {
            put(9510 + 15 * id, label); put(9515 + 15 * id, script);
            unsigned n = hash; for (const char* c = script; *c; ++c) { n += static_cast<unsigned char>(tolower(*c)); n += n << 10; n ^= n >> 6; } n += n << 3; n ^= n >> 11; n += n << 15;
            shared[9519 + 15 * id] = junk | n;
        }
        put(21655, "Phone_SoundSet_Michael");
        shared[9509] = shared[10065] = shared[10103] = junk | 37; shared[10141] = junk | 1; shared[21646] = junk | 4; shared[21647] = junk | 3; shared[21667] = junk | 6; shared[9502] = junk | 1 << 14;
        for (int k = 0; k < 8; ++k) shared[10104 + k] = junk | 1;
        shared[10112] = junk; phone_up = 1; phone_rows = 0;
    }
    if (what == 1) { shared[21669] = shared[10074]; shared[21667] = junk | 7; shared[9502] |= 1 << 23; }
    if (what == 2) return static_cast<int>(shared[9502]) == 1 << 14 ? phone_rows : -1;
    if (what == 3) { phone_lit = which; phone_press = 176; }
    if (what == 4) phone_press = 0;
    if (what == 5) { phone_up = 0; return static_cast<int>(shared[21667]) == 3; }
    return 0;
}
extern "C" EXPORT void stage_pad(unsigned b) { pad = b; }
extern "C" EXPORT void stage_place(float x, float y, float z, float h) { auto& p = things.at(7); p.at[0] = x; p.at[1] = y; p.at[2] = z; heading = h; }
/// How far the shown parts have moved since the last call, all together.
extern "C" EXPORT float stage_moved() {
    static std::map<int, std::vector<float>> before;
    float sum = 0;
    for (auto& [id, t] : things) {
        if (id <= 100 || !t.visible) continue;
        auto& b = before[id];
        if (b.size() == 3) for (int k = 0; k < 3; ++k) sum += std::fabs(b[k] - t.at[k]);
        b.assign(t.at, t.at + 3);
    }
    return sum;
}
#else
int main(int argc, char** argv) {
    setvbuf(stdout, nullptr, _IONBF, 0);
    if (argc < 3) return 2;
    const bool leave_open = !strcmp(argv[2], "open");
    const HMODULE hook = LoadLibraryA("ScriptHookV.dll"), mod = LoadLibraryA(argv[1]);
    if (!hook || !mod) { printf("FAIL load %lu\n", GetLastError()); return 1; }
    auto frame = reinterpret_cast<void (*)()>(GetProcAddress(hook, "stage_frame"));
    auto key = reinterpret_cast<void (*)(DWORD)>(GetProcAddress(hook, "stage_key"));
    auto look = reinterpret_cast<void (*)(int*, int*, int*, float*)>(GetProcAddress(hook, "stage_look"));
    int shown, all, player, bad = 0; float at[3];
    const auto run = [&](int frames) { for (int k = 0; k < frames; ++k) { frame(); Sleep(8); } look(&shown, &all, &player, at); };
    const auto check = [&](const char* what, bool good) { bad += !good; printf("%s %s: %d of %d parts shown, player %s at %.1f %.1f %.1f\n", good ? "ok  " : "FAIL", what, shown, all, player ? "normal" : "hidden", at[0], at[1], at[2]); };
    if (!strcmp(argv[2], "ride")) {
        auto pad = reinterpret_cast<void (*)(unsigned)>(GetProcAddress(hook, "stage_pad"));
        auto place = reinterpret_cast<void (*)(float, float, float, float)>(GetProcAddress(hook, "stage_place"));
        auto moved = reinterpret_cast<float (*)()>(GetProcAddress(hook, "stage_moved"));
        auto car = reinterpret_cast<int (*)()>(GetProcAddress(hook, "stage_car"));
        // GTA keeps every core busy: so many threads do it here.
        static std::atomic<bool> busy{ true };
        const int load = argc > 3 ? atoi(argv[3]) : 0;
        std::vector<std::thread> threads;
        // Somewhere else, only to look at: walls make him uneven too.
        const bool elsewhere = argc > 7;
        // A helicopter nobody steers hangs still, and should: his standing still counts until it has taken over.
        const bool hovers = argc > 3 && !strcmp(argv[argc - 1], "Blackout");
        if (elsewhere) place(float(atof(argv[4])), float(atof(argv[5])), float(atof(argv[6])), float(atof(argv[7]))); else place(-1336.f, -3044.f, 14.9f, 240.f);
        run(30);
        key(VK_F9);
        for (int k = 0; k < 90 && (run(20), player); ++k) {}
        check("he is there", !player && shown > 80);
        for (int k = 0; k < load; ++k) threads.emplace_back([] { volatile double v = 1; while (busy) v = v * 1.0000001; });
        timeBeginPeriod(1);
        const unsigned on = 1u << 31, gas = 1u << 7, forward = 1u << 30, change = 1u << 3;
        LARGE_INTEGER f, a, b, before; QueryPerformanceFrequency(&f); QueryPerformanceCounter(&before);
        // What is held for how many frames; `watched` is the change of form and what follows it.
        struct Step { const char* name; unsigned hold; int frames; bool watched; } steps[] = {
            { "stands", on, 60, false }, { "robot to car, standing", on, 150, true }, { "drives", on | gas, 240, false },
            { "car to robot, at speed", on | gas, 150, true }, { "runs", on | forward, 90, false }, { "robot to car, running", on | forward, 150, true },
            { "drives on", on | gas, 200, false }, { "car to robot, at speed", on | gas, 150, true }, { "stands again", on, 60, false } };
        for (const Step& s : steps) {
            int still = 0, longest = 0, jumps = 0, begins = -1; const int parts = (look(&shown, &all, &player, at), shown); float last = 0, x[3]; memcpy(x, at, 12);
            for (int k = 0; k < s.frames; ++k) {
                QueryPerformanceCounter(&a);
                const float dt = float(a.QuadPart - before.QuadPart) / f.QuadPart; before = a;
                pad(s.hold | (s.watched && k < 6 ? change : 0));
                frame();
                look(&shown, &all, &player, at);
                if (begins < 0 && shown != parts) begins = k;
                still = moved() < 1e-3f && !(hovers && car() == 2) ? still + 1 : 0;
                longest = std::max(longest, still);
                look(&shown, &all, &player, at);
                const float d = std::hypot(at[0] - x[0], at[1] - x[1]) / dt; memcpy(x, at, 12);
                // More than 2.5 m/s from one frame to the next.
                if (k > 1 && std::fabs(d - last) > 2.5f) ++jumps;
                last = d;
                do { QueryPerformanceCounter(&b); if ((b.QuadPart - a.QuadPart) * 1000. / f.QuadPart < 14.) Sleep(1); } while ((b.QuadPart - a.QuadPart) * 1000. / f.QuadPart < 16.6);
            }
            char what[120]; sprintf_s(what, "%s: longest standstill %d frames, %d uneven frames, ends at %.0f m/s", s.name, longest, jumps, last);
            check(what, elsewhere || (s.watched ? longest <= 4 : jumps <= 3));
            // Which form he should have now, and that he is only one of the two.
            const int is = car(), should = strstr(s.name, "to car") || strstr(s.name, "drives") ? 2 : 1;
            const bool one = is == 0 || (is == should && (is == 2 ? shown == 0 : shown > 80));
            sprintf_s(what, "%s: GTA's car %s; the change began %d frames after the key", s.name, is == 0 ? "is not used" : is == 2 ? "is driven" : is == 1 ? "waits unseen" : "is half there", begins);
            check(what, one && (!s.watched || (begins >= 0 && begins <= 8)));
        }
        key(VK_F9);
        busy = false;
        for (auto& t : threads) t.join();
        run(200);
        check("he is gone", player && !all);
        printf("stage: %d failures\n", bad);
        return bad;
    }
    if (!strcmp(argv[2], "air")) {
        // Over the runway: up as the jet or the helicopter, the robot in mid-air, the jet again before he is down, and another one in his place.
        const bool hovers = argc > 3 && !strcmp(argv[3], "Blackout");
        auto pad = reinterpret_cast<void (*)(unsigned)>(GetProcAddress(hook, "stage_pad"));
        auto place = reinterpret_cast<void (*)(float, float, float, float)>(GetProcAddress(hook, "stage_place"));
        auto car = reinterpret_cast<int (*)()>(GetProcAddress(hook, "stage_car"));
        const unsigned on = 1u << 31, gas = 1u << 7, change = 1u << 3;
        char what[120];
        place(-1510.f, -2944.f, 14.9f, 240.f); // Far enough back: the runway ends some 620 m on.
        run(30);
        key(VK_F9);
        for (int k = 0; k < 90 && (run(20), player); ++k) {}
        pad(on); run(60);
        const float ground = at[2]; const int whole = shown;
        check("he is there", !player && shown > 80);
        const auto press = [&](int frames) { pad(on | change); run(8); pad(on); run(frames); };
        press(150);
        float from[2]{ at[0], at[1] };
        pad(on | gas); run(120);
        sprintf_s(what, "GTA's plane %s, %.0f m up, %.0f m further on", car() == 2 ? "is flown" : "IS NOT FLOWN", at[2] - ground, std::hypot(at[0] - from[0], at[1] - from[1]));
        check(what, car() == 2 && !shown && at[2] - ground > 12 && std::hypot(at[0] - from[0], at[1] - from[1]) > (hovers ? 5 : 40));
        press(130);
        check("the robot in the air", car() == 1 && shown > 80);
        press(150);
        check("the jet again", car() == 2 && !shown);
        press(400);
        sprintf_s(what, "the robot has come down, %.1f m from the runway", at[2] - ground);
        check(what, car() == 1 && shown > 80 && std::fabs(at[2] - ground) < 1.5f);
        press(150);
        check("the jet a third time", car() == 2 && !shown);
        if (hovers) {
            pad(on | 1u << 29); run(240); pad(on);
            const float low = at[2] - ground;
            press(20);
            // He gets up from there: never in the ground, never thrown into the air.
            float least = 99, most = -99; for (int k = 0; k < 150; ++k) { run(1); least = std::min(least, at[2] - ground); most = std::max(most, at[2] - ground); }
            sprintf_s(what, "it has landed (%.1f m up), and the robot gets up from there: between %.1f and %.1f m", low, least, most);
            check(what, low < 2.5f && car() == 1 && shown > 80 && least > -0.7f && std::fabs(at[2] - ground) < 1.5f);
        }
        key(VK_F10);
        for (int k = 0; k < 200 && (run(10), player || !shown); ++k) {}
        run(60);
        sprintf_s(what, "another one in his place, %d parts instead of %d", shown, whole);
        check(what, !player && shown > 80 && shown != whole && std::fabs(at[2] - ground) < 1.5f);
        key(VK_F9);
        run(30);
        check("he is gone", player && !all && std::fabs(at[2] - ground) < 1.5f);
        printf("stage: %d failures\n", bad);
        return bad;
    }
    if (!strcmp(argv[2], "phone")) {
        // Chosen on the phone: one, then another in his place, then nobody.
        auto phone = reinterpret_cast<int (*)(int, int)>(GetProcAddress(hook, "stage_phone"));
        run(30);
        char what[120]; int before = 0;
        for (const int line : { 2, 0, 3 }) {
            phone(0, 0); run(5); phone(1, 0); run(40);
            sprintf_s(what, "the app is open, %d lines", phone(2, 0));
            check(what, phone(2, 0) == (before ? 4 : 3) && player == !before);
            phone(3, line); run(1); phone(4, 0); run(5);
            check("the phone is put away", phone(5, 0));
            for (int k = 0; k < 250 && (run(20), line == 3 ? !player : player || !shown); ++k) {}
            run(60);
            sprintf_s(what, "line %d", line);
            check(what, line == 3 ? player && !all : !player && shown > 80 && shown != before);
            before = shown;
        }
        printf("stage: %d failures\n", bad);
        return bad;
    }
    if (!strcmp(argv[2], "fight")) {
        auto pad = reinterpret_cast<void (*)(unsigned)>(GetProcAddress(hook, "stage_pad"));
        auto fight = reinterpret_cast<int (*)(int, int)>(GetProcAddress(hook, "stage_fight"));
        const unsigned on = 1u << 31, strike = 1u << 2, blast = 1u << 5, gun = 1u << 7;
        run(30);
        key(VK_F9);
        for (int k = 0; k < 90 && (run(20), player); ++k) {}
        pad(on);
        run(60);
        check("he is there", !player && shown > 80);
        for (const unsigned b : { gun, blast }) {
            const int before = fight(2, 0);
            pad(on | b); run(120); pad(on); run(60);
            char what[120]; sprintf_s(what, "his %s went off %d times, %d effect triangles so far", b == gun ? "gun" : "plasma", fight(2, 0) - before, fight(5, 0));
            check(what, fight(2, 0) > before && fight(5, 0) > 1000 && shown > 80);
        }
        fight(0, 4);
        for (int k = 0; k < 6 && fight(1, 0) >= 100; ++k) { pad(on | strike); run(20); pad(on); run(20); }
        run(60);
        check("someone in front of him is struck down", fight(1, 0) < 100);
        // He walks at a car, which GTA here does not move by itself.
        fight(7, 12);
        pad(on | 1u << 30); int nearest = 1 << 30, over = 0; for (int k = 0; k < 260; ++k) { run(1); if (fight(11, 60) < -30) ++over; else nearest = std::min(nearest, fight(9, 0)); } pad(on); run(20);
        char what[160]; sprintf_s(what, "a car in his way: he comes to %.1f m from its middle and is %d frames over its roof, it goes %.1f m/s, %d vanished", nearest / 100., over, fight(8, 0) / 100., fight(6, 0));
        // The car here stays where it is. He stops at it, or a tall one runs over its roof; he is never in it.
        check(what, nearest > 200 && nearest < 700 && fight(8, 0) > 20 && fight(6, 0) == 0);
        // He picks up what stands before him, and throws it.
        fight(14, 60); fight(14, 50);
        const unsigned grab = 1u << 1;
        for (const int id : { 70, 60, 50 }) {
            fight(id == 70 ? 10 : id == 60 ? 7 : 0, 3); run(40);
            pad(on | grab); run(12); pad(on); run(200);
            const int up = id == 70 ? 610 : fight(11, id), held = fight(13, id), drawn = fight(12, id);
            const char* name = id == 70 ? "a thing" : id == 60 ? "a car" : "a person";
            sprintf_s(what, "he picks up %s: %.1f m above his feet, %s, %.1f m/s", name, up / 100., held ? "in his hands" : "free", drawn / 100.);
            check(what, id == 60 ? held && up > 400 : up > 250);
            pad(on | grab); run(12); pad(on);
            // A thing that will not move has been exchanged for a copy, which has another number.
            int fastest = 0, off = 0; for (int k = 0; k < 120; ++k) { run(1); if (id != 70) fastest = std::max(fastest, fight(12, id)); off = std::max(off, fight(15, 0)); }
            sprintf_s(what, "he throws %s: %.0f m/s, %s, a loose thing is %.0f m off", name, fastest / 100., id != 70 && fight(13, id) ? "STILL HELD" : "free", off / 100.);
            check(what, id == 70 ? off > 1500 : fastest > 2000 && !fight(13, id));
            fight(14, id); run(60);
        }
        fight(16, 2); run(90);
        check("the police try to arrest him and he stays the robot", fight(17, 0) && shown > 80);
        fight(3, 30); run(60);
        check("a bullet", fight(4, 0) > 5000 && shown > 80);
        fight(3, 900); run(200);
        check("a tank's shell", fight(4, 0) > 5000 && shown > 80);
        // A hail of bullets (after a heavy hit the original spares him for a second): in the end the player is back, with his own health.
        for (int k = 0; k < 600 && !player; ++k) { fight(3, 60); run(3); if (player) break; }
        run(20);
        check("destroyed, the player is back", player && !all && fight(4, 0) == 200);
        printf("stage: %d failures\n", bad);
        return bad;
    }
    run(30);
    check("before", player && !all);
    for (int round = 0; round < 2; ++round) {
        key(VK_F9);
        for (int k = 0; k < 60 && (run(20), player); ++k) {}
        run(60);
        check("he is there", !player && shown > 80 && at[2] > 29 && at[2] < 33);
        if (leave_open) break;
        key(VK_F9);
        run(10);
        check("he is gone", player && !all && at[2] > 29 && at[2] < 33);
    }
    printf("stage: %d failures\n", bad);
    return bad;
}
#endif
