#pragma once
// Minimal COM base for the DXSDK headers (d3d9.h/d3dx9*.h) on the Linux
// SDK build. The DXSDK Include dir ships no objbase.h (only rpcsal.h);
// MSVC's objbase.h would pull in the whole windows.h RPC stack. Only the
// interface machinery the D3D9/D3DX headers actually use is provided:
// GUID, IUnknown, and the DECLARE_INTERFACE_/STDMETHOD macro family.
// Vtable layouts are the standard COM ones (verified against DXVK in
// Phase A via successful CreateDevice through the same declarations).
#ifndef _D3D9SHIM_OBJBASE_H_
#define _D3D9SHIM_OBJBASE_H_

#ifndef GUID_DEFINED
#define GUID_DEFINED
typedef struct _GUID
{
    unsigned long Data1;
    unsigned short Data2;
    unsigned short Data3;
    unsigned char Data4[8];
} GUID;
#endif

typedef GUID IID;
typedef GUID CLSID;

#ifdef __cplusplus
typedef const GUID &REFGUID;
typedef const GUID &REFIID;
typedef const GUID &REFCLSID;
#else
typedef const GUID *REFGUID;
typedef const GUID *REFIID;
typedef const GUID *REFCLSID;
#endif

#ifndef WINAPI
#define WINAPI
#endif
#ifndef STDAPICALLTYPE
#define STDAPICALLTYPE WINAPI
#endif
#ifndef STDMETHODCALLTYPE
#define STDMETHODCALLTYPE STDAPICALLTYPE
#endif
#ifndef STDAPI
#define STDAPI HRESULT STDAPICALLTYPE
#endif
#ifndef STDAPI_
#define STDAPI_(type) type STDAPICALLTYPE
#endif
#ifndef STDMETHODCALLTYPE
#define STDMETHODCALLTYPE STDMETHODCALLTYPE
#endif
#ifndef STDMETHOD
#define STDMETHOD(type) virtual HRESULT STDMETHODCALLTYPE type
#endif
#ifndef STDMETHOD_
#define STDMETHOD_(type, name) virtual type STDMETHODCALLTYPE name
#endif
#ifndef STDMETHODIMP
#define STDMETHODIMP HRESULT STDMETHODCALLTYPE
#endif
#ifndef STDMETHODIMP_
#define STDMETHODIMP_(type, name) type STDMETHODCALLTYPE name
#endif
#ifndef PURE
#define PURE = 0
#endif
#ifndef THIS_
#define THIS_
#endif
#ifndef THIS
#define THIS void
#endif
#ifndef MIDL_INTERFACE
#define MIDL_INTERFACE(x)
#endif
#ifndef DECLARE_INTERFACE_
#define DECLARE_INTERFACE_(name, base) struct name : public base
#endif
#ifndef DECLARE_INTERFACE
#define DECLARE_INTERFACE(name) DECLARE_INTERFACE_(name, IUnknown)
#endif

#define DEFINE_GUID(name, l, w1, w2, b1, b2, b3, b4, b5, b6, b7, b8) \
    static const GUID name = { l, w1, w2, { b1, b2, b3, b4, b5, b6, b7, b8 } }

#ifndef _D3D9SHIM_IUNKNOWN_DEFINED
#define _D3D9SHIM_IUNKNOWN_DEFINED
struct IUnknown
{
    STDMETHOD(QueryInterface)(REFIID riid, void **ppvObj) PURE;
    STDMETHOD_(ULONG, AddRef)() PURE;
    STDMETHOD_(ULONG, Release)() PURE;
};
typedef IUnknown *LPUNKNOWN;
#endif

// IStream is referenced (as a pointer type only) by d3dx9mesh.h function
// declarations; the renderer never calls IStream methods through D3DX.
struct IStream;
typedef IStream *LPSTREAM;

#endif // _D3D9SHIM_OBJBASE_H_
