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
#ifndef WINAPI
#define WINAPI
#endif
#ifndef CALLBACK
#define CALLBACK
#endif
#ifndef DECLARE_HANDLE
#define DECLARE_HANDLE(name) struct name##__; typedef struct name##__ *name
#endif
#ifndef DECLSPEC_IMPORT
#define DECLSPEC_IMPORT
#endif
#ifndef DECLSPEC_EXPORT
#define DECLSPEC_EXPORT
#endif
// winerror.h essentials used by the DXSDK headers (d3dx9.h error codes,
// FAILED/SUCCEEDED checks throughout the renderer).
#ifndef MAKE_HRESULT
#define MAKE_HRESULT(sev, fac, code) ((HRESULT) (((unsigned long)(sev) << 31) | ((unsigned long)(fac) << 16) | ((unsigned long)(code) & 0xFFFF)))
#endif
#ifndef SUCCEEDED
#define SUCCEEDED(hr) (((HRESULT)(hr)) >= 0)
#endif
#ifndef FAILED
#define FAILED(hr) (((HRESULT)(hr)) < 0)
#endif
// windef.h qualifier macros + winerror.h result codes used by DXSDK headers
// and throughout the D3D9 renderer.
#ifndef CONST
#define CONST const
#endif
#ifndef FAR
#define FAR
#endif
#ifndef NEAR
#define NEAR
#endif
#ifndef PASCAL
#define PASCAL
#endif
#ifndef TEXT
#define TEXT(x) x
#endif
#ifndef _TEXT
#define _TEXT(x) x
#endif
#ifndef FILE_ATTRIBUTE_ARCHIVE
#define FILE_ATTRIBUTE_ARCHIVE 0x00000020
#endif
#ifndef E_ABORT
#define E_ABORT ((HRESULT)0x80004004L)
#endif
#ifndef MONITOR_DEFAULTTOPRIMARY
#define MONITOR_DEFAULTTOPRIMARY 0x00000001
#define MONITOR_DEFAULTTONEAREST 0x00000002
#endif
#ifndef S_OK
#define S_OK ((HRESULT)0L)
#endif
#ifndef S_FALSE
#define S_FALSE ((HRESULT)1L)
#endif
#ifndef E_NOTIMPL
#define E_NOTIMPL ((HRESULT)0x80004001L)
#endif
#ifndef E_FAIL
#define E_FAIL ((HRESULT)0x80004005L)
#endif
#ifndef E_INVALIDARG
#define E_INVALIDARG ((HRESULT)0x80070057L)
#endif
#ifndef E_OUTOFMEMORY
#define E_OUTOFMEMORY ((HRESULT)0x8007000EL)
#endif
#ifndef E_UNEXPECTED
#define E_UNEXPECTED ((HRESULT)0x8000FFFFL)
#endif
#ifndef SEVERITY_ERROR
#define SEVERITY_ERROR 1
#define SEVERITY_SUCCESS 0
#define SEVERITY_WARNING 2
#define FACILITY_ITF 4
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

