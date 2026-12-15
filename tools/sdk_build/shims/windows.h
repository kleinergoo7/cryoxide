#pragma once
// Minimal windows.h shim for Linux64 SDK build (DedicatedLauncher).
// Only the surface used by Crysis/DedicatedLauncher/Main.cpp + StdAfx.h.
#include "winbase.h"
#include <stdio.h>
#include <string.h>

#ifndef _WINDOWS_SHIM_TYPES
#define _WINDOWS_SHIM_TYPES
typedef void *HINSTANCE;
typedef char *LPSTR;
typedef const char *LPCSTR;
typedef void *HMODULE_SHIM_UNUSED;
typedef int INT_PTR_SHIM;
#endif

#ifndef APIENTRY
#define APIENTRY
#endif

#define MB_OK 0x00000000
#define MB_DEFAULT_DESKTOP_ONLY 0x00020000

extern char *g_dedicatedCmdLine;

static inline int MessageBox(void *hwnd, const char *text, const char *caption, unsigned int type) {
    (void)hwnd; (void)type;
    fprintf(stderr, "%s: %s\n", caption ? caption : "Message", text ? text : "");
    return 0;
}
static inline HINSTANCE GetModuleHandle(int unused) { (void)unused; return (HINSTANCE)0; }
static inline const char *GetCommandLineA() { return g_dedicatedCmdLine ? g_dedicatedCmdLine : ""; }
