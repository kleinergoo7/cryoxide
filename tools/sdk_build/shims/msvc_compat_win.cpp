// Minimal MSVC CRT helpers that mingw-w64 does not provide, used by the
// SDK headers (CryStringUtils uses ultoa()). Linked into CrySystem.dll
// and exported through its import library like the other module symbols.
#include <stddef.h>
#include <string.h>

extern "C" char* ultoa(unsigned long value, char* buffer, int radix)
{
    static const char digits[] = "0123456789abcdefghijklmnopqrstuvwxyz";
    char tmp[32];
    int i = 0;
    if (!buffer) return buffer;
    if (radix < 2 || radix > 36) { buffer[0] = '\0'; return buffer; }
    if (value == 0) { buffer[0] = '0'; buffer[1] = '\0'; return buffer; }
    while (value) { tmp[i++] = digits[value % (unsigned)radix]; value /= (unsigned)radix; }
    int j = 0;
    while (i > 0) buffer[j++] = tmp[--i];
    buffer[j] = '\0';
    return buffer;
}

// Winsock extensions missing from mingw's libws2_32.a: forward to the
// real ws2_32.dll exports resolved at runtime.
#include <winsock2.h>
#include <windows.h>
typedef BOOL (PASCAL *PFN_AcceptEx)(SOCKET, SOCKET, PVOID, DWORD, DWORD, DWORD, LPDWORD, LPOVERLAPPED);
typedef void (PASCAL *PFN_GetAcceptExSockaddrs)(PVOID, DWORD, DWORD, DWORD, sockaddr**, LPINT, sockaddr**, LPINT);
static FARPROC resolve_ws(const char* name)
{
    HMODULE h = GetModuleHandleA("ws2_32.dll");
    if (!h) h = LoadLibraryA("ws2_32.dll");
    return h ? GetProcAddress(h, name) : NULL;
}
extern "C" BOOL PASCAL AcceptEx(SOCKET s1, SOCKET s2, PVOID buf, DWORD len, DWORD l1, DWORD l2, LPDWORD sent, LPOVERLAPPED ov)
{
    static PFN_AcceptEx p = (PFN_AcceptEx)resolve_ws("AcceptEx");
    return p ? p(s1, s2, buf, len, l1, l2, sent, ov) : FALSE;
}
extern "C" void PASCAL GetAcceptExSockaddrs(PVOID b1, DWORD b2, DWORD b3, DWORD b4, sockaddr** s1, LPINT i1, sockaddr** s2, LPINT i2)
{
    static PFN_GetAcceptExSockaddrs p = (PFN_GetAcceptExSockaddrs)resolve_ws("GetAcceptExSockaddrs");
    if (p) p(b1, b2, b3, b4, s1, i1, s2, i2);
}

// GameSpy voice2 platform hooks (Windows impl is gvDirectSound.c, which
// needs the long-gone DirectVoice SDK header): no hardware = no devices.
extern "C" int gviHardwareStartup(void*) { return 0; }
extern "C" void gviHardwareCleanup(void) {}
extern "C" void gviHardwareThink(void) {}
extern "C" int gviHardwareListDevices(void*, int, int) { return 0; }
extern "C" void* gviHardwareNewDevice(int, int) { return 0; }

// DXErr helper referenced by the D3D9 renderer; real text is cosmetic.
extern "C" const char* WINAPI DXGetErrorString9A(long) { return "Direct3D error"; }

// cpuid64 (CryptoPP-style helper, upstream is MASM cpuid64.asm):
// in: p[0]=eax leaf, p[2]=ecx subleaf; out: eax,ebx,ecx,edx -> p[0..3].
#include <cpuid.h>
extern "C" void cpuid64(int* p)
{
    unsigned int eax = (unsigned int)p[0], ebx, ecx = (unsigned int)p[2], edx;
    __cpuid_count(eax, ecx, eax, ebx, ecx, edx);
    p[0] = (int)eax; p[1] = (int)ebx; p[2] = (int)ecx; p[3] = (int)edx;
}

#include <stdio.h>
extern "C" size_t fread_s(void* ptr, size_t, size_t elemSize, size_t count, FILE* stream)
{
    return fread(ptr, elemSize, count, stream);
}
typedef BOOL (WINAPI *PFN_GetUserProfileDirectoryW)(HANDLE, LPWSTR, LPDWORD);
extern "C" BOOL WINAPI GetUserProfileDirectoryW(HANDLE hToken, LPWSTR path, LPDWORD len)
{
    static PFN_GetUserProfileDirectoryW p = (PFN_GetUserProfileDirectoryW)resolve_ws("GetUserProfileDirectoryW");
    if (!p) { HMODULE h = LoadLibraryA("shell32.dll"); if (h) p = (PFN_GetUserProfileDirectoryW)GetProcAddress(h, "GetUserProfileDirectoryW"); }
    return p ? p(hToken, path, len) : FALSE;
}

// MSVC intrinsic used by the SDK's debug helpers.
extern "C" void* _ReturnAddress() { return __builtin_return_address(0); }
extern "C" void** _AddressOfReturnAddress() { return (void**)__builtin_frame_address(0); }

// DXSDK's DXGI.h (used by AutoDetectSpec.cpp) expands __uuidof() to
// mingw's __mingw_uuidof<T>() primary template, whose specialization
// lives in mingw's own dxgi.h. Provide it here (next dxgi.h = mingw's).
struct IDXGIFactory;
extern const GUID IID_IDXGIFactory;
template<> const GUID& __mingw_uuidof<IDXGIFactory>() { return IID_IDXGIFactory; }
