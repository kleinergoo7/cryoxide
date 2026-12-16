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
// Win32 virtual-key codes (standard values; used by Scaleform key mapping
// in FlashPlayerInstance.cpp and elsewhere).
#ifndef VK_BACK
#define VK_BACK 0x08
#define VK_TAB 0x09
#define VK_RETURN 0x0D
#define VK_SHIFT 0x10
#define VK_CONTROL 0x11
#define VK_MENU 0x12
#define VK_PAUSE 0x13
#define VK_CAPITAL 0x14
#define VK_ESCAPE 0x1B
#define VK_SPACE 0x20
#define VK_PRIOR 0x21
#define VK_NEXT 0x22
#define VK_END 0x23
#define VK_HOME 0x24
#define VK_LEFT 0x25
#define VK_UP 0x26
#define VK_RIGHT 0x27
#define VK_DOWN 0x28
#define VK_SELECT 0x29
#define VK_PRINT 0x2A
#define VK_EXECUTE 0x2B
#define VK_SNAPSHOT 0x2C
#define VK_INSERT 0x2D
#define VK_DELETE 0x2E
#define VK_HELP 0x2F
#define VK_LWIN 0x5B
#define VK_RWIN 0x5C
#define VK_APPS 0x5D
#define VK_NUMPAD0 0x60
#define VK_NUMPAD1 0x61
#define VK_NUMPAD2 0x62
#define VK_NUMPAD3 0x63
#define VK_NUMPAD4 0x64
#define VK_NUMPAD5 0x65
#define VK_NUMPAD6 0x66
#define VK_NUMPAD7 0x67
#define VK_NUMPAD8 0x68
#define VK_NUMPAD9 0x69
#define VK_MULTIPLY 0x6A
#define VK_ADD 0x6B
#define VK_SEPARATOR 0x6C
#define VK_SUBTRACT 0x6D
#define VK_DECIMAL 0x6E
#define VK_DIVIDE 0x6F
#define VK_F1 0x70
#define VK_F2 0x71
#define VK_F3 0x72
#define VK_F4 0x73
#define VK_F5 0x74
#define VK_F6 0x75
#define VK_F7 0x76
#define VK_F8 0x77
#define VK_F9 0x78
#define VK_F10 0x79
#define VK_F11 0x7A
#define VK_F12 0x7B
#define VK_NUMLOCK 0x90
#define VK_SCROLL 0x91
#define VK_LSHIFT 0xA0
#define VK_RSHIFT 0xA1
#define VK_LCONTROL 0xA2
#define VK_RCONTROL 0xA3
#define VK_LMENU 0xA4
#define VK_RMENU 0xA5
#endif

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
