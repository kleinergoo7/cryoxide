#pragma once
#include <stdint.h>
#ifndef TRUE
#define TRUE 1
#endif
#ifndef FALSE
#define FALSE 0
#endif
#include <stddef.h>
#include <limits.h>
#include <float.h>
#include <memory>
#include <stdarg.h>
#include <errno.h>
#include <malloc.h>
typedef uint32_t DWORD;
typedef int32_t LONG;
typedef uint32_t UINT;
typedef int BOOL;
typedef uint8_t BYTE;
typedef uint16_t WORD;
#ifndef PATH_MAX
#define PATH_MAX 4096
#endif
#ifndef ILINE
#define ILINE inline
#endif
typedef DWORD* LPDWORD;
typedef long long int int64;
typedef long long unsigned int uint64;
typedef double real;
typedef long long __int64;
static inline int vsprintf_s(char *buf, const char *fmt, va_list ap) { return vsnprintf(buf, 1048576, fmt, ap); }
static inline int vsprintf_s(char *buf, size_t sz, const char *fmt, va_list ap) { return vsnprintf(buf, sz, fmt, ap); }

#define __declspec(x)
#define _msize(p) malloc_usable_size(p)
static inline int _get_errno(int *e) { *e = errno; return 0; }
static inline int vsnprintf_s(char *buf, size_t sz, const char *fmt, va_list ap) { return vsnprintf(buf, sz, fmt, ap); }
#define _InterlockedCompareExchangePointer(a, b, c) ((void *)(size_t)_InterlockedCompareExchange((volatile LONG *)(a), (LONG)(size_t)(b), (LONG)(size_t)(c)))
#ifndef MEM_COMMIT
#define MEM_COMMIT 0x1000
#define MEM_RESERVE 0x2000
#define MEM_RELEASE 0x8000
#define PAGE_READWRITE 0x04
#define PAGE_NOACCESS 0x01
#endif
static inline int vsnprintf_s(char *buf, size_t sz, size_t count, const char *fmt, va_list ap) { (void)count; return vsnprintf(buf, sz, fmt, ap); }
#include <sys/mman.h>
#include <wchar.h>
#include <stdio.h>
static inline void *VirtualAlloc(void *addr, size_t sz, DWORD type, DWORD prot) {
    (void)type; (void)prot;
    void *r = mmap(addr, sz, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    return r == MAP_FAILED ? (void *)0 : r;
}
static inline BOOL VirtualFree(void *p, size_t sz, DWORD type) {
    (void)type;
    return munmap(p, sz) == 0 ? TRUE : FALSE;
}
typedef float vec_float4 __attribute__((vector_size(16)));
static inline int _snwprintf(wchar_t *buf, size_t sz, const wchar_t *fmt, ...) {
    va_list ap; va_start(ap, fmt);
    int r = vswprintf(buf, sz, fmt, ap);
    va_end(ap);
    return r;
}