// ---- D3D9 renderer / DXUT window & display surface (impls in WinBase.cpp)
#ifndef HMONITOR_DECLARED
#define HMONITOR_DECLARED
DECLARE_HANDLE(HMONITOR);
#endif
typedef void *HDC;
typedef void *HRGN_;
#ifndef GWL_STYLE
#define GWL_STYLE (-16)
#define GWLP_HINSTANCE (-6)
#define GWLP_WNDPROC (-4)
#define GWLP_USERDATA (-21)
#endif
#ifndef WS_VISIBLE
#define WS_VISIBLE 0x10000000L
#define WS_POPUP 0x80000000L
#define WS_OVERLAPPEDWINDOW 0x00CF0000L
#endif
#ifndef SWP_SHOWWINDOW
#define SWP_SHOWWINDOW 0x0040
#define SWP_NOSIZE 0x0001
#define SWP_NOMOVE 0x0002
#define SWP_NOZORDER 0x0004
#endif
#ifndef SM_CXSCREEN
#define SM_CXSCREEN 0
#define SM_CYSCREEN 1
#define SM_CXDLGFRAME 7
#define SM_CYDLGFRAME 8
#define SM_CYCAPTION 4
#define SM_CXFULLSCREEN 16
#define SM_CYFULLSCREEN 17
#endif
typedef struct tagMSG
{
    void *hwnd;
    unsigned int message;
    unsigned long long wParam;
    long long lParam;
    unsigned long time;
    POINT pt;
} MSG, *LPMSG;
#ifndef PM_REMOVE
#define PM_REMOVE 0x0001
#define PM_NOREMOVE 0x0000
#endif
int SetWindowLongA(void *hwnd, int nIndex, long dwNewLong);
int SetWindowLongW(void *hwnd, int nIndex, long dwNewLong);
long GetWindowLongA(void *hwnd, int nIndex);
long GetWindowLongW(void *hwnd, int nIndex);
long SetWindowLongPtrA(void *hwnd, int nIndex, long dwNewLong);
long SetWindowLongPtrW(void *hwnd, int nIndex, long dwNewLong);
long GetWindowLongPtrA(void *hwnd, int nIndex);
long GetWindowLongPtrW(void *hwnd, int nIndex);
int SetWindowPos(void *hwnd, void *hwndInsertAfter, int x, int y, int cx, int cy, unsigned int uFlags);
int GetSystemMetrics(int nIndex);
int GetClientRect(void *hwnd, void *lpRect);
int GetWindowRect(void *hwnd, void *lpRect);
int ClientToScreen(void *hwnd, void *lpPoint);
int ShowWindow(void *hwnd, int nCmdShow);
int IsWindow(void *hwnd);
int PeekMessageA(void *lpMsg, void *hwnd, unsigned int wMsgFilterMin, unsigned int wMsgFilterMax, unsigned int wRemoveMsg);
int PeekMessageW(void *lpMsg, void *hwnd, unsigned int wMsgFilterMin, unsigned int wMsgFilterMax, unsigned int wRemoveMsg);
int TranslateMessage(const void *lpMsg);
long DispatchMessageA(const void *lpMsg);
long DispatchMessageW(const void *lpMsg);
void PostQuitMessage(int nExitCode);
void *LoadLibraryA(const char *lpLibFileName);
void *LoadLibraryW(const void *lpLibFileName);
void *GetProcAddress(void *hModule, const char *lpProcName);
int GetWindowTextA(void *hwnd, char *lpString, int nMaxCount);
int GetWindowTextW(void *hwnd, void *lpString, int nMaxCount);
int GetWindowTextLengthA(void *hwnd);
int GetWindowTextLengthW(void *hwnd);
void *MonitorFromWindow(void *hwnd, unsigned long dwFlags);
typedef struct tagMONITORINFO
{
    unsigned long cbSize;
    RECT rcMonitor;
    RECT rcWork;
    unsigned long dwFlags;
} MONITORINFO, *LPMONITORINFO;
typedef struct tagMONITORINFOEXA
{
    MONITORINFO info;
    CHAR szDevice[32];
} MONITORINFOEXA, *LPMONITORINFOEXA;
typedef struct tagMONITORINFOEXW
{
    MONITORINFO info;
    unsigned short szDevice[32];
} MONITORINFOEXW, *LPMONITORINFOEXW;
#ifndef MONITORINFOF_PRIMARY
#define MONITORINFOF_PRIMARY 0x00000001
#define MONITOR_DEFAULTTOPRIMARY 0x00000001
#define MONITOR_DEFAULTTONEAREST 0x00000002
#define MONITOR_DEFAULTTONULL 0x00000000
#endif
typedef int (CALLBACK *MONITORENUMPROC)(HMONITOR, HDC, void *, long);
int EnumDisplayMonitors(HDC hdc, const void *lprcClip, MONITORENUMPROC lpfnEnum, long dwData);
int GetMonitorInfoA(HMONITOR hMonitor, MONITORINFO *lpmi);
int GetMonitorInfoW(HMONITOR hMonitor, MONITORINFO *lpmi);
HMONITOR DXUTMonitorFromWindow(HWND hWnd, DWORD dwFlags);
HMONITOR DXUTMonitorFromRect(const void *lprcScreenCoords, DWORD dwFlags);
int DXUTGetMonitorInfo(HMONITOR hMonitor, MONITORINFO *lpMonitorInfo);
void DXUTGetDesktopResolution(unsigned int AdapterOrdinal, unsigned int *pWidth, unsigned int *pHeight);
void *GetModuleHandleA(const char *lpModuleName);
void *GetModuleHandleW(const void *lpModuleName);
#define HWND_TOPMOST ((void *)(long)-1)
#define HWND_NOTOPMOST ((void *)(long)-2)
#define ENUM_CURRENT_SETTINGS ((unsigned long)-1)
#define DISP_CHANGE_SUCCESSFUL 0
typedef struct tagDEVMODEA
{
    CHAR dmDeviceName[32];
    WORD dmSpecVersion;
    WORD dmDriverVersion;
    WORD dmSize;
    WORD dmDriverExtra;
    DWORD dmFields;
    LONG dmPositionX;
    LONG dmPositionY;
    DWORD dmDisplayOrientation;
    DWORD dmDisplayFixedOutput;
    short dmColor;
    short dmDuplex;
    short dmYResolution;
    short dmTTOption;
    short dmCollate;
    BYTE dmFormName[32];
    WORD dmLogPixels;
    DWORD dmBitsPerPel;
    DWORD dmPelsWidth;
    DWORD dmPelsHeight;
    DWORD dmDisplayFlags;
    DWORD dmDisplayFrequency;
    DWORD dmICMMethod;
    DWORD dmICMIntent;
    DWORD dmMediaType;
    DWORD dmDitherType;
    DWORD dmReserved1;
    DWORD dmReserved2;
    DWORD dmPanningWidth;
    DWORD dmPanningHeight;
} DEVMODEA, *PDEVMODEA, *LPDEVMODEA;
typedef struct tagDEVMODEW
{
    unsigned short dmDeviceName[32];
    WORD dmSpecVersion;
    WORD dmDriverVersion;
    WORD dmSize;
    WORD dmDriverExtra;
    DWORD dmFields;
    LONG dmPositionX;
    LONG dmPositionY;
    DWORD dmDisplayOrientation;
    DWORD dmDisplayFixedOutput;
    short dmColor;
    short dmDuplex;
    short dmYResolution;
    short dmTTOption;
    short dmCollate;
    unsigned short dmFormName[32];
    WORD dmLogPixels;
    DWORD dmBitsPerPel;
    DWORD dmPelsWidth;
    DWORD dmPelsHeight;
    DWORD dmDisplayFlags;
    DWORD dmDisplayFrequency;
    DWORD dmICMMethod;
    DWORD dmICMIntent;
    DWORD dmMediaType;
    DWORD dmDitherType;
    DWORD dmReserved1;
    DWORD dmReserved2;
    DWORD dmPanningWidth;
    DWORD dmPanningHeight;
} DEVMODEW, *PDEVMODEW, *LPDEVMODEW;
typedef DEVMODEW DEVMODE;
int EnumDisplaySettingsA(const char *lpszDeviceName, unsigned long iModeNum, DEVMODEA *lpDevMode);
int EnumDisplaySettingsW(const void *lpszDeviceName, unsigned long iModeNum, DEVMODEW *lpDevMode);
int ChangeDisplaySettingsExA(const char *lpszDeviceName, DEVMODEA *lpDevMode, void *hwnd, unsigned long dwflags, void *lpParam);
int ChangeDisplaySettingsExW(const void *lpszDeviceName, DEVMODEW *lpDevMode, void *hwnd, unsigned long dwflags, void *lpParam);
int MultiByteToWideChar(unsigned int CodePage, unsigned long dwFlags, const char *lpMultiByteStr, int cbMultiByte, void *lpWideCharStr, int cchWideChar);
int WideCharToMultiByte(unsigned int CodePage, unsigned long dwFlags, const void *lpWideCharStr, int cchWideChar, char *lpMultiByteStr, int cbMultiByte, const char *lpDefaultChar, void *lpUsedDefaultChar);
long StringCchCopyA(char *pszDest, size_t cchDest, const char *pszSrc);
long StringCchCatA(char *pszDest, size_t cchDest, const char *pszSrc);
long StringCchPrintfA(char *pszDest, size_t cchDest, const char *pszFormat, ...);
long StringCchCopyW(void *pszDest, size_t cchDest, const void *pszSrc);
long StringCchCatW(void *pszDest, size_t cchDest, const void *pszSrc);
long StringCchPrintfW(void *pszDest, size_t cchDest, const void *pszFormat, ...);
#ifndef ES_CONTINUOUS
#define ES_CONTINUOUS 0x80000000
#define ES_SYSTEM_REQUIRED 0x00000001
#define ES_DISPLAY_REQUIRED 0x00000002
#define ES_AWAYMODE_REQUIRED 0x00000040
#define CP_ACP 0
#define ENUM_REGISTRY_SETTINGS ((unsigned long)-2)
#define WPF_RESTORETOMAXIMIZED 0x0002
typedef struct tagWINDOWPLACEMENT
{
    unsigned int length;
    unsigned int flags;
    unsigned int showCmd;
    struct tagPOINT2 { long x; long y; } ptMinPosition;
    struct tagPOINT3 { long x; long y; } ptMaxPosition;
    RECT rcNormalPosition;
} WINDOWPLACEMENT, *PWINDOWPLACEMENT, *LPWINDOWPLACEMENT;
unsigned long SetThreadExecutionState(unsigned long esFlags);
int IsIconic(void *hwnd);
int GetWindowPlacement(void *hwnd, WINDOWPLACEMENT *lpwndpl);
int SetWindowPlacement(void *hwnd, const WINDOWPLACEMENT *lpwndpl);
#endif
#ifndef SW_RESTORE
#define SW_RESTORE 9
#define SW_SHOW 5
#define SW_SHOWNORMAL 1
#define SW_HIDE 0
#define SW_MINIMIZE 6
#define SW_SHOWMAXIMIZED 3
#define WS_SYSMENU 0x00080000L
#define WS_MINIMIZE 0x20000000L
#define WS_MAXIMIZEBOX 0x00010000L
#define WS_THICKFRAME 0x00040000L
#define WS_OVERLAPPED 0x00000000L
#define SetWindowLong SetWindowLongW
#define GetWindowLong GetWindowLongW
#define SetWindowLongPtr SetWindowLongPtrW
#define GetWindowLongPtr GetWindowLongPtrW
#endif
#ifndef WS_MAXIMIZE
#define WS_MAXIMIZE 0x01000000L
#define SW_SHOWMINIMIZED 2
#define SWP_NOREDRAW 0x0008
#endif
int _wtoi(const void *str);
int _wcsnicmp(const void *s1, const void *s2, size_t n);
void *GetDesktopWindow(void);
#ifndef LoadLibrary
#define LoadLibrary LoadLibraryA
#define PeekMessage PeekMessageA
#define DispatchMessage DispatchMessageA
#define GetModuleHandle GetModuleHandleA
#define EnumDisplaySettings EnumDisplaySettingsW
#define ChangeDisplaySettingsEx ChangeDisplaySettingsExW
#endif
#ifndef UNREFERENCED_PARAMETER
#define UNREFERENCED_PARAMETER(x) ((void)(x))
#endif
#ifndef IID_IDirect3D9_DEFINED
#define IID_IDirect3D9_DEFINED 1
#ifdef DEFINE_GUID
DEFINE_GUID(IID_IDirect3D9, 0x81BDCBCA, 0x64D4, 0x426D, 0xAE, 0x8D, 0xAD, 0x1, 0x47, 0xF4, 0x27, 0x5C);
DEFINE_GUID(IID_IDirect3DDevice9, 0xd0223b96, 0xbf7a, 0x43fd, 0x92, 0xbd, 0xa4, 0x3b, 0xd, 0x82, 0xb9, 0xeb);
DEFINE_GUID(IID_IDirect3DResource9, 0x5eec05d, 0x8f7d, 0x4362, 0xb9, 0x99, 0xd1, 0xba, 0xf3, 0x57, 0xc7, 0x4);
DEFINE_GUID(IID_IDirect3DVertexBuffer9, 0xb64bb1b5, 0xfd70, 0x4df6, 0xbf, 0x91, 0x19, 0xd0, 0xa1, 0x24, 0x55, 0xe3);
DEFINE_GUID(IID_IDirect3DVolume9, 0x24f416e6, 0x1f67, 0x4aa7, 0xb8, 0x8e, 0xd3, 0x3f, 0x6f, 0x31, 0x28, 0xa1);
DEFINE_GUID(IID_IDirect3DSwapChain9, 0x794950f2, 0xadfc, 0x458a, 0x90, 0x5e, 0x10, 0xa1, 0xb, 0xb, 0x50, 0x3b);
DEFINE_GUID(IID_IDirect3DSurface9, 0xcfbaf3a, 0x9ff6, 0x429a, 0x99, 0xb3, 0xa2, 0x79, 0x6a, 0xf8, 0xb8, 0x9b);
DEFINE_GUID(IID_IDirect3DIndexBuffer9, 0x7c9dd65e, 0xd3f7, 0x4529, 0xac, 0xee, 0x78, 0x58, 0x30, 0xac, 0xde, 0x35);
DEFINE_GUID(IID_IDirect3DBaseTexture9, 0x580ca87e, 0x1d3c, 0x4d54, 0x99, 0x1d, 0xb7, 0xd3, 0xe3, 0xc2, 0x98, 0xce);
DEFINE_GUID(IID_IDirect3DTexture9, 0x85c31227, 0x3de5, 0x4f00, 0x9b, 0x3a, 0xf1, 0x1a, 0xc3, 0x8c, 0x18, 0xb5);
DEFINE_GUID(IID_IDirect3DCubeTexture9, 0xfff32f81, 0xd953, 0x473a, 0x92, 0x23, 0x93, 0xd6, 0x52, 0xab, 0xa9, 0x3f);
DEFINE_GUID(IID_IDirect3DVolumeTexture9, 0x2518526c, 0xe789, 0x4111, 0xa7, 0xb9, 0x47, 0xef, 0x32, 0x8d, 0x13, 0xe6);
#endif
#endif
int lstrlenW(const void *lpString);
int lstrlenA(const char *lpString);
int IsZoomed(void *hwnd);
int IsWindowVisible(void *hwnd);
wchar_t *GetCommandLineW(void); // compat: Windows-accurate LPWSTR return (was const void*)
wchar_t **CommandLineToArgvW(const wchar_t *lpCmdLine, int *pNumArgs);
int AdjustWindowRect(void *lpRect, unsigned long dwStyle, int bMenu);
