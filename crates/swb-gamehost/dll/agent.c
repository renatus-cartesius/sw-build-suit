/*
 * swb-gamehost agent: loaded into the Stormworks dedicated server (server64.exe) in place of
 * steam_api64.dll. The ten Steam functions the server imports are forwarded to the original
 * DLL (renamed steam_api64_real.dll, see steam_api64.def); this file only adds an agent thread.
 *
 * The agent answers line-based commands on 127.0.0.1:$SWB_GAMEHOST_PORT (default 18800):
 *   ping                 -> pong
 *   info                 -> image base, image size and PE timestamp of server64.exe
 *   read <rva> <len>     -> <len> bytes at image base + <rva> (both hex), as hex
 *   mode realtime|free|lockstep
 *                        -> realtime: the game's own pacing (16 ms a tick);
 *                           free: no sleeping, ticks as fast as the CPU allows;
 *                           lockstep: the main loop waits at the gate for `step`
 *   step <n>             -> in lockstep, runs n ticks and replies after they completed
 *   ticks                -> ticks counted at the gate since the agent started
 *   focus <x> <y> <z>    -> stream the world around this point as if a player stood there
 *   focus stats          -> calls of the streaming function, calls with focus applied
 *   focus off            -> stop (tiles then unload as the game decides)
 *   lua <code>           -> runs <code> as a Lua chunk inside the harness addon during its next
 *                           onTick (the addon calls server.getAddonIndex() there); in lockstep
 *                           mode this runs one tick. Replies "ok <first result>" or
 *                           "error <message>" (newlines become spaces)
 *   tick <code>          -> like lua, followed by " |" and the watched slot values after the tick
 *   watch [<addr>:f|b ...] -> sets the logic slots that tick samples
 *   comps <vehicle id>   -> the vehicle's bodies, components (voxel position, class) and logic
 *                           slots (kind and address)
 *   vehicles             -> id:bodies for every vehicle record
 *   peek <addr> <len>    -> <len> bytes at absolute address <addr> (hex), read safely
 *   bp <rva> [max]       -> development aid, lockstep only: a hardware execute breakpoint on
 *                           the main thread at image base + <rva> (hex); steps up to <max>
 *                           ticks (default 64) until it fires and replies with
 *                           rcx rdx r8 r9 rsp rip at that moment, or "error not hit"
 * Every reply is one line. The agent contains no game code; it only inspects the process.
 *
 * Tick gate: the server's main loop ends every tick with
 *     now = ms_timer(); if (now - deadline < 16) Sleep(deadline - now + 16); deadline += 16;
 * The agent redirects that ms_timer() call through a trampoline into gate(), which runs once per
 * tick on the main thread after the tick's work, and flips the `jae` that skips the Sleep into a
 * `jmp` for the free and lockstep modes. Both sites are found by byte pattern (PACING_SIG).
 *
 * Virtual player (focus): the server streams tiles, and activates vehicles and objects, only near
 * peers with a non-zero peer id, a character pointer (+0x190) and a network session (+0x218), at
 * their position (+0x40/+0x48/+0x50 doubles). The dedicated server's own peer 0 fails the id,
 * character and session checks. The agent redirects the calls to the tile streaming function
 * (STREAM_SIG) and to the vehicle and object activation update (ACTIVATE_SIG) through wrappers
 * that, for the duration of those calls only, give peer 0 a temporary id, dummy character and
 * session pointers and the focus position, then restore every field. The dummy session's outgoing
 * event queue (tile reveals) is reset after each call; its few small events are leaked, a few
 * dozen bytes per newly loaded tile.
 */
#include <winsock2.h>
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static FILE *g_log;
static unsigned char *g_base;
static DWORD g_size, g_stamp;

static void logf_(const char *fmt, ...)
{
    if (!g_log) return;
    va_list ap;
    va_start(ap, fmt);
    vfprintf(g_log, fmt, ap);
    va_end(ap);
    fputc('\n', g_log);
    fflush(g_log);
}

static void image_info(void)
{
    g_base = (unsigned char *)GetModuleHandleA(NULL);
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)g_base;
    IMAGE_NT_HEADERS64 *nt = (IMAGE_NT_HEADERS64 *)(g_base + dos->e_lfanew);
    g_size = nt->OptionalHeader.SizeOfImage;
    g_stamp = nt->FileHeader.TimeDateStamp;
}

/* Pacing code at the end of the main loop's tick (server v1.15.33):
 *   e8 ?? ?? ?? ??     call ms_timer
 *   8b f8 8b c8        mov edi, eax; mov ecx, eax
 *   41 2b ce           sub ecx, r14d
 *   83 f9 10           cmp ecx, 16
 *   73 0e              jae skip_sleep
 *   41 8b ce 2b c8 83 c1 10 ff 15   ... call [Sleep]                                     */
static const short PACING_SIG[] = {0xe8, -1, -1, -1, -1, 0x8b, 0xf8, 0x8b, 0xc8, 0x41, 0x2b, 0xce, 0x83, 0xf9,
                                   0x10, 0x73, 0x0e, 0x41, 0x8b, 0xce, 0x2b, 0xc8, 0x83, 0xc1, 0x10, 0xff, 0x15};
#define PACING_JAE 15

enum { MODE_REALTIME, MODE_FREE, MODE_LOCKSTEP };
static volatile LONG g_mode = MODE_REALTIME;
static LONG64 g_ticks; /* guarded by g_lock */
static LONG64 g_target; /* lockstep: the main loop holds once g_ticks reaches this */
static unsigned char *g_jae;
static CRITICAL_SECTION g_lock;
static CONDITION_VARIABLE g_cv_budget, g_cv_done;

static unsigned char *alloc_near(unsigned char *target);
static void patch(void *at, const void *bytes, size_t n);
static void apply_clock(void);
static unsigned char *find_pattern(const short *sig, size_t n);
static void patch(void *at, const void *bytes, size_t n);

/* Entry of the tile streaming function (server v1.15.33, rva 4e6820). */
static const short STREAM_SIG[] = {0x48, 0x8b, 0xc4, 0x4c, 0x89, 0x48, 0x20, 0x48, 0x89, 0x50, 0x10,
                                   0x48, 0x89, 0x48, 0x08, 0x55, 0x53, 0x56, 0x57, 0x41, 0x54, 0x41,
                                   0x55, 0x41, 0x56, 0x41, 0x57, 0x48, 0x8d, 0xa8, 0x38, 0xff};
/* Peer record fields and the peer ring of the streaming function's third argument. */
#define PEER_RING 0x1c0 /* array, then u32 capacity +8, head +0xc, count +0x10 */
#define PEER_ID 0x178
#define PEER_CHARACTER 0x190
#define PEER_SESSION 0x218
#define PEER_POS 0x40
#define SESSION_QUEUE 0x18 /* array, then u32 capacity +8, head +0xc, count +0x10 */
#define SESSION_QUEUE_CAP 65536

