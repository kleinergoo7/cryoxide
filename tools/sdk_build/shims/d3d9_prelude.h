#pragma once
// D3D9 renderer prelude (force-included before XRenderD3D9/Common-D3D9 TUs,
// after sdkprobe/winbase.h).
//
// Uses the DXSDK headers shipped in the SDK tree (SDKs/DXSDK/Include) —
// the headers CE2 was written against — instead of Wine's windows.h stack.
// The DXSDK d3d9.h/d3dx9*.h are nearly self-contained: they need only
// <objbase.h> (provided by shims/d3d9shim/objbase.h, minimal COM macros)
// and <windows.h> (provided by shims/windows.h), both resolved by include
// order in the builder config (d3d9shim first, then DXSDK/Include, then
// the SDK probe dir). SDK platform types come from RenderDll/StdAfx.h
// (platform.h) exactly as in the NULL-renderer build; no Wine headers and
// no WIN32/WIN64 macro leakage (the failure mode of the Wine route:
// windef defining WIN64 flips SDK platform.h onto MSVC branches).
// windef.h scalar typedefs the DXSDK headers (d3d9types.h) use but the SDK
// platform headers do not provide. Spellings match windef.h exactly, so
// any later duplicate typedef in SDK headers is to the identical type.
typedef int INT, *PINT, *LPINT;
typedef float FLOAT, *PFLOAT;
typedef signed short SHORT, *PSHORT;
typedef unsigned short USHORT, *PUSHORT;
typedef char CHAR, *PCHAR;
typedef unsigned char UCHAR, *PUCHAR;
typedef double DOUBLE, *PDOUBLE;
typedef const void *LPCVOID;
typedef struct tagPALETTEENTRY
{
    BYTE peRed;
    BYTE peGreen;
    BYTE peBlue;
    BYTE peFlags;
} PALETTEENTRY, *PPALETTEENTRY, *LPPALETTEENTRY;
// windef core geometry/filetime types (identical layouts to the SDK
// wrapper's; CRY_D3D9_PRELUDE_TYPES guards the SDK copies out).
#define CRY_D3D9_PRELUDE_TYPES 1
typedef struct tagRECT
{
    LONG left;
    LONG top;
    LONG right;
    LONG bottom;
} RECT, *PRECT, *NPRECT, *LPRECT;
typedef struct tagPOINT
{
    LONG x;
    LONG y;
} POINT, *PPOINT, *NPPOINT, *LPPOINT;
typedef void *HRGN;
typedef struct tagRDHRECT_STRUCT
{
    LONG x1;
    LONG y1;
    LONG x2;
    LONG y2;
} RDHRECT;
typedef struct tagRGNDATA
{
    HRGN rgn;
    DWORD rdwSize;
    DWORD iType;
    DWORD nCount;
    DWORD nRgnSize;
    RECT rcBound;
} RGNDATA, *PRGNDATA, *NPRGNDATA, *LPRGNDATA;
#ifndef _FILETIME_
#define _FILETIME_
typedef struct _FILETIME
{
    DWORD dwLowDateTime;
    DWORD dwHighDateTime;
} FILETIME, *PFILETIME, *LPFILETIME;
#endif
typedef struct _SYSTEMTIME
{
    WORD wYear;
    WORD wMonth;
    WORD wDayOfWeek;
    WORD wDay;
    WORD wHour;
    WORD wMinute;
    WORD wSecond;
    WORD wMilliseconds;
} SYSTEMTIME, *PSYSTEMTIME, *LPSYSTEMTIME;
typedef struct _TIME_FIELDS
{
    short Year;
    short Month;
    short Day;
    short Hour;
    short Minute;
    short Second;
    short Milliseconds;
    short Weekday;
} TIME_FIELDS, *PTIME_FIELDS;
typedef struct _LUID
{
    DWORD LowPart;
    LONG HighPart;
} LUID, *PLUID;
typedef unsigned int UINT32, *PUINT32;
typedef DWORD *PDWORD;
typedef BYTE *LPBYTE;
typedef struct tagLOGFONTA
{
    LONG lfHeight;
    LONG lfWidth;
    LONG lfEscapement;
    LONG lfOrientation;
    LONG lfWeight;
    BYTE lfItalic;
    BYTE lfUnderline;
    BYTE lfStrikeOut;
    BYTE lfCharSet;
    BYTE lfOutPrecision;
    BYTE lfClipPrecision;
    BYTE lfQuality;
    BYTE lfPitchAndFamily;
    CHAR lfFaceName[32];
} LOGFONTA, *PLOGFONTA, *LPLOGFONTA;
#define LF_FACESIZE 32
typedef struct tagGLYPHMETRICSFLOAT
{
    FLOAT gmfBlackBoxX;
    FLOAT gmfBlackBoxY;
    FLOAT gmfptGlyphOriginX;
    FLOAT gmfptGlyphOriginY;
    FLOAT gmfCellIncX;
    FLOAT gmfCellIncY;
} GLYPHMETRICSFLOAT, *PGLYPHMETRICSFLOAT, *LPGLYPHMETRICSFLOAT;
typedef struct _GUID *LPGUID;
typedef struct tagTEXTMETRICA
{
    LONG tmHeight;
    LONG tmAscent;
    LONG tmDescent;
    LONG tmInternalLeading;
    LONG tmExternalLeading;
    LONG tmAveCharWidth;
    LONG tmMaxCharWidth;
    LONG tmWeight;
    LONG tmOverhang;
    LONG tmDigitizedAspectX;
    LONG tmDigitizedAspectY;
    CHAR tmFirstChar;
    CHAR tmLastChar;
    CHAR tmDefaultChar;
    BYTE tmBreakChar;
    BYTE tmItalic;
    BYTE tmUnderlined;
    BYTE tmStruckOut;
    BYTE tmPitchAndFamily;
    BYTE tmCharSet;
} TEXTMETRICA, *PTEXTMETRICA, *LPTEXTMETRICA;
typedef struct tagTEXTMETRICW
{
    LONG tmHeight;
    LONG tmAscent;
    LONG tmDescent;
    LONG tmInternalLeading;
    LONG tmExternalLeading;
    LONG tmAveCharWidth;
    LONG tmMaxCharWidth;
    LONG tmWeight;
    LONG tmOverhang;
    LONG tmDigitizedAspectX;
    LONG tmDigitizedAspectY;
    unsigned short tmFirstChar;
    unsigned short tmLastChar;
    unsigned short tmDefaultChar;
    BYTE tmBreakChar;
    BYTE tmItalic;
    BYTE tmUnderlined;
    BYTE tmStruckOut;
    BYTE tmPitchAndFamily;
    BYTE tmCharSet;
} TEXTMETRICW, *PTEXTMETRICW, *LPTEXTMETRICW;

// DXSDK headers use the MSVC `interface` keyword (typedef interface IX IX;).
// No renderer TU uses `interface` as an identifier (verified by grep), so
// mapping it to `struct` for the TU is safe.
#ifndef interface
#define interface struct
#endif
// Standalone consumers (e.g. tests/sdl3_dxvk_gate.cpp) define
// D3D9_PRELUDE_STANDALONE to get the type declarations without the
// whole renderer StdAfx.
#ifndef D3D9_PRELUDE_STANDALONE
#include "CryEngine/RenderDll/StdAfx.h"
#include <d3dx9.h>
#endif
