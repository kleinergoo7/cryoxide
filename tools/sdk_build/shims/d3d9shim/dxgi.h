#pragma once
// Empty DXGI shim for the DIRECT3D9 renderer build: RenderDll/StdAfx.h
// includes dxgi.h/d3d10.h/d3dx10.h unconditionally in its DIRECT3D9 branch,
// but the D3D9 renderer does not use DXGI/D3D10 APIs (those types are only
// needed by the excluded DXPS/D3D10 code paths). The SDK's DXSDK subset
// ships no dxgi.h.