typedef unsigned long long u64;
typedef u64 (*stream_fn)(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64);
static stream_fn g_stream;
static volatile LONG g_focus_on;
static double g_focus[3];
static volatile LONG64 g_stream_calls, g_stream_focused;
static unsigned char *g_last_peer0, *g_last_peers;
static unsigned char g_dummy_character[0x400], g_dummy_session[0x400];

/* Entry of the vehicle and object activation update (server v1.15.33, rva 533650). It and its
 * helpers treat a position as "near a player" by the same peer checks as the tile streaming. */
static const short ACTIVATE_SIG[] = {0x48, 0x89, 0x5c, 0x24, 0x20, 0x4c, 0x89, 0x44, 0x24, 0x18, 0x48, 0x89, 0x54, 0x24,
                                     0x10, 0x48, 0x89, 0x4c, 0x24, 0x08, 0x55, 0x56, 0x57, 0x41, 0x54, 0x41, 0x55, 0x41,
                                     0x56, 0x41, 0x57, 0x48, 0x8d, 0x6c, 0x24, 0xa0, 0x48, 0x81, 0xec, 0x60};
typedef void (*activate_fn)(u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64,
                            u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64, u64);
static activate_fn g_activate;

static unsigned char *find_peer0(unsigned char *peers)
{
    if (!peers) return NULL;
    unsigned char **arr = *(unsigned char ***)(peers + PEER_RING);
    unsigned cap = *(unsigned *)(peers + PEER_RING + 8), head = *(unsigned *)(peers + PEER_RING + 0xc),
             count = *(unsigned *)(peers + PEER_RING + 0x10);
    for (unsigned i = 0; arr && cap && i < count; i++) {
        unsigned char *rec = arr[(head + i) % cap];
        if (rec && *(short *)(rec + PEER_ID) == 0) return rec;
    }
    return NULL;
}

/* Peer 0 disguised as a player at the focus, for the duration of the wrapped calls (main thread
 * only; nested calls share one disguise). */
static int g_disguise_depth;
static unsigned char *g_disguised;
static short g_saved_id;
static u64 g_saved_character, g_saved_session;
static double g_saved_pos[3];

static void disguise_begin(unsigned char *peers)
{
    if (g_disguise_depth++ > 0) return;
    unsigned char *peer = g_focus_on ? find_peer0(peers) : NULL;
    g_disguised = peer;
    if (!peer) return;
    InterlockedIncrement64(&g_stream_focused);
    g_last_peer0 = peer;
    g_saved_id = *(short *)(peer + PEER_ID);
    g_saved_character = *(u64 *)(peer + PEER_CHARACTER);
    g_saved_session = *(u64 *)(peer + PEER_SESSION);
    memcpy(g_saved_pos, peer + PEER_POS, sizeof g_saved_pos);
    *(short *)(peer + PEER_ID) = 0x7ffe;
    *(u64 *)(peer + PEER_CHARACTER) = (u64)g_dummy_character;
    *(u64 *)(peer + PEER_SESSION) = (u64)g_dummy_session;
    memcpy(peer + PEER_POS, g_focus, sizeof g_focus);
}

static void disguise_end(void)
{
    if (--g_disguise_depth > 0) return;
    unsigned char *peer = g_disguised;
    g_disguised = NULL;
    if (!peer) return;
    *(short *)(peer + PEER_ID) = g_saved_id;
    *(u64 *)(peer + PEER_CHARACTER) = g_saved_character;
    *(u64 *)(peer + PEER_SESSION) = g_saved_session;
    memcpy(peer + PEER_POS, g_saved_pos, sizeof g_saved_pos);
    *(unsigned *)(g_dummy_session + SESSION_QUEUE + 0xc) = 0;
    *(unsigned *)(g_dummy_session + SESSION_QUEUE + 0x10) = 0;
}

static u64 stream_wrapper(u64 a1, u64 a2, u64 a3, u64 a4, u64 a5, u64 a6, u64 a7, u64 a8, u64 a9, u64 a10, u64 a11,
                          u64 a12, u64 a13)
{
    InterlockedIncrement64(&g_stream_calls);
    g_last_peers = (unsigned char *)a3;
    disguise_begin((unsigned char *)a3);
    u64 r = g_stream(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13);
    disguise_end();
    return r;
}

static void activate_wrapper(u64 a1, u64 a2, u64 a3, u64 a4, u64 a5, u64 a6, u64 a7, u64 a8, u64 a9, u64 a10,
                             u64 a11, u64 a12, u64 a13, u64 a14, u64 a15, u64 a16, u64 a17, u64 a18, u64 a19, u64 a20,
                             u64 a21, u64 a22, u64 a23, u64 a24, u64 a25, u64 a26, u64 a27, u64 a28, u64 a29, u64 a30,
                             u64 a31, u64 a32)
{
    disguise_begin(g_last_peers);
    g_activate(a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16, a17, a18, a19, a20, a21, a22,
               a23, a24, a25, a26, a27, a28, a29, a30, a31, a32);
    disguise_end();
}

/* Redirects every direct call (E8 rel32) to fn through a trampoline near the image to wrapper. */
static int redirect_calls(unsigned char *fn, void *wrapper)
{
    unsigned char *t = alloc_near(g_base);
    if (!t) return 0;
    unsigned char code[12] = {0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0}; /* mov rax, wrapper; jmp rax */
    memcpy(code + 2, &wrapper, 8);
    memcpy(t, code, sizeof code);
    FlushInstructionCache(GetCurrentProcess(), t, sizeof code);
    IMAGE_NT_HEADERS64 *nt = (IMAGE_NT_HEADERS64 *)(g_base + ((IMAGE_DOS_HEADER *)g_base)->e_lfanew);
    IMAGE_SECTION_HEADER *sec = IMAGE_FIRST_SECTION(nt);
    int calls = 0;
    for (int i = 0; i < nt->FileHeader.NumberOfSections; i++, sec++) {
        if (!(sec->Characteristics & IMAGE_SCN_MEM_EXECUTE)) continue;
        unsigned char *p = g_base + sec->VirtualAddress;
        for (size_t off = 0; off + 5 <= sec->Misc.VirtualSize; off++) {
            if (p[off] != 0xe8 || p + off + 5 + *(int *)(p + off + 1) != fn) continue;
            int rel = (int)(t - (p + off + 5));
            patch(p + off + 1, &rel, 4);
            calls++;
        }
    }
    return calls;
}

