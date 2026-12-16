#pragma once
#include <specstrings.h>
#include <string.h>
#include <stdio.h>
#include <stddef.h>
#include <stdarg.h>
#if defined(__cplusplus)
template<size_t N> inline errno_t strcpy_s(char (&dest)[N], const char* src) { return strcpy_s(dest, N, src); }
template<size_t N> inline errno_t strcat_s(char (&dest)[N], const char* src) { return strcat_s(dest, N, src); }
template<size_t N> inline errno_t strcpy_s(wchar_t (&dest)[N], const wchar_t* src) { return strcpy_s(dest, N, src); }
template<size_t N> inline errno_t strcat_s(wchar_t (&dest)[N], const wchar_t* src) { return strcat_s(dest, N, src); }
template<size_t N> inline int vsprintf_s(char (&dest)[N], const char* fmt, va_list ap) { return vsprintf_s(dest, N, fmt, ap); }
template<size_t N> inline int _vsnprintf_s(char (&dest)[N], size_t n, const char* fmt, va_list ap) { return _vsnprintf_s(dest, N, n, fmt, ap); }
#endif
