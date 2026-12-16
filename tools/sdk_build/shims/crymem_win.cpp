// Malloc-backed CryMemoryManager API for the Linux SDK build.
// The SDK's pool allocator (CryMemoryManager2.cpp) cannot be called before
// CrySystem's own static init, which crashes other modules' static init in
// circular DT_NEEDED load order; this stateless shim is init-order safe.
// All allocations are plain malloc() so that operator new/delete pairs
// interposed across modules and libstdc++ stay consistent (a header-offset
// layout breaks when libstdc++'s own operator new is picked for a buffer
// that is later freed through a module's CryModuleFree). Allocation sizes
// come from malloc_usable_size(), which backs CryGetMemSize().
// Signatures per CryCommon/CryMemoryManager.h.
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <malloc.h>
#if defined(_WIN32)
#define malloc_usable_size(p) _msize(p)
#endif
#include <stdio.h>

static volatile long long g_allocBytes = 0;

static void *mem_alloc(size_t size, size_t &allocated) {
    void *raw = malloc(size);
    allocated = raw ? size : 0;
    if (raw) __sync_add_and_fetch(&g_allocBytes, (long long)size);
    return raw;
}
static size_t mem_size(void *p) {
    return p ? malloc_usable_size(p) : 0;
}
static void mem_free(void *p) {
    if (p) { __sync_sub_and_fetch(&g_allocBytes, (long long)malloc_usable_size(p)); free(p); }
}
static void *mem_realloc(void *p, size_t size, size_t &allocated) {
    if (!p) return mem_alloc(size, allocated);
    size_t old = malloc_usable_size(p);
    void *raw = realloc(p, size);
    allocated = raw ? size : 0;
    if (raw) __sync_add_and_fetch(&g_allocBytes, (long long)size - (long long)old);
    return raw;
}

void *CryMalloc(size_t size, size_t &allocated) { return mem_alloc(size, allocated); }
void *CryRealloc(void *memblock, size_t size, size_t &allocated) { return mem_realloc(memblock, size, allocated); }

extern "C" {
size_t CrySystemCrtSize(void *p) { return mem_size(p); }
}
extern "C" {
void *CryMalloc(size_t size) { size_t a; return mem_alloc(size, a); }
void *CryRealloc(void *memblock, size_t size) { size_t a; return mem_realloc(memblock, size, a); }
size_t CryFree(void *p) { size_t s = mem_size(p); mem_free(p); return s; }
size_t CryGetMemSize(void *p, size_t size) { (void)size; return mem_size(p); }
void *CrySystemCrtMalloc(size_t size) { return malloc(size); }
void CrySystemCrtFree(void *p) { free(p); }
}

extern "C" {
// Plain-malloc pair, matching operator new/delete routing in the modules:
// CryModuleMalloc is what each module's global operator new forwards to.
void *CryModuleMalloc(size_t size) { return malloc(size); }
void CryModuleFree(void *p) { free(p); }
}

// Pool-allocator exports (CryMemoryManager.h) on the malloc-backed
// allocator: no pools to flush, stats are live counts.
extern "C" {
int CryStats(char *buf) { return sprintf(buf, "CryMalloc-backed allocator: %lld bytes in use\n", g_allocBytes); }
void CryFlushAll() {}
void CryCleanup() {}
int CryGetUsedHeapSize() { return (int)g_allocBytes; }
int CryGetWastedHeapSize() { return 0; }
int CryMM_CheckAddrBreak(int type, void *addr) { (void)type; (void)addr; return 0; }
}
size_t CryMemoryGetAllocatedSize() { return (size_t)g_allocBytes; }
size_t CryMemoryGetPoolSize() { return (size_t)g_allocBytes; }

// Command-line buffer referenced by the windows.h shim (GetCommandLineA).
// The launcher drivers assign the assembled command line here at startup.
char *g_dedicatedCmdLine = 0;
