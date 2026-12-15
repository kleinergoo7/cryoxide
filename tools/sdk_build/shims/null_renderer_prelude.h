#pragma once
// RenderDll/Common prelude: module StdAfx first (defines __cdecl etc. via
// platform.h), then dxtlib.h at global scope. Renderer.cpp includes
// dxtlib.h mid-function relying on the MSVC PCH having included it at
// global scope already; pre-including it here reproduces that ordering.
#define eCryModule eCryM_Render
#include "CryEngine/RenderDll/StdAfx.h"
#include "dxtlib.h"

#ifndef FILE_ATTRIBUTE_ARCHIVE
#define FILE_ATTRIBUTE_ARCHIVE 0x00000020
#endif