static int install_stream_hook(void)
{
    unsigned char *fn = find_pattern(STREAM_SIG, sizeof STREAM_SIG / sizeof STREAM_SIG[0]);
    unsigned char *act = find_pattern(ACTIVATE_SIG, sizeof ACTIVATE_SIG / sizeof ACTIVATE_SIG[0]);
    if (!fn || !act) {
        logf_("focus: streaming/activation pattern not found exactly once; game version not supported");
        return 0;
    }
    void **queue = VirtualAlloc(NULL, SESSION_QUEUE_CAP * sizeof(void *), MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    *(void ***)(g_dummy_session + SESSION_QUEUE) = queue;
    *(unsigned *)(g_dummy_session + SESSION_QUEUE + 8) = SESSION_QUEUE_CAP;
    g_stream = (stream_fn)fn;
    g_activate = (activate_fn)act;
    int a = redirect_calls(fn, (void *)stream_wrapper);
    int b = redirect_calls(act, (void *)activate_wrapper);
    logf_("focus: streaming rva %lx (%d calls), activation rva %lx (%d calls) redirected", (unsigned long)(fn - g_base),
          a, (unsigned long)(act - g_base), b);
    if (a == 0 || b == 0) g_stream = NULL;
    return g_stream != NULL;
}

/* ---- Lua bridge ------------------------------------------------------------------------
 * Lua 5.3 is linked into the server. Its API functions are found through the base library's
 * {name, function} table (static data): luaB_pcall leads to lua_pcallk, luaB_load to lua_load,
 * lua_tolstring and the string reader getS. lua_State: top at +0x10, ci at +0x20; CallInfo: func
 * at +0. The stack may move while a chunk runs, so the top is kept relative to ci->func. */
typedef int (*lua_load_fn)(void *L, void *reader, void *data, const char *chunkname, const char *mode);
typedef int (*lua_pcallk_fn)(void *L, int nargs, int nresults, int errfunc, intptr_t ctx, void *k);
typedef const char *(*lua_tolstring_fn)(void *L, int idx, size_t *len);
static lua_load_fn g_lua_load;
static lua_pcallk_fn g_lua_pcallk;
static lua_tolstring_fn g_lua_tolstring;
static void *g_lua_gets;
static unsigned char *g_bind_getaddonindex;
static void *g_L;
/* A request from the command thread, run by the main thread while parked at the gate. */
static const char *g_lua_req;
static char *g_lua_resp;

static unsigned char *image_section(const char *name, size_t *len)
{
    IMAGE_NT_HEADERS64 *nt = (IMAGE_NT_HEADERS64 *)(g_base + ((IMAGE_DOS_HEADER *)g_base)->e_lfanew);
    IMAGE_SECTION_HEADER *sec = IMAGE_FIRST_SECTION(nt);
    for (int i = 0; i < nt->FileHeader.NumberOfSections; i++, sec++)
        if (strncmp((const char *)sec->Name, name, 8) == 0) {
            *len = sec->Misc.VirtualSize;
            return g_base + sec->VirtualAddress;
        }
    return NULL;
}

/* Address of the NUL-terminated string `str` in .rdata (preceded by a NUL), or NULL. */
static unsigned char *find_rdata_string(const char *str)
{
    size_t len, n = strlen(str) + 1;
    unsigned char *p = image_section(".rdata", &len);
    for (size_t i = 1; p && i + n <= len; i++)
        if (p[i - 1] == 0 && memcmp(p + i, str, n) == 0) return p + i;
    return NULL;
}

/* Function registered under `name` in a static {const char *name, fn} table. */
static unsigned char *find_static_reg(const char *name)
{
    unsigned char *str = find_rdata_string(name);
    size_t len;
    unsigned char *p = image_section(".rdata", &len);
    for (size_t i = 0; str && p && i + 16 <= len; i += 8)
        if (*(unsigned char **)(p + i) == str) return *(unsigned char **)(p + i + 8);
    return NULL;
}

/* Addon binding registered in code as `lea rax, [name]` followed within 16 bytes by
 * `lea rax, [function]`. */
static unsigned char *find_binding(const char *name)
{
    unsigned char *str = find_rdata_string(name);
    size_t len;
    unsigned char *p = image_section(".text", &len);
    for (size_t i = 0; str && p && i + 7 <= len; i++) {
        if (p[i] != 0x48 || p[i + 1] != 0x8d || p[i + 2] != 0x05) continue;
        if (p + i + 7 + *(int *)(p + i + 3) != str) continue;
        for (size_t j = i + 7; j < i + 7 + 16 && j + 7 <= len; j++)
            if (p[j] == 0x48 && p[j + 1] == 0x8d && p[j + 2] == 0x05) return p + j + 7 + *(int *)(p + j + 3);
    }
    return NULL;
}

/* First match of sig within the first `span` bytes of fn. */
static unsigned char *find_local(unsigned char *fn, size_t span, const short *sig, size_t n)
{
    for (size_t off = 0; fn && off + n <= span; off++) {
        size_t k = 0;
        while (k < n && (sig[k] < 0 || fn[off + k] == (unsigned char)sig[k])) k++;
        if (k == n) return fn + off;
    }
    return NULL;
}

static unsigned char *rel32_target(unsigned char *at) { return at + 4 + *(int *)at; }

static int find_lua_api(void)
{
    unsigned char *b_pcall = find_static_reg("pcall"), *b_load = find_static_reg("load");
    static const short S_NRES[] = {0x45, 0x8d, 0x41, 0xff}; /* lea r8d, [r9-1]: nresults = LUA_MULTRET */
    static const short S_TOLSTRING[] = {0x45, 0x33, 0xc0, 0x48, 0x8b, 0xcb, 0x41, 0x8d, 0x50, 0x03, 0xe8};
    static const short S_LOAD[] = {0x48, 0x8b, 0xcb, 0x4c, 0x89, 0x74, 0x24, 0x20, 0xe8};
    static const short S_GETS[] = {0x48, 0x8d, 0x15, -1, -1, -1, -1, 0x4c, 0x8b, 0xc8, 0xe9};
    unsigned char *nres = find_local(b_pcall, 0x100, S_NRES, 4);
    unsigned char *call = nres ? memchr(nres, 0xe8, 0x40) : NULL;
    unsigned char *tol = find_local(b_load, 0x300, S_TOLSTRING, 11);
    unsigned char *ld = find_local(b_load, 0x300, S_LOAD, 9);
    unsigned char *gs = find_local(b_load, 0x300, S_GETS, 11);
    g_bind_getaddonindex = find_binding("getAddonIndex");
    if (!call || !tol || !ld || !gs || !g_bind_getaddonindex) {
        logf_("lua: API not found (pcall %p load %p); game version not supported", b_pcall, b_load);
        return 0;
    }
    g_lua_pcallk = (lua_pcallk_fn)rel32_target(call + 1);
    g_lua_tolstring = (lua_tolstring_fn)rel32_target(tol + 11);
    g_lua_load = (lua_load_fn)rel32_target(ld + 9);
    g_lua_gets = rel32_target(gs + 3);
    logf_("lua: pcallk %lx load %lx tolstring %lx getS %lx getAddonIndex %lx", (unsigned long)((unsigned char *)g_lua_pcallk - g_base),
          (unsigned long)((unsigned char *)g_lua_load - g_base), (unsigned long)((unsigned char *)g_lua_tolstring - g_base),
          (unsigned long)((unsigned char *)g_lua_gets - g_base), (unsigned long)(g_bind_getaddonindex - g_base));
    return 1;
}

/* getAddonIndex detour: requests run in the calling addon's onTick, where the server's "current
 * script" context is set (spawning and most vehicle calls need it). */
static const unsigned char ADDONINDEX_PROLOGUE[] = {0x48, 0x89, 0x5c, 0x24, 0x10, 0x48, 0x89, 0x74, 0x24, 0x18,
                                                     0x55, 0x57, 0x41, 0x54, 0x41, 0x56, 0x41, 0x57};
static int (*g_getaddonindex_orig)(void *L);
static char *lua_exec(const char *code);

static DWORD g_lua_tid;
static void *g_lua_stack[32];
static USHORT g_lua_frames;

/* The game's script operators object (vehicle table at +0x10), from the bindings' first upvalue:
 * a light (tag 2) or full (tag 7, payload at +0x28) userdata whose +8 is the object. */
static void *(*g_index2addr)(void *L, int idx);
static unsigned char *g_ops;

/* Logic slots sampled after each `tick` (value at +0x18: float, or a byte for on/off). */
#define MAX_WATCH 4096
static struct { unsigned char *addr; char kind; } g_watch[MAX_WATCH];
static int g_nwatch;

static int getaddonindex_hook(void *L)
{
    EnterCriticalSection(&g_lock);
    g_L = L;
    if (!g_ops && g_index2addr) {
        unsigned char *tv = g_index2addr(L, -1001001);
        int tag = *(int *)(tv + 8) & 0xf;
        unsigned char *u = tag == 2 ? *(unsigned char **)tv : tag == 7 ? *(unsigned char **)tv + 0x28 : NULL;
        if (u) g_ops = *(unsigned char **)(u + 8);
    }
    g_lua_tid = GetCurrentThreadId();
    g_lua_frames = RtlCaptureStackBackTrace(0, 32, g_lua_stack, NULL);
    if (g_lua_req) {
        g_lua_resp = lua_exec(g_lua_req);
        g_lua_req = NULL;
        WakeAllConditionVariable(&g_cv_done);
    }
    LeaveCriticalSection(&g_lock);
    return g_getaddonindex_orig(L);
}

static void install_lua_hook(void)
{
    unsigned char *f = g_bind_getaddonindex;
    size_t n = sizeof ADDONINDEX_PROLOGUE;
    if (!f || memcmp(f, ADDONINDEX_PROLOGUE, n) != 0) {
        logf_("lua: getAddonIndex prologue differs; lua bridge disabled");
        g_lua_load = NULL;
        return;
    }
    /* mov rsi,rcx; mov edx,upvalue(1); call index2addr  follows the prologue */
    static const unsigned char tail[] = {0x48, 0x8b, 0xec, 0x48, 0x83, 0xec, 0x40, 0x48, 0x8b, 0xf1, 0xba, 0xd7, 0xb9, 0xf0, 0xff, 0xe8};
    if (memcmp(f + n, tail, sizeof tail) == 0) g_index2addr = (void *(*)(void *, int))rel32_target(f + n + sizeof tail);
    unsigned char *stub = alloc_near(f);
    memcpy(stub, f, n);
    stub[n] = 0xff, stub[n + 1] = 0x25, memset(stub + n + 2, 0, 4); /* jmp [rip+0] */
    *(unsigned char **)(stub + n + 6) = f + n;
    g_getaddonindex_orig = (int (*)(void *))stub;
    unsigned char jmp[14] = {0xff, 0x25, 0, 0, 0, 0};
    *(void **)(jmp + 6) = (void *)getaddonindex_hook;
    patch(f, jmp, sizeof jmp);
    logf_("lua: getAddonIndex detoured");
}

/* Runs on the main thread. Returns a malloc'd one-line reply. */
static char *lua_exec(const char *code)
{
    struct { const char *s; size_t size; } ls = {code, strlen(code)};
    unsigned char **top = (unsigned char **)((unsigned char *)g_L + 0x10);
    unsigned char ***ci = (unsigned char ***)((unsigned char *)g_L + 0x20);
    ptrdiff_t saved = *top - **ci;
    int st = g_lua_load(g_L, g_lua_gets, &ls, "=swb", NULL);
    if (st == 0) st = g_lua_pcallk(g_L, 0, 1, 0, 0, NULL);
    size_t n = 0;
    const char *r = g_lua_tolstring(g_L, -1, &n);
    if (!r) r = "nil", n = 3;
    char *out = malloc(n + 8);
    int k = sprintf(out, st == 0 ? "ok " : "error ");
    for (size_t i = 0; i < n; i++) out[k++] = (r[i] == '\n' || r[i] == '\r') ? ' ' : r[i];
    out[k] = 0;
    *top = **ci + saved;
    return out;
}

/* Main thread: recorded at the gate, used by the breakpoint tool while it is parked there. */
static DWORD g_main_tid;
static HANDLE g_main_thread;
static volatile LONG g_bp_hit;
static DWORD64 g_bp_addr, g_bp_regs[16];

static LONG CALLBACK bp_handler(EXCEPTION_POINTERS *ep)
{
    if (ep->ExceptionRecord->ExceptionCode != EXCEPTION_SINGLE_STEP || g_bp_addr == 0 ||
        (DWORD64)ep->ExceptionRecord->ExceptionAddress != g_bp_addr)
        return EXCEPTION_CONTINUE_SEARCH;
    CONTEXT *c = ep->ContextRecord;
    g_bp_regs[0] = c->Rcx;
    g_bp_regs[1] = c->Rdx;
    g_bp_regs[2] = c->R8;
    g_bp_regs[3] = c->R9;
    g_bp_regs[4] = c->Rsp;
    g_bp_regs[5] = c->Rip;
    g_bp_regs[6] = c->Rax, g_bp_regs[7] = c->Rbx, g_bp_regs[8] = c->Rbp, g_bp_regs[9] = c->Rsi;
    g_bp_regs[10] = c->Rdi, g_bp_regs[11] = c->R12, g_bp_regs[12] = c->R13, g_bp_regs[13] = c->R14;
    g_bp_regs[14] = c->R15;
    c->Dr7 &= ~1ULL;      /* one shot */
    c->EFlags |= 0x10000; /* resume flag: don't fire again on this instruction */
    InterlockedExchange(&g_bp_hit, 1);
    return EXCEPTION_CONTINUE_EXECUTION;
}

static int set_main_dr0(DWORD64 addr, int enable)
{
    if (!g_main_thread) return 0;
    CONTEXT c = {0};
    c.ContextFlags = CONTEXT_DEBUG_REGISTERS;
    SuspendThread(g_main_thread);
    int ok = GetThreadContext(g_main_thread, &c);
    if (ok) {
        c.Dr0 = addr;
        c.Dr7 = enable ? (c.Dr7 & ~0xF0003ULL) | 1 : c.Dr7 & ~3ULL; /* L0, execute, 1 byte */
        ok = SetThreadContext(g_main_thread, &c);
    }
    ResumeThread(g_main_thread);
    return ok;
}

static unsigned char *find_pattern(const short *sig, size_t n)
{
    IMAGE_NT_HEADERS64 *nt = (IMAGE_NT_HEADERS64 *)(g_base + ((IMAGE_DOS_HEADER *)g_base)->e_lfanew);
    IMAGE_SECTION_HEADER *sec = IMAGE_FIRST_SECTION(nt);
    unsigned char *found = NULL;
    int hits = 0;
    for (int i = 0; i < nt->FileHeader.NumberOfSections; i++, sec++) {
        if (!(sec->Characteristics & IMAGE_SCN_MEM_EXECUTE)) continue;
        unsigned char *p = g_base + sec->VirtualAddress;
        size_t len = sec->Misc.VirtualSize;
        for (size_t off = 0; off + n <= len; off++) {
            size_t k = 0;
            while (k < n && (sig[k] < 0 || p[off + k] == (unsigned char)sig[k])) k++;
            if (k == n) {
                found = p + off;
                hits++;
            }
        }
    }
    return hits == 1 ? found : NULL;
}

static void patch(void *at, const void *bytes, size_t n)
{
    DWORD old;
    VirtualProtect(at, n, PAGE_EXECUTE_READWRITE, &old);
    memcpy(at, bytes, n);
    VirtualProtect(at, n, old, &old);
    FlushInstructionCache(GetCurrentProcess(), at, n);
}

/* Runs on the game's main thread once per tick, after the tick's work: g_ticks counts completed
 * ticks. In lockstep the next tick starts only while g_ticks < g_target. */
static void gate(void)
{
    if (!g_main_thread) {
        g_main_tid = GetCurrentThreadId();
        g_main_thread = OpenThread(THREAD_ALL_ACCESS, FALSE, g_main_tid);
    }
    apply_clock();
    EnterCriticalSection(&g_lock);
    g_ticks++;
    WakeAllConditionVariable(&g_cv_done);
    while (g_mode == MODE_LOCKSTEP && g_ticks >= g_target) SleepConditionVariableCS(&g_cv_budget, &g_lock, INFINITE);
    LeaveCriticalSection(&g_lock);
}

/* Memory within rel32 reach of the image, for the trampoline. */
static unsigned char *alloc_near(unsigned char *target)
{
    for (unsigned long long d = 0x10000; d < 0x70000000ULL; d += 0x10000) {
        void *p = VirtualAlloc(target - d, 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
        if (p) return p;
    }
    return NULL;
}

/* The game's tick pacing (in the function that calls the server update): a tick runs only once
 * the wall clock has advanced more than 1000/tickrate ms since the last one, at most one per
 * main loop iteration:  sub r12d,ecx; cmp r12d,edi; jbe <no tick>. In free and lockstep modes the
 * jbe becomes a 6-byte nop, so every main loop iteration is exactly one game tick. */
static const short CLOCK_SIG[] = {0x41, 0x89, 0x8e, -1, -1, -1, -1, 0x44, 0x2b, 0xe1, 0x44, 0x3b, 0xe7, 0x0f, 0x86};
#define CLOCK_JBE 13
static unsigned char *g_clock_jbe, g_clock_orig[6];
static volatile LONG g_clock_free_want, g_clock_free;

/* Called on the main thread from the gate, away from the patched code. */
static void apply_clock(void)
{
    if (!g_clock_jbe || g_clock_free == g_clock_free_want) return;
    static const unsigned char nop6[6] = {0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00};
    patch(g_clock_jbe, g_clock_free_want ? nop6 : g_clock_orig, 6);
    g_clock_free = g_clock_free_want;
}

static int install_gate(void)
{
    unsigned char *clock = find_pattern(CLOCK_SIG, sizeof CLOCK_SIG / sizeof CLOCK_SIG[0]);
    if (clock) {
        g_clock_jbe = clock + CLOCK_JBE;
        memcpy(g_clock_orig, g_clock_jbe, 6);
        logf_("tick clock: rva %lx", (unsigned long)(g_clock_jbe - g_base));
    } else {
        logf_("tick clock: pattern not found exactly once; free and lockstep follow the wall clock");
    }
    unsigned char *site = find_pattern(PACING_SIG, sizeof PACING_SIG / sizeof PACING_SIG[0]);
    if (!site) {
        logf_("tick gate: pacing pattern not found exactly once; game version not supported");
        return 0;
    }
    unsigned char *timer = site + 5 + *(int *)(site + 1);
    unsigned char *t = alloc_near(g_base);
    if (!t) {
        logf_("tick gate: no memory near the image for the trampoline");
        return 0;
    }
    /* sub rsp,0x28; mov rax,gate; call rax; add rsp,0x28; mov rax,timer; jmp rax */
    unsigned char code[] = {0x48, 0x83, 0xec, 0x28, 0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xd0,
                            0x48, 0x83, 0xc4, 0x28, 0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0};
    void *g = (void *)gate;
    memcpy(code + 6, &g, 8);
    memcpy(code + 22, &timer, 8);
    memcpy(t, code, sizeof code);
    FlushInstructionCache(GetCurrentProcess(), t, sizeof code);
    int rel = (int)(t - (site + 5));
    patch(site + 1, &rel, 4);
    g_jae = site + PACING_JAE;
    logf_("tick gate: installed at rva %lx, ms_timer rva %lx", (unsigned long)(site - g_base),
          (unsigned long)(timer - g_base));
    return 1;
}

static void set_mode(LONG mode)
{
    unsigned char op = mode == MODE_REALTIME ? 0x73 : 0xeb; /* jae / jmp over the Sleep */
    patch(g_jae, &op, 1);
    g_clock_free_want = mode != MODE_REALTIME;
    EnterCriticalSection(&g_lock);
    /* The tick running now (or about to start) still completes before the loop holds. */
    if (mode == MODE_LOCKSTEP && g_mode != MODE_LOCKSTEP) g_target = g_ticks + 1;
    g_mode = mode;
    WakeAllConditionVariable(&g_cv_budget);
    WakeAllConditionVariable(&g_cv_done);
    LeaveCriticalSection(&g_lock);
}

/* Fault-safe reads of game memory (0 when unreadable). */
static int rd(const void *a, void *out, size_t n)
{
    SIZE_T got = 0;
    if (!a || !ReadProcessMemory(GetCurrentProcess(), a, out, n, &got) || got != n) {
        memset(out, 0, n);
        return 0;
    }
    return 1;
}
static unsigned char *rdp(const unsigned char *a) { unsigned char *v; rd(a, &v, sizeof v); return v; }
static unsigned rdu(const unsigned char *a) { unsigned v; rd(a, &v, sizeof v); return v; }

/* MSVC RTTI: vtable[-1] is the complete object locator, whose +0xc is the image-relative type
 * descriptor; the decorated class name is at descriptor +0x10 (".?AUname@@"). */
static const char *class_name(const unsigned char *obj)
{
    unsigned char *vt = rdp(obj);
    if (vt < g_base || vt >= g_base + g_size) return "?";
    unsigned char *col = rdp(vt - 8);
    if (col < g_base || col >= g_base + g_size) return "?";
    unsigned td = rdu(col + 0xc);
    if (!td || td >= g_size) return "?";
    return (const char *)g_base + td + 0x10;
}

/* Logic slot kind from its class: direction i/o and type f (number), b (on/off), c (composite),
 * v (video), a (audio); "??" when not a logic slot. */
static void slot_kind(const unsigned char *slot, char out[3])
{
    const char *n = class_name(slot);
    out[0] = out[1] = '?', out[2] = 0;
    if (!strstr(n, "logic_slot")) return;
    out[0] = strstr(n, "input") ? 'i' : strstr(n, "output") ? 'o' : '?';
    out[1] = strstr(n, "bool") || strstr(n, "@_N@") ? 'b'
             : strstr(n, "f32") || strstr(n, "@M@") ? 'f'
             : strstr(n, "composite")              ? 'c'
             : strstr(n, "video")                  ? 'v'
             : strstr(n, "audio")                  ? 'a'
                                                    : '?';
}

/* Iterates a ring {T *array; u32 capacity, head, count} at r (read safely, at most 1M elements),
 * giving each element's address in e. */
#define RING_FOR(r, size, e)                                                                              \
    for (unsigned char *_arr = rdp(r), *_go = _arr; _go; _go = NULL)                                        \
        for (unsigned _cap = rdu((r) + 8), _head = rdu((r) + 0xc), _n = rdu((r) + 0x10), _i = 0;           \
             _cap && _n <= _cap && _n < (1u << 20) && _i < _n; _i++)                                        \
            for (unsigned char *e = _arr + ((_head + _i) % _cap) * (size), *_once = e; _once; _once = NULL)

/* The vehicle object (record +0xe0, then +8) for a vehicle id: script operators +0x10 holds the
 * vehicle table, a ring of record pointers at +0x30; a record's id is at +4. */
static unsigned char *find_vehicle(unsigned id)
{
    if (!g_ops) return NULL;
    unsigned char *table = rdp(g_ops + 0x10);
    RING_FOR(table + 0x30, 8, e) {
        unsigned char *rec = rdp(e);
        if (!rec || rdu(rec + 4) != id) continue;
        unsigned char *rt = rdp(rec + 0xe0);
        return rt ? rdp(rt + 8) : NULL;
    }
    return NULL;
}

/* Arms a one-shot hardware breakpoint at addr on the parked main thread and steps up to max
 * ticks until it fires (registers in g_bp_regs). Lockstep only. */
static int run_breakpoint(unsigned char *addr, long long max)
{
    g_bp_hit = 0;
    g_bp_addr = (DWORD64)addr;
    if (!set_main_dr0(g_bp_addr, 1)) {
        g_bp_addr = 0;
        return 0;
    }
    for (long long i = 0; i < max && !g_bp_hit; i++) {
        EnterCriticalSection(&g_lock);
        g_target = g_ticks + 1;
        WakeAllConditionVariable(&g_cv_budget);
        while (g_mode == MODE_LOCKSTEP && g_ticks < g_target) SleepConditionVariableCS(&g_cv_done, &g_lock, INFINITE);
        LeaveCriticalSection(&g_lock);
    }
    if (!g_bp_hit) set_main_dr0(0, 0);
    g_bp_addr = 0;
    return g_bp_hit;
}

static void reply(SOCKET s, const char *line)
{
    size_t n = strlen(line);
    char *msg = malloc(n + 1);
    memcpy(msg, line, n);
    msg[n] = '\n';
    send(s, msg, (int)n + 1, 0);
    free(msg);
}

static void handle(SOCKET s, char *cmd)
{
    char buf[8192];
    if (strcmp(cmd, "ping") == 0) {
        reply(s, "pong");
    } else if (strcmp(cmd, "info") == 0) {
        snprintf(buf, sizeof buf, "base=%p size=%lx stamp=%lx", (void *)g_base, (unsigned long)g_size,
                 (unsigned long)g_stamp);
        reply(s, buf);
    } else if (strncmp(cmd, "read ", 5) == 0) {
        unsigned long long rva = 0, len = 0;
        if (sscanf(cmd + 5, "%llx %llx", &rva, &len) != 2 || len > 0x10000 || rva + len > g_size) {
            reply(s, "error bad range");
            return;
        }
        char *out = malloc(len * 2 + 1);
        for (unsigned long long i = 0; i < len; i++) sprintf(out + i * 2, "%02x", g_base[rva + i]);
        out[len * 2] = 0;
        reply(s, out);
        free(out);
    } else if (strncmp(cmd, "mode ", 5) == 0 || strncmp(cmd, "step ", 5) == 0) {
        if (!g_jae) {
            reply(s, "error tick gate not installed");
        } else if (strcmp(cmd + 5, "realtime") == 0) {
            set_mode(MODE_REALTIME);
            reply(s, "ok");
        } else if (strcmp(cmd + 5, "free") == 0) {
            set_mode(MODE_FREE);
            reply(s, "ok");
        } else if (strcmp(cmd + 5, "lockstep") == 0) {
            set_mode(MODE_LOCKSTEP);
            reply(s, "ok");
        } else if (cmd[0] == 's') {
            long long n = atoll(cmd + 5);
            if (g_mode != MODE_LOCKSTEP || n <= 0) {
                reply(s, "error step needs lockstep mode and n > 0");
                return;
            }
            EnterCriticalSection(&g_lock);
            /* A tick that was running when lockstep began completes first; count from there. */
            while (g_mode == MODE_LOCKSTEP && g_ticks < g_target) SleepConditionVariableCS(&g_cv_done, &g_lock, INFINITE);
            g_target = g_ticks + n;
            WakeAllConditionVariable(&g_cv_budget);
            while (g_mode == MODE_LOCKSTEP && g_ticks < g_target) SleepConditionVariableCS(&g_cv_done, &g_lock, INFINITE);
            long long done = g_ticks;
            LeaveCriticalSection(&g_lock);
            snprintf(buf, sizeof buf, "ticks=%lld", done);
            reply(s, buf);
        } else {
            reply(s, "error unknown mode");
        }
    } else if (strcmp(cmd, "focus stats") == 0) {
        snprintf(buf, sizeof buf, "calls=%lld focused=%lld peers=%p peer0=%p", (long long)g_stream_calls,
                 (long long)g_stream_focused, (void *)g_last_peers, (void *)g_last_peer0);
        reply(s, buf);
    } else if (strcmp(cmd, "focus off") == 0) {
        g_focus_on = 0;
        reply(s, g_stream ? "ok" : "error focus not installed");
    } else if (strncmp(cmd, "focus ", 6) == 0) {
        double x, y, z;
        if (!g_stream) {
            reply(s, "error focus not installed");
        } else if (sscanf(cmd + 6, "%lf %lf %lf", &x, &y, &z) != 3) {
            reply(s, "error usage: focus <x> <y> <z>");
        } else {
            g_focus[0] = x;
            g_focus[1] = y;
            g_focus[2] = z;
            g_focus_on = 1;
            reply(s, "ok");
        }
    } else if (strncmp(cmd, "watch", 5) == 0) {
        /* watch [<hexaddr>:f|b ...]: slots whose values `tick` returns */
        int n = 0;
        for (char *q = cmd + 5; *q && n < MAX_WATCH;) {
            while (*q == ' ') q++;
            if (!*q) break;
            unsigned long long a = strtoull(q, &q, 16);
            if (*q != ':' || (q[1] != 'f' && q[1] != 'b')) {
                reply(s, "error usage: watch <hexaddr>:f|b ...");
                return;
            }
            g_watch[n].addr = (unsigned char *)(uintptr_t)a, g_watch[n].kind = q[1];
            n++, q += 2;
        }
        g_nwatch = n;
        snprintf(buf, sizeof buf, "ok %d", n);
        reply(s, buf);
    } else if (strcmp(cmd, "lua where") == 0) {
        int k = snprintf(buf, sizeof buf, "tid=%lu main=%lu", (unsigned long)g_lua_tid, (unsigned long)g_main_tid);
        for (int i = 0; i < g_lua_frames && k < (int)sizeof buf - 24; i++) {
            unsigned char *a = g_lua_stack[i];
            if (a >= g_base && a < g_base + g_size) k += snprintf(buf + k, sizeof buf - k, " %lx", (unsigned long)(a - g_base));
            else k += snprintf(buf + k, sizeof buf - k, " ?");
        }
        reply(s, buf);
    } else if (strncmp(cmd, "lua ", 4) == 0 || strncmp(cmd, "tick ", 5) == 0) {
        int with_watch = cmd[0] == 't';
        if (!g_lua_load) {
            reply(s, "error lua bridge not available");
        } else {
            EnterCriticalSection(&g_lock);
            g_lua_resp = NULL;
            g_lua_req = cmd + (with_watch ? 5 : 4);
            for (int waited = 0; !g_lua_resp; waited++) {
                if (g_mode == MODE_LOCKSTEP && g_ticks >= g_target) {
                    if (waited > 600) break; /* the harness addon is not running */
                    g_target = g_ticks + 1;
                    WakeAllConditionVariable(&g_cv_budget);
                }
                SleepConditionVariableCS(&g_cv_done, &g_lock, 1000);
            }
            if (!g_lua_resp) {
                g_lua_req = NULL;
                LeaveCriticalSection(&g_lock);
                reply(s, "error no harness addon calls server.getAddonIndex()");
                return;
            }
            while (g_mode == MODE_LOCKSTEP && g_ticks < g_target) SleepConditionVariableCS(&g_cv_done, &g_lock, INFINITE);
            char *r = g_lua_resp;
            g_lua_resp = NULL;
            LeaveCriticalSection(&g_lock);
            if (with_watch) {
                size_t n = strlen(r), cap = n + 16 + (size_t)g_nwatch * 16;
                r = realloc(r, cap);
                n += snprintf(r + n, cap - n, " |");
                for (int i = 0; i < g_nwatch; i++) {
                    if (g_watch[i].kind == 'b') {
                        unsigned char b = 0;
                        rd(g_watch[i].addr + 0x18, &b, 1);
                        n += snprintf(r + n, cap - n, " %d", b != 0);
                    } else {
                        float f = 0;
                        rd(g_watch[i].addr + 0x18, &f, 4);
                        n += snprintf(r + n, cap - n, " %.9g", f);
                    }
                }
            }
            reply(s, r);
            free(r);
        }
    } else if (strcmp(cmd, "vehicles") == 0) {
        /* id:components for every vehicle record */
        int k = 0;
        if (!g_ops) {
            reply(s, "error the harness has not run yet");
            return;
        }
        unsigned char *table = rdp(g_ops + 0x10);
        RING_FOR(table + 0x30, 8, e) {
            unsigned char *rec = rdp(e);
            unsigned char *rt = rec ? rdp(rec + 0xe0) : NULL;
            unsigned char *v = rt ? rdp(rt + 8) : NULL;
            unsigned bodies = v ? rdu(v + 0x10) : 0;
            if (k < (int)sizeof buf - 48) k += snprintf(buf + k, sizeof buf - k, "%u:%u ", rec ? rdu(rec + 4) : 0, bodies);
        }
        reply(s, k ? buf : "none");
    } else if (strncmp(cmd, "comps ", 6) == 0) {
        /* comps <vehicle id>: "ok <id>", then per body ";body <addr>" and per component
         * ";x y z class@addr kind@addr ..." with its logic slots in registration order */
        unsigned id = (unsigned)atoi(cmd + 6);
        unsigned char *v = find_vehicle(id);
        if (!v) {
            reply(s, "error no such vehicle (or the harness has not run yet)");
            return;
        }
        size_t cap = 1 << 20, k = 0;
        char *out = malloc(cap);
        k += snprintf(out + k, cap - k, "ok %u", id);
        RING_FOR(v, 8, be) {
            unsigned char *body = rdp(be);
            if (!body) continue;
            k += snprintf(out + k, cap - k, ";body %llx", (unsigned long long)(uintptr_t)body);
            RING_FOR(body + 0x3b0, 8, e) {
                unsigned char *c = rdp(e);
                int pos[3];
                if (!c || k > cap - 4096 || !rd(c + 0x18, pos, sizeof pos)) continue;
                const char *cn = class_name(c);
                const char *short_name = strstr(cn, "component_") ? strstr(cn, "component_") + 10 : cn;
                int cl = (int)strcspn(short_name, "@");
                k += snprintf(out + k, cap - k, ";%d %d %d %.*s@%llx", pos[0], pos[1], pos[2], cl, short_name,
                              (unsigned long long)(uintptr_t)c);
                RING_FOR(c + 0xb8, 8, se) {
                    unsigned char *sl = rdp(se);
                    char kind[3];
                    if (!sl || k > cap - 64) continue;
                    slot_kind(sl, kind);
                    k += snprintf(out + k, cap - k, " %s@%llx", kind, (unsigned long long)(uintptr_t)sl);
                }
            }
        }
        reply(s, out);
        free(out);
    } else if (strncmp(cmd, "scan ", 5) == 0) {
        /* scan <hex bytes>: addresses of the byte string in committed read-write memory */
        unsigned char pat[64];
        size_t n = 0;
        for (const char *q = cmd + 5; *q && n < sizeof pat; q += 2) {
            while (*q == ' ') q++;
            if (!q[0] || !q[1]) break;
            unsigned v;
            if (sscanf(q, "%2x", &v) != 1) break;
            pat[n++] = (unsigned char)v;
        }
        int k = 0, hits = 0;
        MEMORY_BASIC_INFORMATION mi;
        for (unsigned char *a = 0; n && VirtualQuery(a, &mi, sizeof mi) == sizeof mi; a = (unsigned char *)mi.BaseAddress + mi.RegionSize) {
            if (mi.State != MEM_COMMIT || !(mi.Protect & (PAGE_READWRITE)) || (mi.Protect & PAGE_GUARD)) continue;
            unsigned char *b = mi.BaseAddress;
            for (size_t i = 0; i + n <= mi.RegionSize; i += 4)
                if (b[i] == pat[0] && memcmp(b + i, pat, n) == 0) {
                    hits++;
                    if (k < (int)sizeof buf - 24) k += snprintf(buf + k, sizeof buf - k, "%p ", (void *)(b + i));
                }
        }
        if (k == 0) snprintf(buf, sizeof buf, "none");
        else snprintf(buf + k, sizeof buf - k, "(%d hits)", hits);
        reply(s, buf);
    } else if (strncmp(cmd, "peek ", 5) == 0) {
        unsigned long long addr = 0, len = 0;
        if (sscanf(cmd + 5, "%llx %llx", &addr, &len) != 2 || len == 0 || len > 0x10000) {
            reply(s, "error bad range");
            return;
        }
        unsigned char *tmp = malloc(len);
        SIZE_T got = 0;
        if (!ReadProcessMemory(GetCurrentProcess(), (void *)addr, tmp, len, &got) || got != len) {
            free(tmp);
            reply(s, "error unreadable");
            return;
        }
        char *out = malloc(len * 2 + 1);
        for (unsigned long long i = 0; i < len; i++) sprintf(out + i * 2, "%02x", tmp[i]);
        out[len * 2] = 0;
        reply(s, out);
        free(out);
        free(tmp);
    } else if (strncmp(cmd, "bp ", 3) == 0) {
        unsigned long long rva = 0;
        long long max = 64;
        if (sscanf(cmd + 3, "%llx %lld", &rva, &max) < 1 || rva >= g_size || max <= 0) {
            reply(s, "error bad arguments");
            return;
        }
        if (g_mode != MODE_LOCKSTEP || !g_main_thread) {
            reply(s, "error bp needs lockstep mode");
            return;
        }
        if (!run_breakpoint(g_base + rva, max)) {
            reply(s, "error not hit");
            return;
        }
        snprintf(buf, sizeof buf,
                 "rcx=%llx rdx=%llx r8=%llx r9=%llx rsp=%llx rip=%llx rax=%llx rbx=%llx rbp=%llx rsi=%llx rdi=%llx "
                 "r12=%llx r13=%llx r14=%llx r15=%llx",
                 g_bp_regs[0], g_bp_regs[1], g_bp_regs[2], g_bp_regs[3], g_bp_regs[4], g_bp_regs[5], g_bp_regs[6],
                 g_bp_regs[7], g_bp_regs[8], g_bp_regs[9], g_bp_regs[10], g_bp_regs[11], g_bp_regs[12], g_bp_regs[13],
                 g_bp_regs[14]);
        reply(s, buf);
    } else if (strcmp(cmd, "ticks") == 0) {
        EnterCriticalSection(&g_lock);
        long long done = g_ticks;
        LeaveCriticalSection(&g_lock);
        snprintf(buf, sizeof buf, "ticks=%lld", done);
        reply(s, buf);
    } else {
        reply(s, "error unknown command");
    }
}

static DWORD WINAPI agent(LPVOID arg)
{
    (void)arg;
    g_log = fopen("swb_gamehost.log", "w");
    image_info();
    logf_("swb-gamehost agent: base=%p size=%lx stamp=%lx", (void *)g_base, (unsigned long)g_size,
          (unsigned long)g_stamp);
    install_gate();
    install_stream_hook();
    if (find_lua_api()) install_lua_hook();
    const char *m = getenv("SWB_GAMEHOST_MODE");
    if (g_jae && m && strcmp(m, "lockstep") == 0) set_mode(MODE_LOCKSTEP);
    if (g_jae && m && strcmp(m, "free") == 0) set_mode(MODE_FREE);

    const char *p = getenv("SWB_GAMEHOST_PORT");
    int port = p ? atoi(p) : 18800;
    WSADATA wsa;
    WSAStartup(MAKEWORD(2, 2), &wsa);
    SOCKET ls = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_port = htons((u_short)port);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (bind(ls, (struct sockaddr *)&addr, sizeof addr) != 0 || listen(ls, 1) != 0) {
        logf_("listen on %d failed: %d", port, WSAGetLastError());
        return 1;
    }
    logf_("listening on 127.0.0.1:%d", port);
    for (;;) {
        SOCKET s = accept(ls, NULL, NULL);
        if (s == INVALID_SOCKET) continue;
        BOOL nodelay = TRUE;
        setsockopt(s, IPPROTO_TCP, TCP_NODELAY, (const char *)&nodelay, sizeof nodelay);
        /* One connection at a time; commands are lines of up to LINE_MAX bytes. */
        static char line[1 << 20], in[1 << 16];
        int n = 0, overflow = 0, got;
        while ((got = recv(s, in, sizeof in, 0)) > 0) {
            for (int i = 0; i < got; i++) {
                char c = in[i];
                if (c == '\r') continue;
                if (c == '\n') {
                    line[n] = 0;
                    if (overflow) reply(s, "error command too long");
                    else handle(s, line);
                    n = 0, overflow = 0;
                } else if (n < (int)sizeof line - 1) {
                    line[n++] = c;
                } else {
                    overflow = 1;
                }
            }
        }
        closesocket(s);
    }
}

BOOL WINAPI DllMain(HINSTANCE inst, DWORD reason, LPVOID reserved)
{
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(inst);
        InitializeCriticalSection(&g_lock);
        InitializeConditionVariable(&g_cv_budget);
        InitializeConditionVariable(&g_cv_done);
        AddVectoredExceptionHandler(1, bp_handler);
        CreateThread(NULL, 0, agent, NULL, 0, NULL);
    }
    return TRUE;
}
