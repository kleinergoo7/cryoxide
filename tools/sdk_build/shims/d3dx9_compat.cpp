// Native D3DX9 compatibility layer for the CryENGINE2 Linux D3D9 renderer.
//
// Implements the runtime surface the XRenderD3D9 TUs actually call:
// shader constant-table parsing (CTAB), HLSL compile/disassemble stubs,
// texture creation forwarding, surface load/convert (incl. DXT decode),
// mip filtering, procedural fills, float16 conversion and ortho matrix.
//
// Compiled with the same force-includes as the other D3D9 renderer TUs
// (winbase.h + d3d9_prelude.h, which pulls in DXSDK d3dx9.h).  All free
// functions use the exact signatures from d3dx9tex.h / d3dx9shader.h /
// d3dx9core.h / d3dx9math.h / d3dx9mesh.h.

#include <string.h>
#include <time.h>
#include <stdio.h>
#include <vector>
#include <stdlib.h>
#include <math.h>
#include "vkd3d_shader.h" // upstream vkd3d HLSL->SM1-3 bytecode compiler
#include <string>

#ifndef E_NOINTERFACE
#define E_NOINTERFACE ((HRESULT)0x80004002L)
#endif
#ifndef D3DERR_INVALIDCALL
#define D3DERR_INVALIDCALL ((HRESULT)0x8876086CL)
#endif

// ============================================================================
// Small utilities
// ============================================================================

static float dx9c_Clamp01(float v)
{
    if (!(v == v)) return 0.0f; // NaN-safe
    if (v < 0.0f) return 0.0f;
    if (v > 1.0f) return 1.0f;
    return v;
}

static unsigned dx9c_ToUNorm(float v, unsigned maxv)
{
    float c;
    if (!(v == v)) return 0;
    c = dx9c_Clamp01(v) * (float)maxv;
    return (unsigned)(c + 0.5f);
}

static float dx9c_FromUNorm(unsigned v, unsigned maxv)
{
    return maxv ? (float)v / (float)maxv : 0.0f;
}

static unsigned short dx9c_Rd16(const unsigned char *p)
{
    unsigned short v;
    memcpy(&v, p, 2);
    return v;
}

static unsigned int dx9c_Rd32(const unsigned char *p)
{
    unsigned int v;
    memcpy(&v, p, 4);
    return v;
}

static void dx9c_Wr16(unsigned char *p, unsigned short v) { memcpy(p, &v, 2); }
static void dx9c_Wr32(unsigned char *p, unsigned int v) { memcpy(p, &v, 4); }

static float dx9c_Lum(float r, float g, float b)
{
    return 0.299f * r + 0.587f * g + 0.114f * b;
}

static int dx9c_ClampInt(int v, int lo, int hi)
{
    if (v < lo) return lo;
    if (v > hi) return hi;
    return v;
}

// IID_IUnknown {00000000-0000-0000-C000-000000000046}
static const GUID dx9c_IID_IUnknown =
    { 0x00000000, 0x0000, 0x0000, { 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46 } };

static BOOL dx9c_GuidEq(REFGUID a, REFGUID b)
{
    return memcmp(&a, &b, sizeof(GUID)) == 0 ? TRUE : FALSE;
}

// ============================================================================
// ID3DXBuffer
// ============================================================================

class CD3DXBuffer : public ID3DXBuffer
{
public:
    CD3DXBuffer(const void *pData, DWORD size)
        : m_Ref(1), m_pData(NULL), m_Size(0)
    {
        if (size)
        {
            // Pad by 16 zero bytes: token walkers may peek a few DWORDs past
            // the nominal end (post-END comment scan); keep that in-bounds
            // for buffers we own. GetBufferSize() still reports `size`.
            m_pData = (unsigned char *)malloc((size_t)size + 16);
            if (m_pData)
            {
                m_Size = size;
                if (pData) memcpy(m_pData, pData, size);
                else memset(m_pData, 0, size);
                memset(m_pData + size, 0, 16);
            }
        }
    }
    ~CD3DXBuffer()
    {
        if (m_pData) free(m_pData);
    }

    STDMETHOD(QueryInterface)(REFIID riid, LPVOID *ppvObj)
    {
        if (!ppvObj) return E_INVALIDARG;
        *ppvObj = NULL;
        if (dx9c_GuidEq(riid, dx9c_IID_IUnknown) || dx9c_GuidEq(riid, IID_ID3DXBuffer))
        {
            *ppvObj = (LPVOID)this;
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }
    STDMETHOD_(ULONG, AddRef)()
    {
        return (ULONG)__sync_add_and_fetch(&m_Ref, 1);
    }
    STDMETHOD_(ULONG, Release)()
    {
        long r = __sync_sub_and_fetch(&m_Ref, 1);
        if (r <= 0)
        {
            delete this;
            return 0;
        }
        return (ULONG)r;
    }
    STDMETHOD_(LPVOID, GetBufferPointer)()
    {
        return (LPVOID)m_pData;
    }
    STDMETHOD_(DWORD, GetBufferSize)()
    {
        return m_Size;
    }

private:
    long m_Ref;
    unsigned char *m_pData;
    DWORD m_Size;
};

static HRESULT dx9c_MakeBuffer(const void *pData, DWORD size, LPD3DXBUFFER *ppOut)
{
    CD3DXBuffer *p;
    if (!ppOut) return E_INVALIDARG;
    *ppOut = NULL;
    p = new CD3DXBuffer(pData, size);
    if (!p) return E_OUTOFMEMORY;
    if (size && !p->GetBufferPointer())
    {
        p->Release();
        return E_OUTOFMEMORY;
    }
    *ppOut = p;
    return S_OK;
}

static HRESULT dx9c_MakeTextBuffer(const char *text, LPD3DXBUFFER *ppOut)
{
    // Always NUL-terminated (callers may scan the buffer as a C string).
    DWORD len = text ? (DWORD)strlen(text) : 0;
    if (!ppOut) return E_INVALIDARG;
    *ppOut = NULL;
    {
        CD3DXBuffer *p = new CD3DXBuffer(NULL, len + 1);
        unsigned char *d;
        if (!p) return E_OUTOFMEMORY;
        d = (unsigned char *)p->GetBufferPointer();
        if (!d) { p->Release(); return E_OUTOFMEMORY; }
        if (len) memcpy(d, text, len);
        d[len] = 0;
        *ppOut = p;
        return S_OK;
    }
}

// ============================================================================
// Shader token-stream walking (version token, comment chunks, END)
// ============================================================================

// Comment chunk: DWORD token ((lenDwords << 16) | 0xFFFE), then `len`
// DWORDs of data whose first DWORD is the FourCC.  len includes the FourCC.
static BOOL dx9c_IsCommentToken(DWORD tok) { return (tok & 0xFFFFu) == 0xFFFEu; }
static DWORD dx9c_CommentLenDwords(DWORD tok) { return (tok >> 16) & 0xFFFFu; }

// Walk tokens starting after the version token.  Invokes the callback for
// every comment chunk (data = pointer just past the FourCC, size excludes
// FourCC).  Returns TRUE if a valid END token was reached.
typedef BOOL (*dx9c_CommentCB)(LPVOID ctx, DWORD fourcc, const BYTE *pData, DWORD dataBytes);

static BOOL dx9c_WalkShaderComments(const DWORD *pFunction, dx9c_CommentCB cb, LPVOID ctx)
{
    BOOL seenEnd = FALSE;
    if (!pFunction) return FALSE;
    {
        UINT idx = 1; // DWORD index just after version token
        int iter = 0;
        while (++iter < 0x400000)
        {
            DWORD tok = pFunction[idx];
            DWORD opcode = tok & 0xFFFFu;
            if (dx9c_IsCommentToken(tok))
            {
                DWORD len = dx9c_CommentLenDwords(tok);
                if (len < 1) return seenEnd;
                if (cb)
                {
                    DWORD fourcc = pFunction[idx + 1];
                    const BYTE *pData = (const BYTE *)&pFunction[idx + 2];
                    DWORD dataBytes = (len - 1) * 4;
                    if (!cb(ctx, fourcc, pData, dataBytes))
                        return seenEnd; // callback found its match; stop
                }
                idx += 1 + len;
                continue;
            }
            if (opcode == 0xFFFFu) // D3DSIO_END
            {
                seenEnd = TRUE;
                idx += 1;
                // Comments may also follow END; walk continues and any
                // non-comment token (or nonsense length) stops us.
                continue;
            }
            if (seenEnd) return TRUE;
            {
                DWORD instLen = (tok >> 24) & 0x0Fu; // D3DSI_INSTLENGTH_MASK
                if (instLen == 0 && opcode != 0) return seenEnd;
                idx += 1 + instLen;
            }
        }
    }
    return seenEnd;
}

struct dx9c_FindCommentCtx
{
    DWORD fourcc;
    const BYTE *pData;
    DWORD dataBytes;
    BOOL found;
};

static BOOL dx9c_FindCommentCB(LPVOID ctx, DWORD fourcc, const BYTE *pData, DWORD dataBytes)
{
    dx9c_FindCommentCtx *c = (dx9c_FindCommentCtx *)ctx;
    if (fourcc == c->fourcc && !c->found)
    {
        c->pData = pData;
        c->dataBytes = dataBytes;
        c->found = TRUE;
        return FALSE; // stop: match located (avoids post-END peek)
    }
    return TRUE;
}

// Validate a candidate CTAB block (points at D3DXSHADER_CONSTANTTABLE).
static BOOL dx9c_ValidateCTAB(const BYTE *base, DWORD blockBytes)
{
    const D3DXSHADER_CONSTANTTABLE *ct;
    DWORD i;
    if (!base || blockBytes < sizeof(D3DXSHADER_CONSTANTTABLE)) return FALSE;
    ct = (const D3DXSHADER_CONSTANTTABLE *)base;
    if (ct->Size < sizeof(D3DXSHADER_CONSTANTTABLE)) return FALSE;
    if (ct->Constants > 4096) return FALSE;
    if (ct->ConstantInfo == 0) return ct->Constants == 0;
    if (ct->ConstantInfo > blockBytes) return FALSE;
    if (ct->ConstantInfo + ct->Constants * sizeof(D3DXSHADER_CONSTANTINFO) > blockBytes) return FALSE;
    if (ct->Creator && ct->Creator < blockBytes)
    {
        if (!memchr(base + ct->Creator, 0, blockBytes - ct->Creator)) return FALSE;
    }
    for (i = 0; i < ct->Constants; i++)
    {
        const D3DXSHADER_CONSTANTINFO *ci =
            (const D3DXSHADER_CONSTANTINFO *)(base + ct->ConstantInfo + i * sizeof(D3DXSHADER_CONSTANTINFO));
        const D3DXSHADER_TYPEINFO *ti;
        if (ci->Name >= blockBytes) return FALSE;
        if (!memchr(base + ci->Name, 0, blockBytes - ci->Name)) return FALSE;
        if (ci->RegisterSet > D3DXRS_SAMPLER) return FALSE;
        if (ci->TypeInfo == 0 || ci->TypeInfo + sizeof(D3DXSHADER_TYPEINFO) > blockBytes) return FALSE;
        ti = (const D3DXSHADER_TYPEINFO *)(base + ci->TypeInfo);
        if (ti->StructMembers > 256) return FALSE;
        if (ti->Class > D3DXPC_STRUCT) return FALSE;
        if (ti->Type > D3DXPT_UNSUPPORTED) return FALSE;
        if (ti->StructMembers)
        {
            DWORD m;
            if (ti->StructMemberInfo == 0 ||
                ti->StructMemberInfo + ti->StructMembers * sizeof(D3DXSHADER_STRUCTMEMBERINFO) > blockBytes)
                return FALSE;
            for (m = 0; m < ti->StructMembers; m++)
            {
                const D3DXSHADER_STRUCTMEMBERINFO *mi =
                    (const D3DXSHADER_STRUCTMEMBERINFO *)(base + ti->StructMemberInfo + m * sizeof(D3DXSHADER_STRUCTMEMBERINFO));
                if (mi->Name >= blockBytes) return FALSE;
                if (!memchr(base + mi->Name, 0, blockBytes - mi->Name)) return FALSE;
                if (mi->TypeInfo == 0 || mi->TypeInfo + sizeof(D3DXSHADER_TYPEINFO) > blockBytes) return FALSE;
            }
        }
        if (ci->DefaultValue && ci->DefaultValue >= blockBytes) return FALSE;
    }
    return TRUE;
}

// Compute byte size of a type described by TYPEINFO.
static UINT dx9c_TypeBytes(const BYTE *base, DWORD blockBytes, const D3DXSHADER_TYPEINFO *ti, int depth);

static UINT dx9c_TypeBytes(const BYTE *base, DWORD blockBytes, const D3DXSHADER_TYPEINFO *ti, int depth)
{
    UINT elems, total;
    if (!ti || depth > 8) return 0;
    elems = ti->Elements ? ti->Elements : 1;
    if (ti->Class == D3DXPC_STRUCT)
    {
        UINT m, sum = 0;
        if (!ti->StructMemberInfo || ti->StructMemberInfo >= blockBytes) return 0;
        for (m = 0; m < ti->StructMembers; m++)
        {
            const D3DXSHADER_STRUCTMEMBERINFO *mi =
                (const D3DXSHADER_STRUCTMEMBERINFO *)(base + ti->StructMemberInfo + m * sizeof(D3DXSHADER_STRUCTMEMBERINFO));
            const D3DXSHADER_TYPEINFO *mti;
            UINT melems;
            if (mi->TypeInfo == 0 || mi->TypeInfo >= blockBytes) continue;
            mti = (const D3DXSHADER_TYPEINFO *)(base + mi->TypeInfo);
            melems = mti->Elements ? mti->Elements : 1;
            if (mti->Class == D3DXPC_STRUCT)
                sum += dx9c_TypeBytes(base, blockBytes, mti, depth + 1);
            else
                sum += dx9c_TypeBytes(base, blockBytes, mti, depth + 1);
            (void)melems;
        }
        return sum * elems;
    }
    switch (ti->Class)
    {
    case D3DXPC_SCALAR:
        total = 4;
        break;
    case D3DXPC_VECTOR:
        total = 4 * (ti->Columns ? ti->Columns : 1);
        break;
    case D3DXPC_MATRIX_ROWS:
    case D3DXPC_MATRIX_COLUMNS:
        total = 4 * (ti->Rows ? ti->Rows : 1) * (ti->Columns ? ti->Columns : 1);
        break;
    case D3DXPC_OBJECT:
    default:
        total = 4;
        break;
    }
    return total * elems;
}

// ============================================================================
// ID3DXConstantTable
// ============================================================================
// Handles follow the in-tree GLBase.cpp pattern: GetConstant(NULL, i)
// returns (D3DXHANDLE)(UINT_PTR)i, and GetConstantDesc casts it back.
// Additionally, string handles (pointers into our owned CTAB copy) are
// accepted so GetConstantByName / struct-member handles round-trip.

class CD3DXConstantTable : public ID3DXConstantTable
{
public:
    // Takes ownership of pCopy (malloc'd CTAB block; CTAB struct at offset 0).
    CD3DXConstantTable(unsigned char *pCopy, DWORD blockBytes)
        : m_Ref(1), m_pCopy(pCopy), m_BlockBytes(blockBytes)
    {
    }
    ~CD3DXConstantTable()
    {
        if (m_pCopy) free(m_pCopy);
    }

    STDMETHOD(QueryInterface)(REFIID riid, LPVOID *ppvObj)
    {
        if (!ppvObj) return E_INVALIDARG;
        *ppvObj = NULL;
        if (dx9c_GuidEq(riid, dx9c_IID_IUnknown) || dx9c_GuidEq(riid, IID_ID3DXConstantTable))
        {
            *ppvObj = (LPVOID)this;
            AddRef();
            return S_OK;
        }
        return E_NOINTERFACE;
    }
    STDMETHOD_(ULONG, AddRef)()
    {
        return (ULONG)__sync_add_and_fetch(&m_Ref, 1);
    }
    STDMETHOD_(ULONG, Release)()
    {
        long r = __sync_sub_and_fetch(&m_Ref, 1);
        if (r <= 0) { delete this; return 0; }
        return (ULONG)r;
    }

    STDMETHOD_(LPVOID, GetBufferPointer)()
    {
        return (LPVOID)m_pCopy;
    }
    STDMETHOD_(DWORD, GetBufferSize)()
    {
        return m_BlockBytes;
    }

    STDMETHOD(GetDesc)(D3DXCONSTANTTABLE_DESC *pDesc)
    {
        const D3DXSHADER_CONSTANTTABLE *ct;
        if (!pDesc) return D3DERR_INVALIDCALL;
        ct = CT();
        memset(pDesc, 0, sizeof(*pDesc));
        pDesc->Creator = (ct && ct->Creator < m_BlockBytes) ? (LPCSTR)(m_pCopy + ct->Creator) : "";
        pDesc->Version = ct ? ct->Version : 0;
        pDesc->Constants = ct ? ct->Constants : 0;
        return S_OK;
    }

    STDMETHOD(GetConstantDesc)(D3DXHANDLE hConstant, D3DXCONSTANT_DESC *pConstantDesc, UINT *pCount)
    {
        UINT cap, total, written = 0;
        int idx;
        if (!pConstantDesc || !pCount) return D3DERR_INVALIDCALL;
        cap = *pCount;
        idx = ResolveTopIndex(hConstant);
        if (idx < 0)
        {
            // Maybe a struct-member string handle.
            const D3DXSHADER_TYPEINFO *mti = NULL;
            LPCSTR mname = NULL;
            WORD rs = D3DXRS_FLOAT4, ri = 0, rc = 0;
            if (ResolveMemberHandle(hConstant, &mti, &mname, &rs, &ri, &rc))
            {
                D3DXCONSTANT_DESC d;
                FillDesc(mname, mti, rs, ri, rc, 0, &d);
                total = 1;
                if (cap == 0) { *pCount = total; return S_OK; }
                pConstantDesc[0] = d;
                *pCount = 1;
                return S_OK;
            }
            return E_INVALIDARG;
        }
        {
            const D3DXSHADER_CONSTANTINFO *ci = ConstantInfo(idx);
            const D3DXSHADER_TYPEINFO *ti = (const D3DXSHADER_TYPEINFO *)(m_pCopy + ci->TypeInfo);
            total = CountExpanded(ti, 0);
            if (cap == 0) { *pCount = total; return S_OK; }
            FillExpanded(ci, ti, pConstantDesc, cap, &written);
            *pCount = written;
            return S_OK;
        }
    }

    STDMETHOD_(UINT, GetSamplerIndex)(D3DXHANDLE hConstant)
    {
        int idx = ResolveTopIndex(hConstant);
        if (idx < 0) return (UINT)-1;
        {
            const D3DXSHADER_CONSTANTINFO *ci = ConstantInfo(idx);
            return ci->RegisterSet == D3DXRS_SAMPLER ? (UINT)ci->RegisterIndex : (UINT)-1;
        }
    }

    STDMETHOD_(D3DXHANDLE, GetConstant)(D3DXHANDLE hConstant, UINT Index)
    {
        int idx;
        if (!hConstant)
        {
            return (Index < NumConstants()) ? (D3DXHANDLE)(UINT_PTR)Index : (D3DXHANDLE)NULL;
        }
        idx = ResolveTopIndex(hConstant);
        if (idx < 0) return (D3DXHANDLE)NULL;
        {
            const D3DXSHADER_CONSTANTINFO *ci = ConstantInfo(idx);
            const D3DXSHADER_TYPEINFO *ti = (const D3DXSHADER_TYPEINFO *)(m_pCopy + ci->TypeInfo);
            if (ti->Class == D3DXPC_STRUCT && Index < ti->StructMembers)
            {
                const D3DXSHADER_STRUCTMEMBERINFO *mi = MemberInfo(ti, Index);
                return (D3DXHANDLE)(m_pCopy + mi->Name);
            }
            if (Index < (ti->Elements ? ti->Elements : 1))
                return hConstant; // array element: same handle
            return (D3DXHANDLE)NULL;
        }
    }

    STDMETHOD_(D3DXHANDLE, GetConstantByName)(D3DXHANDLE hConstant, LPCSTR pName)
    {
        char top[256];
        const char *dot;
        int idx;
        UINT i;
        if (!pName) return (D3DXHANDLE)NULL;
        // Split "top.member..." at the first dot.
        dot = strchr(pName, '.');
        if (dot)
        {
            DWORD n = (DWORD)(dot - pName);
            if (n >= sizeof(top)) return (D3DXHANDLE)NULL;
            memcpy(top, pName, n);
            top[n] = 0;
        }
        else
        {
            strncpy(top, pName, sizeof(top) - 1);
            top[sizeof(top) - 1] = 0;
        }
        if (!hConstant)
        {
            idx = -1;
            for (i = 0; i < NumConstants(); i++)
            {
                if (strcmp(NameOf(i), top) == 0) { idx = (int)i; break; }
            }
            if (idx < 0) return (D3DXHANDLE)NULL;
            if (!dot) return (D3DXHANDLE)(UINT_PTR)idx;
            // walk member chain starting at this constant
            return FindMemberInChain(idx, dot + 1);
        }
        idx = ResolveTopIndex(hConstant);
        if (idx < 0) return (D3DXHANDLE)NULL;
        // hConstant is a parent; pName is a member name (maybe dotted).
        return FindMemberInChain(idx, pName);
    }

    STDMETHOD_(D3DXHANDLE, GetConstantElement)(D3DXHANDLE hConstant, UINT Index)
    {
        if (!hConstant) return GetConstant(NULL, Index);
        return GetConstant(hConstant, Index);
    }

    // Set* — not used by the D3D9 renderer (it uploads constants itself
    // through SCGBind data).  Report not-implemented rather than silently
    // dropping values.
    STDMETHOD(SetDefaults)(LPDIRECT3DDEVICE9 pDevice) { (void)pDevice; return E_NOTIMPL; }
    STDMETHOD(SetValue)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, LPCVOID pData, UINT Bytes)
    { (void)pDevice; (void)hConstant; (void)pData; (void)Bytes; return E_NOTIMPL; }
    STDMETHOD(SetBool)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, BOOL b)
    { (void)pDevice; (void)hConstant; (void)b; return E_NOTIMPL; }
    STDMETHOD(SetBoolArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST BOOL *pb, UINT Count)
    { (void)pDevice; (void)hConstant; (void)pb; (void)Count; return E_NOTIMPL; }
    STDMETHOD(SetInt)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, INT n)
    { (void)pDevice; (void)hConstant; (void)n; return E_NOTIMPL; }
    STDMETHOD(SetIntArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST INT *pn, UINT Count)
    { (void)pDevice; (void)hConstant; (void)pn; (void)Count; return E_NOTIMPL; }
    STDMETHOD(SetFloat)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, FLOAT f)
    { (void)pDevice; (void)hConstant; (void)f; return E_NOTIMPL; }
    STDMETHOD(SetFloatArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST FLOAT *pf, UINT Count)
    { (void)pDevice; (void)hConstant; (void)pf; (void)Count; return E_NOTIMPL; }
    STDMETHOD(SetVector)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXVECTOR4 *pVector)
    { (void)pDevice; (void)hConstant; (void)pVector; return E_NOTIMPL; }
    STDMETHOD(SetVectorArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXVECTOR4 *pVector, UINT Count)
    { (void)pDevice; (void)hConstant; (void)pVector; (void)Count; return E_NOTIMPL; }
    STDMETHOD(SetMatrix)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXMATRIX *pMatrix)
    { (void)pDevice; (void)hConstant; (void)pMatrix; return E_NOTIMPL; }
    STDMETHOD(SetMatrixArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXMATRIX *pMatrix, UINT Count)
    { (void)pDevice; (void)hConstant; (void)pMatrix; (void)Count; return E_NOTIMPL; }
    STDMETHOD(SetMatrixPointerArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXMATRIX **ppMatrix, UINT Count)
    { (void)pDevice; (void)hConstant; (void)ppMatrix; (void)Count; return E_NOTIMPL; }
    STDMETHOD(SetMatrixTranspose)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXMATRIX *pMatrix)
    { (void)pDevice; (void)hConstant; (void)pMatrix; return E_NOTIMPL; }
    STDMETHOD(SetMatrixTransposeArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXMATRIX *pMatrix, UINT Count)
    { (void)pDevice; (void)hConstant; (void)pMatrix; (void)Count; return E_NOTIMPL; }
    STDMETHOD(SetMatrixTransposePointerArray)(LPDIRECT3DDEVICE9 pDevice, D3DXHANDLE hConstant, CONST D3DXMATRIX **ppMatrix, UINT Count)
    { (void)pDevice; (void)hConstant; (void)ppMatrix; (void)Count; return E_NOTIMPL; }

private:
    const D3DXSHADER_CONSTANTTABLE *CT() const
    {
        return (const D3DXSHADER_CONSTANTTABLE *)m_pCopy;
    }
    UINT NumConstants() const
    {
        const D3DXSHADER_CONSTANTTABLE *ct = CT();
        return ct ? ct->Constants : 0;
    }
    const D3DXSHADER_CONSTANTINFO *ConstantInfo(UINT i) const
    {
        const D3DXSHADER_CONSTANTTABLE *ct = CT();
        return (const D3DXSHADER_CONSTANTINFO *)(m_pCopy + ct->ConstantInfo + i * sizeof(D3DXSHADER_CONSTANTINFO));
    }
    const char *NameOf(UINT i) const
    {
        const D3DXSHADER_CONSTANTINFO *ci = ConstantInfo(i);
        return (const char *)(m_pCopy + ci->Name);
    }
    const D3DXSHADER_STRUCTMEMBERINFO *MemberInfo(const D3DXSHADER_TYPEINFO *ti, UINT m) const
    {
        return (const D3DXSHADER_STRUCTMEMBERINFO *)(m_pCopy + ti->StructMemberInfo + m * sizeof(D3DXSHADER_STRUCTMEMBERINFO));
    }

    // Numeric handles (< some large bound) are top-level indices; larger
    // values are treated as pointers to name strings inside our copy.
    int ResolveTopIndex(D3DXHANDLE h) const
    {
        UINT_PTR v = (UINT_PTR)h;
        if (v < 0x100000u)
        {
            return (v < NumConstants()) ? (int)v : -1;
        }
        {
            UINT i;
            for (i = 0; i < NumConstants(); i++)
            {
                if ((const char *)h == NameOf(i)) return (int)i;
                if (strcmp((const char *)h, NameOf(i)) == 0) return (int)i;
            }
        }
        return -1;
    }

    BOOL ResolveMemberHandle(D3DXHANDLE h, const D3DXSHADER_TYPEINFO **pTI,
                             LPCSTR *pName, WORD *pSet, WORD *pIdx, WORD *pCount) const
    {
        UINT i, m;
        if ((UINT_PTR)h < 0x100000u) return FALSE;
        for (i = 0; i < NumConstants(); i++)
        {
            const D3DXSHADER_CONSTANTINFO *ci = ConstantInfo(i);
            const D3DXSHADER_TYPEINFO *ti = (const D3DXSHADER_TYPEINFO *)(m_pCopy + ci->TypeInfo);
            if (ti->Class != D3DXPC_STRUCT) continue;
            for (m = 0; m < ti->StructMembers; m++)
            {
                const D3DXSHADER_STRUCTMEMBERINFO *mi = MemberInfo(ti, m);
                const char *mn = (const char *)(m_pCopy + mi->Name);
                if ((const char *)h == mn || strcmp((const char *)h, mn) == 0)
                {
                    *pTI = (const D3DXSHADER_TYPEINFO *)(m_pCopy + mi->TypeInfo);
                    *pName = mn;
                    *pSet = ci->RegisterSet;
                    *pIdx = ci->RegisterIndex;
                    *pCount = ci->RegisterCount;
                    return TRUE;
                }
            }
        }
        return FALSE;
    }

    UINT CountExpanded(const D3DXSHADER_TYPEINFO *ti, int depth) const
    {
        UINT m, total = 1;
        if (!ti || depth > 8 || ti->Class != D3DXPC_STRUCT) return 1;
        for (m = 0; m < ti->StructMembers; m++)
        {
            const D3DXSHADER_STRUCTMEMBERINFO *mi = MemberInfo(ti, m);
            total += CountExpanded((const D3DXSHADER_TYPEINFO *)(m_pCopy + mi->TypeInfo), depth + 1);
        }
        return total;
    }

    void FillDesc(LPCSTR name, const D3DXSHADER_TYPEINFO *ti, WORD regSet, WORD regIdx,
                  WORD regCnt, DWORD defOff, D3DXCONSTANT_DESC *out) const
    {
        memset(out, 0, sizeof(*out));
        out->Name = name;
        out->RegisterSet = (D3DXREGISTER_SET)regSet;
        out->RegisterIndex = regIdx;
        out->RegisterCount = regCnt;
        if (ti)
        {
            out->Class = (D3DXPARAMETER_CLASS)ti->Class;
            out->Type = (D3DXPARAMETER_TYPE)ti->Type;
            out->Rows = ti->Rows;
            out->Columns = ti->Columns;
            out->Elements = ti->Elements;
            out->StructMembers = ti->Class == D3DXPC_STRUCT ? ti->StructMembers : 0;
            out->Bytes = dx9c_TypeBytes(m_pCopy, m_BlockBytes, ti, 0);
            if (out->Bytes == 0) out->Bytes = (UINT)regCnt * 16;
        }
        out->DefaultValue = (defOff && defOff < m_BlockBytes) ? (LPCVOID)(m_pCopy + defOff) : NULL;
    }

    void FillExpanded(const D3DXSHADER_CONSTANTINFO *ci, const D3DXSHADER_TYPEINFO *ti,
                      D3DXCONSTANT_DESC *pOut, UINT cap, UINT *pWritten) const
    {
        UINT m;
        if (*pWritten >= cap) return;
        FillDesc(NameOf((UINT)(ci - (const D3DXSHADER_CONSTANTINFO *)(m_pCopy + CT()->ConstantInfo))),
                 ti, ci->RegisterSet, ci->RegisterIndex, ci->RegisterCount, ci->DefaultValue,
                 &pOut[*pWritten]);
        (*pWritten)++;
        if (!ti || ti->Class != D3DXPC_STRUCT) return;
        for (m = 0; m < ti->StructMembers && *pWritten < cap; m++)
        {
            const D3DXSHADER_STRUCTMEMBERINFO *mi = MemberInfo(ti, m);
            const D3DXSHADER_TYPEINFO *mti = (const D3DXSHADER_TYPEINFO *)(m_pCopy + mi->TypeInfo);
            D3DXCONSTANT_DESC d;
            FillDesc((const char *)(m_pCopy + mi->Name), mti, ci->RegisterSet,
                     ci->RegisterIndex, ci->RegisterCount, 0, &d);
            pOut[*pWritten] = d;
            (*pWritten)++;
            if (mti->Class == D3DXPC_STRUCT)
            {
                // Nested members follow their parent (best-effort flat list).
                UINT n;
                for (n = 0; n < mti->StructMembers && *pWritten < cap; n++)
                {
                    const D3DXSHADER_STRUCTMEMBERINFO *nmi = MemberInfo(mti, n);
                    D3DXCONSTANT_DESC nd;
                    FillDesc((const char *)(m_pCopy + nmi->Name),
                             (const D3DXSHADER_TYPEINFO *)(m_pCopy + nmi->TypeInfo),
                             ci->RegisterSet, ci->RegisterIndex, ci->RegisterCount, 0, &nd);
                    pOut[*pWritten] = nd;
                    (*pWritten)++;
                }
            }
        }
    }

    D3DXHANDLE FindMemberInChain(int topIdx, const char *name) const
    {
        // name may be "member" or "member.submember"
        const D3DXSHADER_CONSTANTINFO *ci = ConstantInfo((UINT)topIdx);
        const D3DXSHADER_TYPEINFO *ti = (const D3DXSHADER_TYPEINFO *)(m_pCopy + ci->TypeInfo);
        char first[256];
        const char *dot = strchr(name, '.');
        UINT m;
        if (ti->Class != D3DXPC_STRUCT) return (D3DXHANDLE)NULL;
        if (dot)
        {
            DWORD n = (DWORD)(dot - name);
            if (n >= sizeof(first)) return (D3DXHANDLE)NULL;
            memcpy(first, name, n); first[n] = 0;
        }
        else
        {
            strncpy(first, name, sizeof(first) - 1); first[sizeof(first) - 1] = 0;
        }
        for (m = 0; m < ti->StructMembers; m++)
        {
            const D3DXSHADER_STRUCTMEMBERINFO *mi = MemberInfo(ti, m);
            const char *mn = (const char *)(m_pCopy + mi->Name);
            if (strcmp(mn, first) == 0)
            {
                if (!dot) return (D3DXHANDLE)mn;
                // One nesting level only (matches our handle encoding).
                {
                    const D3DXSHADER_TYPEINFO *mti = (const D3DXSHADER_TYPEINFO *)(m_pCopy + mi->TypeInfo);
                    UINT n;
                    if (mti->Class != D3DXPC_STRUCT) return (D3DXHANDLE)NULL;
                    for (n = 0; n < mti->StructMembers; n++)
                    {
                        const D3DXSHADER_STRUCTMEMBERINFO *nmi = MemberInfo(mti, n);
                        const char *nn = (const char *)(m_pCopy + nmi->Name);
                        if (strcmp(nn, dot + 1) == 0) return (D3DXHANDLE)nn;
                    }
                }
                return (D3DXHANDLE)NULL;
            }
        }
        return (D3DXHANDLE)NULL;
    }

    long m_Ref;
    unsigned char *m_pCopy;
    DWORD m_BlockBytes;
};

// ============================================================================
// Shader APIs
// ============================================================================

struct dx9c_CTABCandidate
{
    const BYTE *pData;
    DWORD dataBytes;
    BOOL found;
};

static BOOL dx9c_CTABCB(LPVOID ctx, DWORD fourcc, const BYTE *pData, DWORD dataBytes)
{
    dx9c_CTABCandidate *c = (dx9c_CTABCandidate *)ctx;
    if (fourcc == MAKEFOURCC('C', 'T', 'A', 'B') && !c->found)
    {
        if (dx9c_ValidateCTAB(pData, dataBytes))
        {
            c->pData = pData;
            c->dataBytes = dataBytes;
            c->found = TRUE;
            return FALSE; // stop: valid CTAB located (avoids post-END peek)
        }
    }
    return TRUE;
}

extern "C" HRESULT WINAPI D3DXGetShaderConstantTable(CONST DWORD *pFunction, LPD3DXCONSTANTTABLE *ppConstantTable)
{
    dx9c_CTABCandidate cand;
    unsigned char *copy;
    if (!pFunction || !ppConstantTable) return D3DERR_INVALIDCALL;
    *ppConstantTable = NULL;
    memset(&cand, 0, sizeof(cand));
    dx9c_WalkShaderComments(pFunction, dx9c_CTABCB, &cand);
    if (!cand.found) return D3DXERR_INVALIDDATA;
    copy = (unsigned char *)malloc(cand.dataBytes);
    if (!copy) return E_OUTOFMEMORY;
    memcpy(copy, cand.pData, cand.dataBytes);
    {
        CD3DXConstantTable *tbl = new CD3DXConstantTable(copy, cand.dataBytes);
        if (!tbl) { free(copy); return E_OUTOFMEMORY; }
        *ppConstantTable = tbl;
    }
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXFindShaderComment(CONST DWORD *pFunction, DWORD FourCC, LPCVOID *ppData, UINT *pSizeInBytes)
{
    dx9c_FindCommentCtx ctx;
    if (!pFunction) return D3DERR_INVALIDCALL;
    memset(&ctx, 0, sizeof(ctx));
    ctx.fourcc = FourCC;
    dx9c_WalkShaderComments(pFunction, dx9c_FindCommentCB, &ctx);
    if (!ctx.found) return S_FALSE;
    if (ppData) *ppData = (LPCVOID)ctx.pData;
    if (pSizeInBytes) *pSizeInBytes = ctx.dataBytes;
    return S_OK;
}

extern "C" UINT WINAPI D3DXGetShaderSize(CONST DWORD *pFunction)
{
    UINT idx;
    if (!pFunction) return 0;
    idx = 1;
    // Walk instructions/comments until END (included) or nonsense.
    for (;;)
    {
        DWORD tok = pFunction[idx];
        DWORD opcode = tok & 0xFFFFu;
        if (dx9c_IsCommentToken(tok))
        {
            DWORD len = dx9c_CommentLenDwords(tok);
            if (len < 1) return 0;
            idx += 1 + len;
            continue;
        }
        if (opcode == 0xFFFFu) return (idx + 1) * 4;
        {
            DWORD instLen = (tok >> 24) & 0x0Fu;
            if (instLen == 0 && opcode != 0) return 0;
            idx += 1 + instLen;
        }
        if (idx > 0x100000u) return 0;
    }
}

extern "C" DWORD WINAPI D3DXGetShaderVersion(CONST DWORD *pFunction)
{
    return pFunction ? pFunction[0] : 0;
}

// DCL-based input semantics.  DCL tokens carry usage in bits 0-3 and the
// usage index in bits 16-19 (D3DSP_DCL_USAGE_MASK / _USAGEINDEX_MASK in
// d3d9types.h).  An index nibble of 0xF means "unspecified"; synthesize it
// from the running per-usage counter, mirroring how compiled HLSL
// semantics (POSITION, TEXCOORD0, ...) are numbered.  Only VS-style
// input DCLs (dest register type input) are reported.
extern "C" HRESULT WINAPI D3DXGetShaderInputSemantics(CONST DWORD *pFunction, D3DXSEMANTIC *pSemantics, UINT *pCount)
{
    UINT idx, count = 0;
    UINT perUsage[16];
    UINT i;
    if (!pFunction || !pSemantics || !pCount) return D3DERR_INVALIDCALL;
    for (i = 0; i < 16; i++) perUsage[i] = 0;
    idx = 1;
    for (;;)
    {
        DWORD tok = pFunction[idx];
        DWORD opcode = tok & 0xFFFFu;
        if (dx9c_IsCommentToken(tok))
        {
            DWORD len = dx9c_CommentLenDwords(tok);
            if (len < 1) break;
            idx += 1 + len;
            continue;
        }
        if (opcode == 0xFFFFu) break;
        {
            DWORD instLen = (tok >> 24) & 0x0Fu;
            if ((opcode == 31 || opcode == 30) && instLen >= 2)
            {
                // DCL: params are dest token, then usage token (for
                // register DCLs) — sampler DCLs have texture-type token
                // instead; those have regtype texture/sampler in dest.
                DWORD dest = pFunction[idx + 1];
                DWORD usageTok = pFunction[idx + 2];
                DWORD regType = ((dest >> 28) & 0x7u) | (((dest >> 11) & 0x3u) << 3);
                // Sampler DCLs (dcl_2d s#) have dest regtype TEXTURE(3)
                // or SAMPLER(10) and a texture-type token instead of a
                // usage token.  VS input DCLs from D3DX carry regtype 0
                // in the dest token with the semantic in the next token.
                BOOL isSampler = (regType == 3 || regType == 10);
                if (!isSampler)
                {
                    UINT usage = usageTok & 0xFu;
                    UINT uidx = (usageTok >> 16) & 0xFu;
                    if (uidx == 0xFu)
                    {
                        uidx = perUsage[usage]++;
                    }
                    else
                    {
                        perUsage[usage] = uidx + 1;
                    }
                    if (count < 64)
                    {
                        pSemantics[count].Usage = usage;
                        pSemantics[count].UsageIndex = uidx;
                        count++;
                    }
                }
            }
            if (instLen == 0 && opcode != 0) break;
            idx += 1 + instLen;
        }
        if (idx > 0x100000u) break;
    }
    *pCount = count;
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXGetShaderOutputSemantics(CONST DWORD *pFunction, D3DXSEMANTIC *pSemantics, UINT *pCount)
{
    if (!pFunction || !pSemantics || !pCount) return D3DERR_INVALIDCALL;
    *pCount = 0;
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXGetShaderSamplers(CONST DWORD *pFunction, LPCSTR *pSamplers, UINT *pCount)
{
    (void)pFunction; (void)pSamplers;
    if (!pCount) return D3DERR_INVALIDCALL;
    *pCount = 0;
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXDisassembleShader(CONST DWORD *pShader, BOOL EnableColorCode, LPCSTR pComments, LPD3DXBUFFER *ppDisassembly)
{
    char buf[1024];
    (void)EnableColorCode;
    if (!pShader || !ppDisassembly) return D3DERR_INVALIDCALL;
    *ppDisassembly = NULL;
    buf[0] = 0;
    if (pComments)
    {
        strncpy(buf, pComments, sizeof(buf) - 2);
        buf[sizeof(buf) - 2] = 0;
        strcat(buf, "\n");
    }
    return dx9c_MakeTextBuffer(buf, ppDisassembly);
}

static HRESULT dx9c_CompileStub(const char *fnName, const char *profile,
                                LPD3DXBUFFER *ppShader, LPD3DXBUFFER *ppErrorMsgs,
                                LPD3DXCONSTANTTABLE *ppConstantTable)
{
    char msg[512];
    if (ppShader) *ppShader = NULL;
    if (ppConstantTable) *ppConstantTable = NULL;
    if (ppErrorMsgs)
    {
        *ppErrorMsgs = NULL;
        snprintf(msg, sizeof(msg),
                 "Error: D3DX9 native HLSL compiler unavailable (%s%s%s)\n",
                 fnName ? fnName : "", profile ? " profile=" : "", profile ? profile : "");
        dx9c_MakeTextBuffer(msg, ppErrorMsgs);
    }
    return D3DXERR_INVALIDDATA;
}

extern "C" HRESULT WINAPI D3DXCompileShader(LPCSTR pSrcData, UINT SrcDataLen, CONST D3DXMACRO *pDefines,
    LPD3DXINCLUDE pInclude, LPCSTR pFunctionName, LPCSTR pProfile, DWORD Flags,
    LPD3DXBUFFER *ppShader, LPD3DXBUFFER *ppErrorMsgs, LPD3DXCONSTANTTABLE *ppConstantTable)
{
    // Real HLSL -> SM1/2/3 token bytecode via upstream vkd3d-shader
    // (VKD3D_SHADER_TARGET_D3D_BYTECODE, incl. CTAB emission). This is
    // the runtime compiler the CE2 shader system compiles its generated
    // HLSL (Fallback@Sync_*, FixedPipelineEmu, material shaders) with;
    // without it nothing renders (black frame, clear only).
    (void)pInclude; // CE2 passes NULL; generated sources are self-contained
    if (ppShader) *ppShader = NULL;
    if (ppConstantTable) *ppConstantTable = NULL;
    if (ppErrorMsgs) *ppErrorMsgs = NULL;
    if (!pSrcData || !pProfile || !ppShader)
        return D3DXERR_INVALIDDATA;

    // Prepend #defines (CE2 passes NULL today; supported for completeness).
    std::string source;
    if (pDefines)
    {
        for (const D3DXMACRO *m = pDefines; m->Name; ++m)
        {
            source += "#define ";
            source += m->Name;
            if (m->Definition && m->Definition[0])
            {
                source += " ";
                source += m->Definition;
            }
            source += "\n";
        }
    }
    source.append(pSrcData, SrcDataLen);

    struct vkd3d_shader_hlsl_source_info hlslInfo;
    memset(&hlslInfo, 0, sizeof(hlslInfo));
    hlslInfo.type = VKD3D_SHADER_STRUCTURE_TYPE_HLSL_SOURCE_INFO;
    hlslInfo.entry_point = pFunctionName ? pFunctionName : "main";
    hlslInfo.profile = pProfile;

    struct vkd3d_shader_compile_option options[1];
    options[0].name = VKD3D_SHADER_COMPILE_OPTION_PACK_MATRIX_ORDER;
    options[0].value = (Flags & D3DXSHADER_PACKMATRIX_ROWMAJOR)
        ? VKD3D_SHADER_COMPILE_OPTION_PACK_MATRIX_ROW_MAJOR
        : VKD3D_SHADER_COMPILE_OPTION_PACK_MATRIX_COLUMN_MAJOR;

    struct vkd3d_shader_compile_info info;
    memset(&info, 0, sizeof(info));
    info.type = VKD3D_SHADER_STRUCTURE_TYPE_COMPILE_INFO;
    info.next = &hlslInfo;
    info.source.code = source.data();
    info.source.size = source.size();
    info.source_type = VKD3D_SHADER_SOURCE_HLSL;
    info.target_type = VKD3D_SHADER_TARGET_D3D_BYTECODE;
    info.options = options;
    info.option_count = 1;
    info.log_level = VKD3D_SHADER_LOG_WARNING;
    info.source_name = pFunctionName;

    struct vkd3d_shader_code out;
    char *messages = NULL;
    int hr = vkd3d_shader_compile(&info, &out, &messages);
    if (hr == 0 && out.code && out.size > 0)
    {
        HRESULT hres = dx9c_MakeBuffer(out.code, (DWORD)out.size, ppShader);
        if (SUCCEEDED(hres) && ppConstantTable)
            D3DXGetShaderConstantTable((const DWORD *)out.code, ppConstantTable);
        if (ppErrorMsgs && messages && messages[0])
            dx9c_MakeTextBuffer(messages, ppErrorMsgs);
        vkd3d_shader_free_shader_code(&out);
        if (messages) vkd3d_shader_free_messages(messages);
        return SUCCEEDED(hres) ? S_OK : hres;
    }
    if (ppErrorMsgs)
    {
        if (messages && messages[0])
            dx9c_MakeTextBuffer(messages, ppErrorMsgs);
        else
            dx9c_MakeTextBuffer("D3DXCompileShader: HLSL compilation failed\n", ppErrorMsgs);
    }
    if (out.code) vkd3d_shader_free_shader_code(&out);
    if (messages) vkd3d_shader_free_messages(messages);
    return D3DXERR_INVALIDDATA;
}

extern "C" HRESULT WINAPI D3DXCompileShaderFromFileA(LPCSTR pSrcFile, CONST D3DXMACRO *pDefines,
    LPD3DXINCLUDE pInclude, LPCSTR pFunctionName, LPCSTR pProfile, DWORD Flags,
    LPD3DXBUFFER *ppShader, LPD3DXBUFFER *ppErrorMsgs, LPD3DXCONSTANTTABLE *ppConstantTable)
{
    (void)pSrcFile; (void)pDefines; (void)pInclude; (void)Flags;
    return dx9c_CompileStub(pFunctionName, pProfile, ppShader, ppErrorMsgs, ppConstantTable);
}

extern "C" HRESULT WINAPI D3DXCompileShaderFromFileW(LPCWSTR pSrcFile, CONST D3DXMACRO *pDefines,
    LPD3DXINCLUDE pInclude, LPCSTR pFunctionName, LPCSTR pProfile, DWORD Flags,
    LPD3DXBUFFER *ppShader, LPD3DXBUFFER *ppErrorMsgs, LPD3DXCONSTANTTABLE *ppConstantTable)
{
    (void)pSrcFile; (void)pDefines; (void)pInclude; (void)Flags;
    return dx9c_CompileStub(pFunctionName, pProfile, ppShader, ppErrorMsgs, ppConstantTable);
}

extern "C" HRESULT WINAPI D3DXCompileShaderFromResourceA(HMODULE hSrcModule, LPCSTR pSrcResource,
    CONST D3DXMACRO *pDefines, LPD3DXINCLUDE pInclude, LPCSTR pFunctionName, LPCSTR pProfile, DWORD Flags,
    LPD3DXBUFFER *ppShader, LPD3DXBUFFER *ppErrorMsgs, LPD3DXCONSTANTTABLE *ppConstantTable)
{
    (void)hSrcModule; (void)pSrcResource; (void)pDefines; (void)pInclude; (void)Flags;
    return dx9c_CompileStub(pFunctionName, pProfile, ppShader, ppErrorMsgs, ppConstantTable);
}

extern "C" HRESULT WINAPI D3DXCompileShaderFromResourceW(HMODULE hSrcModule, LPCWSTR pSrcResource,
    CONST D3DXMACRO *pDefines, LPD3DXINCLUDE pInclude, LPCSTR pFunctionName, LPCSTR pProfile, DWORD Flags,
    LPD3DXBUFFER *ppShader, LPD3DXBUFFER *ppErrorMsgs, LPD3DXCONSTANTTABLE *ppConstantTable)
{
    (void)hSrcModule; (void)pSrcResource; (void)pDefines; (void)pInclude; (void)Flags;
    return dx9c_CompileStub(pFunctionName, pProfile, ppShader, ppErrorMsgs, ppConstantTable);
}

extern "C" HRESULT WINAPI D3DXAssembleShader(LPCSTR pSrcData, UINT SrcDataLen, CONST D3DXMACRO *pDefines,
    LPD3DXINCLUDE pInclude, DWORD Flags, LPD3DXBUFFER *ppShader, LPD3DXBUFFER *ppErrorMsgs)
{
    (void)pSrcData; (void)SrcDataLen; (void)pDefines; (void)pInclude; (void)Flags;
    return dx9c_CompileStub("D3DXAssembleShader", NULL, ppShader, ppErrorMsgs, NULL);
}

extern "C" HRESULT WINAPI D3DXCreateTextureShader(CONST DWORD *pFunction, LPD3DXTEXTURESHADER *ppTextureShader)
{
    (void)pFunction;
    if (ppTextureShader) *ppTextureShader = NULL;
    return E_NOTIMPL;
}

extern "C" BOOL WINAPI D3DXCheckVersion(UINT D3DSdkVersion, UINT D3DXSdkVersion)
{
    (void)D3DSdkVersion; (void)D3DXSdkVersion;
    return TRUE;
}

extern "C" BOOL WINAPI D3DXDebugMute(BOOL Mute)
{
    static BOOL s_Muted = FALSE;
    BOOL prev = s_Muted;
    s_Muted = Mute;
    return prev;
}

extern "C" UINT WINAPI D3DXGetDriverLevel(LPDIRECT3DDEVICE9 pDevice)
{
    (void)pDevice;
    return 900;
}

extern "C" LPCSTR WINAPI D3DXGetVertexShaderProfile(LPDIRECT3DDEVICE9 pDevice)
{
    D3DCAPS9 caps;
    if (!pDevice) return "vs_2_0";
    if (FAILED(pDevice->GetDeviceCaps(&caps))) return "vs_2_0";
    switch (caps.VertexShaderVersion & 0xFFFF)
    {
    case D3DVS_VERSION(1, 1): return "vs_1_1";
    case D3DVS_VERSION(2, 0): return "vs_2_0";
    case D3DVS_VERSION(2, 1): return "vs_2_sw";
    case D3DVS_VERSION(3, 0): return "vs_3_0";
    default: break;
    }
    if ((caps.VertexShaderVersion >> 8) >= 3) return "vs_3_0";
    if ((caps.VertexShaderVersion >> 8) >= 2) return "vs_2_0";
    return "vs_1_1";
}

extern "C" LPCSTR WINAPI D3DXGetPixelShaderProfile(LPDIRECT3DDEVICE9 pDevice)
{
    D3DCAPS9 caps;
    if (!pDevice) return "ps_2_0";
    if (FAILED(pDevice->GetDeviceCaps(&caps))) return "ps_2_0";
    switch (caps.PixelShaderVersion & 0xFFFF)
    {
    case D3DPS_VERSION(1, 1): return "ps_1_1";
    case D3DPS_VERSION(1, 2): return "ps_1_2";
    case D3DPS_VERSION(1, 3): return "ps_1_3";
    case D3DPS_VERSION(1, 4): return "ps_1_4";
    case D3DPS_VERSION(2, 0): return "ps_2_0";
    case D3DPS_VERSION(2, 1): return "ps_2_sw";
    case D3DPS_VERSION(3, 0): return "ps_3_0";
    default: break;
    }
    if ((caps.PixelShaderVersion >> 8) >= 3) return "ps_3_0";
    if ((caps.PixelShaderVersion >> 8) >= 2) return "ps_2_0";
    return "ps_1_4";
}

extern "C" HRESULT WINAPI D3DXCreateBuffer(DWORD NumBytes, LPD3DXBUFFER *ppBuffer)
{
    return dx9c_MakeBuffer(NULL, NumBytes, ppBuffer);
}

// ============================================================================
// Float16 conversion + ortho matrix
// ============================================================================

static unsigned short dx9c_FloatToHalf(float f)
{
    unsigned int x;
    unsigned int sign, frac;
    int exp;
    memcpy(&x, &f, 4);
    sign = (x >> 16) & 0x8000u;
    exp = (int)((x >> 23) & 0xFFu) - 127 + 15;
    frac = x & 0x7FFFFFu;
    if (((x >> 23) & 0xFFu) == 0xFFu)
        return (unsigned short)(sign | 0x7C00u | (frac ? 0x0200u : 0u));
    if ((int)exp >= 31)
        return (unsigned short)(sign | 0x7C00u);
    if ((int)exp <= 0)
    {
        // Zero or subnormal input.
        unsigned int hfrac, shift, rem, halfway;
        if (((x >> 23) & 0xFFu) == 0) return (unsigned short)sign;
        if ((int)exp <= -10) return (unsigned short)sign;
        frac |= 0x800000u;
        shift = 14u - exp;
        hfrac = frac >> shift;
        rem = frac & ((shift >= 32) ? 0xFFFFFFFFu : ((1u << shift) - 1u));
        halfway = 1u << (shift - 1u);
        if (rem > halfway || (rem == halfway && (hfrac & 1u))) hfrac++;
        return (unsigned short)(sign | hfrac);
    }
    {
        unsigned int hfrac = frac >> 13;
        unsigned int rem = frac & 0x1FFFu;
        if (rem > 0x1000u || (rem == 0x1000u && (hfrac & 1u)))
        {
            hfrac++;
            if (hfrac & 0x400u)
            {
                hfrac = 0;
                exp++;
                if (exp >= 31u) return (unsigned short)(sign | 0x7C00u);
            }
        }
        return (unsigned short)(sign | (exp << 10) | hfrac);
    }
}

static float dx9c_HalfToFloat(unsigned short h)
{
    unsigned int sign = ((unsigned int)h & 0x8000u) << 16;
    unsigned int exp = (h >> 10) & 0x1Fu;
    unsigned int frac = h & 0x3FFu;
    unsigned int bits;
    float f;
    if (exp == 0)
    {
        if (frac == 0)
        {
            bits = sign;
        }
        else
        {
            // Normalize subnormal.
            int e = -14;
            unsigned int m = frac;
            while ((m & 0x400u) == 0) { m <<= 1; e--; }
            m &= 0x3FFu;
            bits = sign | ((unsigned int)(e + 127) << 23) | (m << 13);
        }
    }
    else if (exp == 31)
    {
        bits = sign | 0x7F800000u | (frac << 13);
    }
    else
    {
        bits = sign | ((exp - 15u + 127u) << 23) | (frac << 13);
    }
    memcpy(&f, &bits, 4);
    return f;
}

extern "C" D3DXFLOAT16 *WINAPI D3DXFloat32To16Array(D3DXFLOAT16 *pOut, CONST FLOAT *pIn, UINT n)
{
    UINT i;
    if (!pOut || !pIn) return pOut;
    for (i = 0; i < n; i++)
    {
        unsigned short hv = dx9c_FloatToHalf(pIn[i]);
        memcpy(&pOut[i], &hv, sizeof(hv)); // D3DXFLOAT16 wraps a single WORD
    }
    return pOut;
}

extern "C" FLOAT *WINAPI D3DXFloat16To32Array(FLOAT *pOut, CONST D3DXFLOAT16 *pIn, UINT n)
{
    UINT i;
    if (!pOut || !pIn) return pOut;
    for (i = 0; i < n; i++)
    {
        unsigned short hv;
        memcpy(&hv, &pIn[i], sizeof(hv));
        pOut[i] = dx9c_HalfToFloat(hv);
    }
    return pOut;
}

extern "C" D3DXMATRIX *WINAPI D3DXMatrixOrthoOffCenterRH(D3DXMATRIX *pOut, FLOAT l, FLOAT r, FLOAT b, FLOAT t, FLOAT zn, FLOAT zf)
{
    D3DXMATRIX m;
    memset(&m, 0, sizeof(m));
    m._11 = (r != l) ? 2.0f / (r - l) : 0.0f;
    m._22 = (t != b) ? 2.0f / (t - b) : 0.0f;
    m._33 = (zn != zf) ? 1.0f / (zn - zf) : 0.0f;
    /*
        _41 = -(r+l)/(r-l), _42 = -(t+b)/(t-b), _43 = zn/(zn-zf)
    */
    m._41 = (r != l) ? -(r + l) / (r - l) : 0.0f;
    m._42 = (t != b) ? -(t + b) / (t - b) : 0.0f;
    m._43 = (zn != zf) ? zn / (zn - zf) : 0.0f;
    m._44 = 1.0f;
    if (pOut) *pOut = m;
    return pOut;
}

extern "C" D3DXMATRIX *WINAPI D3DXMatrixOrthoOffCenterLH(D3DXMATRIX *pOut, FLOAT l, FLOAT r, FLOAT b, FLOAT t, FLOAT zn, FLOAT zf)
{
    D3DXMATRIX m;
    memset(&m, 0, sizeof(m));
    m._11 = (r != l) ? 2.0f / (r - l) : 0.0f;
    m._22 = (t != b) ? 2.0f / (t - b) : 0.0f;
    m._33 = (zn != zf) ? 1.0f / (zf - zn) : 0.0f;
    m._41 = (r != l) ? -(r + l) / (r - l) : 0.0f;
    m._42 = (t != b) ? -(t + b) / (t - b) : 0.0f;
    m._43 = (zn != zf) ? -zn / (zf - zn) : 0.0f;
    m._44 = 1.0f;
    if (pOut) *pOut = m;
    return pOut;
}

// ============================================================================
// Pixel format conversion
// ============================================================================

static BOOL dx9c_IsDXT(D3DFORMAT f)
{
    return f == D3DFMT_DXT1 || f == D3DFMT_DXT2 || f == D3DFMT_DXT3 ||
           f == D3DFMT_DXT4 || f == D3DFMT_DXT5;
}

static int dx9c_DXTBlockBytes(D3DFORMAT f) { return f == D3DFMT_DXT1 ? 8 : 16; }

// Bytes per pixel for uncompressed formats; 0 = unsupported.
static int dx9c_BPP(D3DFORMAT f)
{
    switch (f)
    {
    case D3DFMT_A8R8G8B8: case D3DFMT_X8R8G8B8: case D3DFMT_A8B8G8R8: case D3DFMT_X8B8G8R8:
    case D3DFMT_A2R10G10B10: case D3DFMT_A2B10G10R10: case D3DFMT_R8G8B8:
    case D3DFMT_G16R16: case D3DFMT_R16F: case D3DFMT_G16R16F:
    case D3DFMT_R32F:
        // R8G8B8 is 3 bytes, handled below via special case.
        if (f == D3DFMT_R8G8B8) return 3;
        if (f == D3DFMT_R32F) return 4;
        return 4;
    case D3DFMT_R5G6B5: case D3DFMT_X1R5G5B5: case D3DFMT_A1R5G5B5:
    case D3DFMT_X4R4G4B4: case D3DFMT_A4R4G4B4: case D3DFMT_A8R3G3B2:
    case D3DFMT_A8L8: case D3DFMT_A4L4: case D3DFMT_L16: case D3DFMT_A16B16G16R16:
        if (f == D3DFMT_A16B16G16R16) return 8;
        return 2;
    case D3DFMT_L8: case D3DFMT_A8: case D3DFMT_P8:
        return 1;
    case D3DFMT_A16B16G16R16F:
        return 8;
    case D3DFMT_A32B32G32R32F:
        return 16;
    case D3DFMT_G32R32F:
        return 8;
    default:
        return 0;
    }
}

// Pitch in bytes for level `level` given level-0 pitch (uncompressed:
// pitch >> level clamped to at least the minimum row width; compressed:
// block-row pitch shrinks by 2x per level, minimum one block).
static UINT dx9c_LevelPitch(D3DFORMAT fmt, UINT pitch0, UINT level, UINT widthAtLevel)
{
    if (dx9c_IsDXT(fmt))
    {
        UINT blockPitch = pitch0 >> level;
        UINT minPitch = (UINT)dx9c_DXTBlockBytes(fmt) * ((widthAtLevel + 3) / 4 ? (widthAtLevel + 3) / 4 : 1);
        // widthAtLevel for <4px still needs one block column.
        if ((widthAtLevel + 3) / 4 == 0) minPitch = (UINT)dx9c_DXTBlockBytes(fmt);
        return blockPitch < minPitch ? minPitch : blockPitch;
    }
    {
        int bpp = dx9c_BPP(fmt);
        UINT minPitch = (UINT)(bpp > 0 ? bpp : 1) * (widthAtLevel ? widthAtLevel : 1);
        UINT p = pitch0 >> level;
        return p < minPitch ? minPitch : p;
    }
}

static UINT dx9c_LevelSizeBytes(D3DFORMAT fmt, UINT w, UINT h, UINT pitch)
{
    if (dx9c_IsDXT(fmt))
        return pitch * ((h + 3) / 4 ? (h + 3) / 4 : 1);
    return pitch * (h ? h : 1);
}

static unsigned dx9c_ExpandBits(unsigned v, unsigned bits)
{
    // Replicate high bits into low bits (5->8: (v<<3)|(v>>2), etc).
    unsigned maxv = (bits >= 32) ? 0xFFFFFFFFu : ((1u << bits) - 1u);
    unsigned out = v;
    int shift = (int)bits;
    while (shift < 8 && bits > 0)
    {
        shift += (int)bits;
        out = (out << bits) | v;
    }
    (void)maxv;
    return out & 0xFFu;
}

// ---- DXT decode -------------------------------------------------------------

static void dx9c_Decode565(unsigned short c, float rgb[3])
{
    unsigned r = (c >> 11) & 31, g = (c >> 5) & 63, b = c & 31;
    rgb[0] = (float)dx9c_ExpandBits(r, 5) / 255.0f;
    rgb[1] = (float)dx9c_ExpandBits(g, 6) / 255.0f;
    rgb[2] = (float)dx9c_ExpandBits(b, 5) / 255.0f;
}

static unsigned short dx9c_Encode565(float r, float g, float b)
{
    return (unsigned short)((dx9c_ToUNorm(r, 31) << 11) |
                            (dx9c_ToUNorm(g, 63) << 5) |
                            dx9c_ToUNorm(b, 31));
}

static void dx9c_DecodeDXTBlock(const unsigned char *blk, D3DFORMAT fmt, float outPix[16][4])
{
    float c0f[3], c1f[3], pal[4][4];
    unsigned short c0, c1;
    int i;
    if (fmt == D3DFMT_DXT1 || fmt == D3DFMT_DXT2 || fmt == D3DFMT_DXT3 ||
        fmt == D3DFMT_DXT4 || fmt == D3DFMT_DXT5)
    {
        const unsigned char *colorBlk = blk;
        unsigned a0 = 0, a1 = 0;
        float alphaPal[8];
        BOOL hasAlphaBlock = (fmt == D3DFMT_DXT3 || fmt == D3DFMT_DXT5 ||
                              fmt == D3DFMT_DXT2 || fmt == D3DFMT_DXT4);
        if (fmt == D3DFMT_DXT3 || fmt == D3DFMT_DXT2)
            colorBlk = blk + 8;
        if (fmt == D3DFMT_DXT5 || fmt == D3DFMT_DXT4)
            colorBlk = blk + 8;
        c0 = dx9c_Rd16(colorBlk);
        c1 = dx9c_Rd16(colorBlk + 2);
        dx9c_Decode565(c0, c0f);
        dx9c_Decode565(c1, c1f);
        for (i = 0; i < 3; i++)
        {
            pal[0][i] = c0f[i];
            pal[1][i] = c1f[i];
        }
        pal[0][3] = 1.0f;
        pal[1][3] = 1.0f;
        if (fmt == D3DFMT_DXT1 && c0 <= c1)
        {
            for (i = 0; i < 3; i++) pal[2][i] = 0.5f * (c0f[i] + c1f[i]);
            pal[2][3] = 1.0f;
            pal[3][0] = pal[3][1] = pal[3][2] = 0.0f;
            pal[3][3] = 0.0f;
        }
        else
        {
            for (i = 0; i < 3; i++)
            {
                pal[2][i] = (2.0f * c0f[i] + c1f[i]) / 3.0f;
                pal[3][i] = (c0f[i] + 2.0f * c1f[i]) / 3.0f;
            }
            pal[2][3] = 1.0f;
            pal[3][3] = 1.0f;
        }
        if (fmt == D3DFMT_DXT5 || fmt == D3DFMT_DXT4)
        {
            a0 = blk[0];
            a1 = blk[1];
            if (a0 > a1)
            {
                alphaPal[0] = (float)a0; alphaPal[1] = (float)a1;
                alphaPal[2] = (6.0f * a0 + a1) / 7.0f;
                alphaPal[3] = (5.0f * a0 + 2.0f * a1) / 7.0f;
                alphaPal[4] = (4.0f * a0 + 3.0f * a1) / 7.0f;
                alphaPal[5] = (3.0f * a0 + 4.0f * a1) / 7.0f;
                alphaPal[6] = (2.0f * a0 + 5.0f * a1) / 7.0f;
                alphaPal[7] = (a0 + 6.0f * a1) / 7.0f;
            }
            else
            {
                alphaPal[0] = (float)a0; alphaPal[1] = (float)a1;
                alphaPal[2] = (4.0f * a0 + a1) / 5.0f;
                alphaPal[3] = (3.0f * a0 + 2.0f * a1) / 5.0f;
                alphaPal[4] = (2.0f * a0 + 3.0f * a1) / 5.0f;
                alphaPal[5] = (a0 + 4.0f * a1) / 5.0f;
                alphaPal[6] = 0.0f;
                alphaPal[7] = 255.0f;
            }
        }
        for (i = 0; i < 16; i++)
        {
            unsigned idx;
            unsigned int bits = dx9c_Rd32(colorBlk + 4);
            if (i < 16)
            {
                // 2-bit indices are packed LSB-first across the 32-bit word.
                idx = (bits >> (i * 2)) & 3u;
            }
            else idx = 0;
            outPix[i][0] = pal[idx][0];
            outPix[i][1] = pal[idx][1];
            outPix[i][2] = pal[idx][2];
            outPix[i][3] = pal[idx][3];
            if (fmt == D3DFMT_DXT3 || fmt == D3DFMT_DXT2)
            {
                unsigned nib = (blk[i >> 1] >> ((i & 1) * 4)) & 0xFu;
                outPix[i][3] = (float)nib / 15.0f;
            }
            else if (fmt == D3DFMT_DXT5 || fmt == D3DFMT_DXT4)
            {
                // 3-bit indices LSB-first over bytes blk[2..7].
                unsigned bitpos = (unsigned)i * 3u;
                unsigned byteIdx = blk[2 + (bitpos >> 3)];
                unsigned next = blk[2 + (bitpos >> 3) + 1];
                unsigned aidx = ((byteIdx >> (bitpos & 7)) |
                                 (next << (8 - (bitpos & 7)))) & 7u;
                if (((bitpos & 7) <= 5)) aidx = (byteIdx >> (bitpos & 7)) & 7u;
                outPix[i][3] = alphaPal[aidx] / 255.0f;
            }
            (void)hasAlphaBlock;
        }
    }
}

// ---- DXT encode (simple min/max endpoints + nearest palette) ---------------

static void dx9c_EncodeDXTBlock(const float pix[16][4], D3DFORMAT fmt, unsigned char *outBlk)
{
    float mn[3], mx[3];
    float c0f[3], c1f[3], cpal[4][4];
    unsigned short c0, c1;
    unsigned int packedIdx = 0;
    int i, ch;
    BOOL hasTransparent = FALSE;
    for (ch = 0; ch < 3; ch++) { mn[ch] = 1e30f; mx[ch] = -1e30f; }
    for (i = 0; i < 16; i++)
    {
        if (pix[i][3] < 0.5f) hasTransparent = TRUE;
        for (ch = 0; ch < 3; ch++)
        {
            float v = dx9c_Clamp01(pix[i][ch]);
            if (v < mn[ch]) mn[ch] = v;
            if (v > mx[ch]) mx[ch] = v;
        }
    }
    c0 = dx9c_Encode565(mx[0], mx[1], mx[2]);
    c1 = dx9c_Encode565(mn[0], mn[1], mn[2]);
    if (fmt == D3DFMT_DXT1 && hasTransparent)
    {
        // 3-color + transparent mode needs c0 <= c1.
        if (c0 > c1) { unsigned short t = c0; c0 = c1; c1 = t; }
        if (c0 == c1) { if (c1 < 0xFFFF) c1++; else c0--; }
    }
    else
    {
        // 4-color mode needs c0 > c1.
        if (c0 < c1) { unsigned short t = c0; c0 = c1; c1 = t; }
        if (c0 == c1) { if (c1 > 0) c1--; else c0++; }
    }
    dx9c_Decode565(c0, c0f);
    dx9c_Decode565(c1, c1f);
    for (ch = 0; ch < 3; ch++)
    {
        cpal[0][ch] = c0f[ch];
        cpal[1][ch] = c1f[ch];
        cpal[2][ch] = 0.5f * (c0f[ch] + c1f[ch]);
        cpal[3][ch] = 0.5f * (c0f[ch] + c1f[ch]);
    }
    if (!(fmt == D3DFMT_DXT1 && hasTransparent))
    {
        for (ch = 0; ch < 3; ch++)
        {
            cpal[2][ch] = (2.0f * c0f[ch] + c1f[ch]) / 3.0f;
            cpal[3][ch] = (c0f[ch] + 2.0f * c1f[ch]) / 3.0f;
        }
    }
    for (i = 0; i < 16; i++)
    {
        unsigned best = 0;
        float bestD = 1e30f;
        unsigned cand;
        if (fmt == D3DFMT_DXT1 && hasTransparent && pix[i][3] < 0.5f)
        {
            best = 3;
        }
        else
        {
            unsigned maxCand = (fmt == D3DFMT_DXT1 && hasTransparent) ? 3u : 4u;
            for (cand = 0; cand < maxCand; cand++)
            {
                float dr = pix[i][0] - cpal[cand][0];
                float dg = pix[i][1] - cpal[cand][1];
                float db = pix[i][2] - cpal[cand][2];
                float d = dr * dr + dg * dg + db * db;
                if (d < bestD) { bestD = d; best = cand; }
            }
        }
        packedIdx |= (best << (i * 2));
    }
    if (fmt == D3DFMT_DXT1)
    {
        dx9c_Wr16(outBlk, c0);
        dx9c_Wr16(outBlk + 2, c1);
        dx9c_Wr32(outBlk + 4, packedIdx);
        return;
    }
    if (fmt == D3DFMT_DXT3 || fmt == D3DFMT_DXT2)
    {
        for (i = 0; i < 16; i++)
        {
            unsigned nib = dx9c_ToUNorm(pix[i][3], 15);
            if ((i & 1) == 0) outBlk[i >> 1] = (unsigned char)nib;
            else outBlk[i >> 1] |= (unsigned char)(nib << 4);
        }
        dx9c_Wr16(outBlk + 8, c0);
        dx9c_Wr16(outBlk + 10, c1);
        dx9c_Wr32(outBlk + 12, packedIdx);
        return;
    }
    // DXT5 / DXT4
    {
        unsigned amax = 0, amin = 255;
        float apal[8];
        unsigned char abits[6];
        int k;
        for (i = 0; i < 16; i++)
        {
            unsigned a = dx9c_ToUNorm(pix[i][3], 255);
            if (a > amax) amax = a;
            if (a < amin) amin = a;
        }
        if (amax == amin) { amax = 255; amin = 0; }
        apal[0] = (float)amax; apal[1] = (float)amin;
        apal[2] = (6.0f * amax + amin) / 7.0f;
        apal[3] = (5.0f * amax + 2.0f * amin) / 7.0f;
        apal[4] = (4.0f * amax + 3.0f * amin) / 7.0f;
        apal[5] = (3.0f * amax + 4.0f * amin) / 7.0f;
        apal[6] = (2.0f * amax + amin) / 7.0f;
        apal[7] = (amax + 6.0f * amin) / 7.0f;
        memset(abits, 0, sizeof(abits));
        for (i = 0; i < 16; i++)
        {
            unsigned best = 0;
            float bestD = 1e30f;
            unsigned cand;
            float av = dx9c_Clamp01(pix[i][3]) * 255.0f;
            for (cand = 0; cand < 8; cand++)
            {
                float d = av - apal[cand];
                d = d * d;
                if (d < bestD) { bestD = d; best = cand; }
            }
            {
                unsigned bitpos = (unsigned)i * 3u;
                unsigned bytePos = bitpos >> 3;
                unsigned shift = bitpos & 7u;
                abits[bytePos] |= (unsigned char)(best << shift);
                if (shift > 5 && bytePos + 1 < 6)
                    abits[bytePos + 1] |= (unsigned char)(best >> (8 - shift));
            }
        }
        outBlk[0] = (unsigned char)amax;
        outBlk[1] = (unsigned char)amin;
        for (k = 0; k < 6; k++) outBlk[2 + k] = abits[k];
        dx9c_Wr16(outBlk + 8, c0);
        dx9c_Wr16(outBlk + 10, c1);
        dx9c_Wr32(outBlk + 12, packedIdx);
    }
}

// ---- Generic per-pixel pack / unpack (uncompressed formats) ----------------

static HRESULT dx9c_UnpackPixel(const unsigned char *p, D3DFORMAT fmt, const PALETTEENTRY *pal, float out[4])
{
    out[0] = out[1] = out[2] = 0.0f;
    out[3] = 1.0f;
    switch (fmt)
    {
    case D3DFMT_A8R8G8B8: case D3DFMT_X8R8G8B8:
    {
        unsigned int v = dx9c_Rd32(p);
        out[0] = dx9c_FromUNorm((v >> 16) & 0xFFu, 255);
        out[1] = dx9c_FromUNorm((v >> 8) & 0xFFu, 255);
        out[2] = dx9c_FromUNorm(v & 0xFFu, 255);
        out[3] = (fmt == D3DFMT_X8R8G8B8) ? 1.0f : dx9c_FromUNorm((v >> 24) & 0xFFu, 255);
        return S_OK;
    }
    case D3DFMT_A8B8G8R8: case D3DFMT_X8B8G8R8:
    {
        unsigned int v = dx9c_Rd32(p);
        out[0] = dx9c_FromUNorm(v & 0xFFu, 255);
        out[1] = dx9c_FromUNorm((v >> 8) & 0xFFu, 255);
        out[2] = dx9c_FromUNorm((v >> 16) & 0xFFu, 255);
        out[3] = (fmt == D3DFMT_X8B8G8R8) ? 1.0f : dx9c_FromUNorm((v >> 24) & 0xFFu, 255);
        return S_OK;
    }
    case D3DFMT_R8G8B8:
        out[0] = dx9c_FromUNorm(p[0], 255);
        out[1] = dx9c_FromUNorm(p[1], 255);
        out[2] = dx9c_FromUNorm(p[2], 255);
        return S_OK;
    case D3DFMT_A2R10G10B10:
    {
        unsigned int v = dx9c_Rd32(p);
        out[0] = dx9c_FromUNorm((v >> 20) & 0x3FFu, 1023);
        out[1] = dx9c_FromUNorm((v >> 10) & 0x3FFu, 1023);
        out[2] = dx9c_FromUNorm(v & 0x3FFu, 1023);
        out[3] = dx9c_FromUNorm((v >> 30) & 3u, 3);
        return S_OK;
    }
    case D3DFMT_A2B10G10R10:
    {
        unsigned int v = dx9c_Rd32(p);
        out[0] = dx9c_FromUNorm(v & 0x3FFu, 1023);
        out[1] = dx9c_FromUNorm((v >> 10) & 0x3FFu, 1023);
        out[2] = dx9c_FromUNorm((v >> 20) & 0x3FFu, 1023);
        out[3] = dx9c_FromUNorm((v >> 30) & 3u, 3);
        return S_OK;
    }
    case D3DFMT_R5G6B5:
    {
        unsigned short v = dx9c_Rd16(p);
        out[0] = (float)dx9c_ExpandBits((v >> 11) & 31, 5) / 255.0f;
        out[1] = (float)dx9c_ExpandBits((v >> 5) & 63, 6) / 255.0f;
        out[2] = (float)dx9c_ExpandBits(v & 31, 5) / 255.0f;
        return S_OK;
    }
    case D3DFMT_X1R5G5B5: case D3DFMT_A1R5G5B5:
    {
        unsigned short v = dx9c_Rd16(p);
        out[0] = (float)dx9c_ExpandBits((v >> 10) & 31, 5) / 255.0f;
        out[1] = (float)dx9c_ExpandBits((v >> 5) & 31, 5) / 255.0f;
        out[2] = (float)dx9c_ExpandBits(v & 31, 5) / 255.0f;
        out[3] = (fmt == D3DFMT_X1R5G5B5) ? 1.0f : ((v >> 15) & 1u) ? 1.0f : 0.0f;
        return S_OK;
    }
    case D3DFMT_X4R4G4B4: case D3DFMT_A4R4G4B4:
    {
        unsigned short v = dx9c_Rd16(p);
        out[0] = (float)dx9c_ExpandBits((v >> 8) & 15, 4) / 255.0f;
        out[1] = (float)dx9c_ExpandBits((v >> 4) & 15, 4) / 255.0f;
        out[2] = (float)dx9c_ExpandBits(v & 15, 4) / 255.0f;
        out[3] = (fmt == D3DFMT_X4R4G4B4) ? 1.0f : (float)dx9c_ExpandBits((v >> 12) & 15, 4) / 255.0f;
        return S_OK;
    }
    case D3DFMT_R3G3B2:
        out[0] = (float)dx9c_ExpandBits((p[0] >> 5) & 7, 3) / 255.0f;
        out[1] = (float)dx9c_ExpandBits((p[0] >> 2) & 7, 3) / 255.0f;
        out[2] = (float)dx9c_ExpandBits(p[0] & 3, 2) / 255.0f;
        return S_OK;
    case D3DFMT_A8R3G3B2:
    {
        unsigned short v = dx9c_Rd16(p);
        out[0] = (float)dx9c_ExpandBits((v >> 5) & 7, 3) / 255.0f;
        out[1] = (float)dx9c_ExpandBits((v >> 2) & 7, 3) / 255.0f;
        out[2] = (float)dx9c_ExpandBits(v & 3, 2) / 255.0f;
        out[3] = dx9c_FromUNorm((v >> 8) & 0xFFu, 255);
        return S_OK;
    }
    case D3DFMT_L8:
        out[0] = out[1] = out[2] = dx9c_FromUNorm(p[0], 255);
        return S_OK;
    case D3DFMT_L16:
    {
        float l = dx9c_FromUNorm(dx9c_Rd16(p), 65535);
        out[0] = out[1] = out[2] = l;
        return S_OK;
    }
    case D3DFMT_A8:
        out[3] = dx9c_FromUNorm(p[0], 255);
        return S_OK;
    case D3DFMT_A8L8:
        out[0] = out[1] = out[2] = dx9c_FromUNorm(p[0], 255);
        out[3] = dx9c_FromUNorm(p[1], 255);
        return S_OK;
    case D3DFMT_A4L4:
        out[0] = out[1] = out[2] = (float)dx9c_ExpandBits(p[0] & 15, 4) / 255.0f;
        out[3] = (float)dx9c_ExpandBits((p[0] >> 4) & 15, 4) / 255.0f;
        return S_OK;
    case D3DFMT_P8:
    {
        if (!pal) return D3DERR_INVALIDCALL;
        out[0] = dx9c_FromUNorm(pal[p[0]].peRed, 255);
        out[1] = dx9c_FromUNorm(pal[p[0]].peGreen, 255);
        out[2] = dx9c_FromUNorm(pal[p[0]].peBlue, 255);
        out[3] = 1.0f;
        return S_OK;
    }
    case D3DFMT_G16R16:
    {
        unsigned int v = dx9c_Rd32(p);
        out[0] = dx9c_FromUNorm(v & 0xFFFFu, 65535);
        out[1] = dx9c_FromUNorm((v >> 16) & 0xFFFFu, 65535);
        return S_OK;
    }
    case D3DFMT_A16B16G16R16:
        out[0] = dx9c_FromUNorm(dx9c_Rd16(p + 0), 65535);
        out[1] = dx9c_FromUNorm(dx9c_Rd16(p + 2), 65535);
        out[2] = dx9c_FromUNorm(dx9c_Rd16(p + 4), 65535);
        out[3] = dx9c_FromUNorm(dx9c_Rd16(p + 6), 65535);
        return S_OK;
    case D3DFMT_R16F:
        out[0] = dx9c_HalfToFloat(dx9c_Rd16(p));
        return S_OK;
    case D3DFMT_G16R16F:
        out[0] = dx9c_HalfToFloat(dx9c_Rd16(p + 0));
        out[1] = dx9c_HalfToFloat(dx9c_Rd16(p + 2));
        return S_OK;
    case D3DFMT_A16B16G16R16F:
        out[0] = dx9c_HalfToFloat(dx9c_Rd16(p + 0));
        out[1] = dx9c_HalfToFloat(dx9c_Rd16(p + 2));
        out[2] = dx9c_HalfToFloat(dx9c_Rd16(p + 4));
        out[3] = dx9c_HalfToFloat(dx9c_Rd16(p + 6));
        return S_OK;
    case D3DFMT_R32F:
        memcpy(&out[0], p, 4);
        return S_OK;
    case D3DFMT_G32R32F:
        memcpy(&out[0], p + 0, 4);
        memcpy(&out[1], p + 4, 4);
        return S_OK;
    case D3DFMT_A32B32G32R32F:
        memcpy(&out[0], p + 0, 4);
        memcpy(&out[1], p + 4, 4);
        memcpy(&out[2], p + 8, 4);
        memcpy(&out[3], p + 12, 4);
        return S_OK;
    default:
        return E_NOTIMPL;
    }
}

static HRESULT dx9c_PackPixel(unsigned char *p, D3DFORMAT fmt, const float in[4], const PALETTEENTRY *pal)
{
    switch (fmt)
    {
    case D3DFMT_A8R8G8B8: case D3DFMT_X8R8G8B8:
    {
        unsigned int v = (dx9c_ToUNorm(in[0], 255) << 16) |
                         (dx9c_ToUNorm(in[1], 255) << 8) |
                         dx9c_ToUNorm(in[2], 255) |
                         ((fmt == D3DFMT_X8R8G8B8 ? 0xFFu : dx9c_ToUNorm(in[3], 255)) << 24);
        dx9c_Wr32(p, v);
        return S_OK;
    }
    case D3DFMT_A8B8G8R8: case D3DFMT_X8B8G8R8:
    {
        unsigned int v = dx9c_ToUNorm(in[0], 255) |
                         (dx9c_ToUNorm(in[1], 255) << 8) |
                         (dx9c_ToUNorm(in[2], 255) << 16) |
                         ((fmt == D3DFMT_X8B8G8R8 ? 0xFFu : dx9c_ToUNorm(in[3], 255)) << 24);
        dx9c_Wr32(p, v);
        return S_OK;
    }
    case D3DFMT_R8G8B8:
        p[0] = (unsigned char)dx9c_ToUNorm(in[0], 255);
        p[1] = (unsigned char)dx9c_ToUNorm(in[1], 255);
        p[2] = (unsigned char)dx9c_ToUNorm(in[2], 255);
        return S_OK;
    case D3DFMT_A2R10G10B10:
    {
        unsigned int v = (dx9c_ToUNorm(in[0], 1023) << 20) |
                         (dx9c_ToUNorm(in[1], 1023) << 10) |
                         dx9c_ToUNorm(in[2], 1023) |
                         (dx9c_ToUNorm(in[3], 3) << 30);
        dx9c_Wr32(p, v);
        return S_OK;
    }
    case D3DFMT_A2B10G10R10:
    {
        unsigned int v = dx9c_ToUNorm(in[0], 1023) |
                         (dx9c_ToUNorm(in[1], 1023) << 10) |
                         (dx9c_ToUNorm(in[2], 1023) << 20) |
                         (dx9c_ToUNorm(in[3], 3) << 30);
        dx9c_Wr32(p, v);
        return S_OK;
    }
    case D3DFMT_R5G6B5:
        dx9c_Wr16(p, dx9c_Encode565(in[0], in[1], in[2]));
        return S_OK;
    case D3DFMT_X1R5G5B5: case D3DFMT_A1R5G5B5:
    {
        unsigned short v = (unsigned short)((dx9c_ToUNorm(in[0], 31) << 10) |
                                            (dx9c_ToUNorm(in[1], 31) << 5) |
                                            dx9c_ToUNorm(in[2], 31) |
                                            ((fmt == D3DFMT_X1R5G5B5 || in[3] >= 0.5f) ? 0x8000u : 0u));
        dx9c_Wr16(p, v);
        return S_OK;
    }
    case D3DFMT_X4R4G4B4: case D3DFMT_A4R4G4B4:
    {
        unsigned short v = (unsigned short)((dx9c_ToUNorm(in[0], 15) << 8) |
                                            (dx9c_ToUNorm(in[1], 15) << 4) |
                                            dx9c_ToUNorm(in[2], 15) |
                                            (((fmt == D3DFMT_X4R4G4B4 ? 15u : dx9c_ToUNorm(in[3], 15))) << 12));
        dx9c_Wr16(p, v);
        return S_OK;
    }
    case D3DFMT_R3G3B2:
        p[0] = (unsigned char)((dx9c_ToUNorm(in[0], 7) << 5) |
                               (dx9c_ToUNorm(in[1], 7) << 2) |
                               dx9c_ToUNorm(in[2], 3));
        return S_OK;
    case D3DFMT_A8R3G3B2:
    {
        unsigned short v = (unsigned short)((dx9c_ToUNorm(in[3], 255) << 8) |
                                            (dx9c_ToUNorm(in[0], 7) << 5) |
                                            (dx9c_ToUNorm(in[1], 7) << 2) |
                                            dx9c_ToUNorm(in[2], 3));
        dx9c_Wr16(p, v);
        return S_OK;
    }
    case D3DFMT_L8:
        p[0] = (unsigned char)dx9c_ToUNorm(dx9c_Lum(in[0], in[1], in[2]), 255);
        return S_OK;
    case D3DFMT_L16:
        dx9c_Wr16(p, (unsigned short)dx9c_ToUNorm(dx9c_Lum(in[0], in[1], in[2]), 65535));
        return S_OK;
    case D3DFMT_A8:
        p[0] = (unsigned char)dx9c_ToUNorm(in[3], 255);
        return S_OK;
    case D3DFMT_A8L8:
        p[0] = (unsigned char)dx9c_ToUNorm(dx9c_Lum(in[0], in[1], in[2]), 255);
        p[1] = (unsigned char)dx9c_ToUNorm(in[3], 255);
        return S_OK;
    case D3DFMT_A4L4:
        p[0] = (unsigned char)((dx9c_ToUNorm(in[3], 15) << 4) |
                               dx9c_ToUNorm(dx9c_Lum(in[0], in[1], in[2]), 15));
        return S_OK;
    case D3DFMT_P8:
    {
        int i, best = 0;
        float bestD = 1e30f;
        if (!pal) return D3DERR_INVALIDCALL;
        for (i = 0; i < 256; i++)
        {
            float dr = in[0] * 255.0f - (float)pal[i].peRed;
            float dg = in[1] * 255.0f - (float)pal[i].peGreen;
            float db = in[2] * 255.0f - (float)pal[i].peBlue;
            float d = dr * dr + dg * dg + db * db;
            if (d < bestD) { bestD = d; best = i; }
        }
        p[0] = (unsigned char)best;
        return S_OK;
    }
    case D3DFMT_G16R16:
        dx9c_Wr32(p, (dx9c_ToUNorm(in[1], 65535) << 16) | dx9c_ToUNorm(in[0], 65535));
        return S_OK;
    case D3DFMT_A16B16G16R16:
        dx9c_Wr16(p + 0, (unsigned short)dx9c_ToUNorm(in[0], 65535));
        dx9c_Wr16(p + 2, (unsigned short)dx9c_ToUNorm(in[1], 65535));
        dx9c_Wr16(p + 4, (unsigned short)dx9c_ToUNorm(in[2], 65535));
        dx9c_Wr16(p + 6, (unsigned short)dx9c_ToUNorm(in[3], 65535));
        return S_OK;
    case D3DFMT_R16F:
        dx9c_Wr16(p, dx9c_FloatToHalf(in[0]));
        return S_OK;
    case D3DFMT_G16R16F:
        dx9c_Wr16(p + 0, dx9c_FloatToHalf(in[0]));
        dx9c_Wr16(p + 2, dx9c_FloatToHalf(in[1]));
        return S_OK;
    case D3DFMT_A16B16G16R16F:
        dx9c_Wr16(p + 0, dx9c_FloatToHalf(in[0]));
        dx9c_Wr16(p + 2, dx9c_FloatToHalf(in[1]));
        dx9c_Wr16(p + 4, dx9c_FloatToHalf(in[2]));
        dx9c_Wr16(p + 6, dx9c_FloatToHalf(in[3]));
        return S_OK;
    case D3DFMT_R32F:
        memcpy(p, &in[0], 4);
        return S_OK;
    case D3DFMT_G32R32F:
        memcpy(p + 0, &in[0], 4);
        memcpy(p + 4, &in[1], 4);
        return S_OK;
    case D3DFMT_A32B32G32R32F:
        memcpy(p + 0, &in[0], 4);
        memcpy(p + 4, &in[1], 4);
        memcpy(p + 8, &in[2], 4);
        memcpy(p + 12, &in[3], 4);
        return S_OK;
    default:
        return E_NOTIMPL;
    }
}

// ---- Source reader with DXT block cache ------------------------------------

struct dx9c_SrcReader
{
    const unsigned char *base;
    D3DFORMAT fmt;
    UINT pitch; // bytes per row (uncompressed) or per block-row (DXT)
    const PALETTEENTRY *pal;
    int blockX, blockY;
    BOOL blockValid;
    float blockPix[16][4];
};

static HRESULT dx9c_ReadPixel(dx9c_SrcReader *r, int x, int y, float out[4])
{
    if (dx9c_IsDXT(r->fmt))
    {
        int bx = x >> 2, by = y >> 2;
        int bb = dx9c_DXTBlockBytes(r->fmt);
        if (!r->blockValid || bx != r->blockX || by != r->blockY)
        {
            const unsigned char *bp = r->base + (UINT)by * r->pitch + (UINT)bx * (UINT)bb;
            dx9c_DecodeDXTBlock(bp, r->fmt, r->blockPix);
            r->blockX = bx;
            r->blockY = by;
            r->blockValid = TRUE;
        }
        {
            int idx = ((y & 3) << 2) | (x & 3);
            out[0] = r->blockPix[idx][0];
            out[1] = r->blockPix[idx][1];
            out[2] = r->blockPix[idx][2];
            out[3] = r->blockPix[idx][3];
        }
        return S_OK;
    }
    {
        int bpp = dx9c_BPP(r->fmt);
        if (bpp <= 0) return E_NOTIMPL;
        return dx9c_UnpackPixel(r->base + (UINT)y * r->pitch + (UINT)x * (UINT)bpp,
                                r->fmt, r->pal, out);
    }
}

// Sample srcRect (in absolute src pixel coords) for dest pixel (dx,dy) of a
// dstW x dstH destination.  srcRectW/H are the rect dimensions.
static HRESULT dx9c_SampleSrc(dx9c_SrcReader *r, long srcL, long srcT, UINT srcRectW, UINT srcRectH,
                              UINT dstW, UINT dstH, UINT dx, UINT dy, DWORD filter, float out[4])
{
    float u, v;
    int x0, y0, x1, y1;
    if (srcRectW == dstW && srcRectH == dstH)
    {
        return dx9c_ReadPixel(r, (int)(srcL + (long)dx), (int)(srcT + (long)dy), out);
    }
    if (filter == D3DX_FILTER_POINT || filter == D3DX_FILTER_NONE)
    {
        int sx = (int)(srcL + (long)((dx * srcRectW) / (dstW ? dstW : 1)));
        int sy = (int)(srcT + (long)((dy * srcRectH) / (dstH ? dstH : 1)));
        return dx9c_ReadPixel(r, sx, sy, out);
    }
    // Continuous pixel-center mapping.
    u = ((float)dx + 0.5f) * (float)srcRectW / (float)(dstW ? dstW : 1) - 0.5f;
    v = ((float)dy + 0.5f) * (float)srcRectH / (float)(dstH ? dstH : 1) - 0.5f;
    if (srcRectW <= dstW && srcRectH <= dstH)
    {
        // Upsampling: bilinear.
        int xi = (int)floor(u), yi = (int)floor(v);
        float fx = u - (float)xi, fy = v - (float)yi;
        float c00[4], c10[4], c01[4], c11[4];
        HRESULT hr;
        int xa = dx9c_ClampInt(xi, 0, (int)srcRectW - 1);
        int xb = dx9c_ClampInt(xi + 1, 0, (int)srcRectW - 1);
        int ya = dx9c_ClampInt(yi, 0, (int)srcRectH - 1);
        int yb = dx9c_ClampInt(yi + 1, 0, (int)srcRectH - 1);
        hr = dx9c_ReadPixel(r, (int)srcL + xa, (int)srcT + ya, c00); if (FAILED(hr)) return hr;
        hr = dx9c_ReadPixel(r, (int)srcL + xb, (int)srcT + ya, c10); if (FAILED(hr)) return hr;
        hr = dx9c_ReadPixel(r, (int)srcL + xa, (int)srcT + yb, c01); if (FAILED(hr)) return hr;
        hr = dx9c_ReadPixel(r, (int)srcL + xb, (int)srcT + yb, c11); if (FAILED(hr)) return hr;
        for (int c = 0; c < 4; c++)
        {
            float top = c00[c] + (c10[c] - c00[c]) * fx;
            float bot = c01[c] + (c11[c] - c01[c]) * fx;
            out[c] = top + (bot - top) * fy;
        }
        return S_OK;
    }
    // Downsampling: box average over the source footprint.
    x0 = (int)(((float)dx * (float)srcRectW) / (float)dstW);
    x1 = (int)ceilf(((float)dx + 1.0f) * (float)srcRectW / (float)dstW) - 1;
    y0 = (int)(((float)dy * (float)srcRectH) / (float)dstH);
    y1 = (int)ceilf(((float)dy + 1.0f) * (float)srcRectH / (float)dstH) - 1;
    x0 = dx9c_ClampInt(x0, 0, (int)srcRectW - 1);
    x1 = dx9c_ClampInt(x1, x0, (int)srcRectW - 1);
    y0 = dx9c_ClampInt(y0, 0, (int)srcRectH - 1);
    y1 = dx9c_ClampInt(y1, y0, (int)srcRectH - 1);
    {
        float acc[4] = {0, 0, 0, 0};
        int sx, sy;
        unsigned count = 0;
        for (sy = y0; sy <= y1; sy++)
        {
            for (sx = x0; sx <= x1; sx++)
            {
                float px[4];
                HRESULT hr = dx9c_ReadPixel(r, (int)srcL + sx, (int)srcT + sy, px);
                if (FAILED(hr)) return hr;
                acc[0] += px[0]; acc[1] += px[1]; acc[2] += px[2]; acc[3] += px[3];
                count++;
            }
        }
        if (!count) return dx9c_ReadPixel(r, (int)srcL + x0, (int)srcT + y0, out);
        out[0] = acc[0] / (float)count;
        out[1] = acc[1] / (float)count;
        out[2] = acc[2] / (float)count;
        out[3] = acc[3] / (float)count;
        return S_OK;
    }
}

static void dx9c_ApplyColorKey(float rgba[4], D3DCOLOR colorKey)
{
    unsigned char tmp[4];
    unsigned int v;
    if (!colorKey) return;
    dx9c_PackPixel(tmp, D3DFMT_A8R8G8B8, rgba, NULL);
    memcpy(&v, tmp, 4);
    if (v == (unsigned int)colorKey)
    {
        rgba[0] = rgba[1] = rgba[2] = rgba[3] = 0.0f;
    }
}

// Encode a strip of up to 4 rows (rowStride = dstW floats) into a locked
// DXT surface.  y0 is the surface-relative top row of the strip (multiple
// of 4 in all our callers).
static void dx9c_WriteDXTStrip(unsigned char *dstBase, INT dstPitch, D3DFORMAT fmt,
                               UINT dstW, UINT y0, const float *strip, UINT validRows)
{
    int bb = dx9c_DXTBlockBytes(fmt);
    UINT blocksX = (dstW + 3) / 4;
    UINT by;
    for (by = 0; by * 4 < validRows; by++)
    {
        UINT bx;
        for (bx = 0; bx < blocksX; bx++)
        {
            float blk[16][4];
            unsigned char enc[16];
            int xx, yy;
            for (yy = 0; yy < 4; yy++)
            {
                UINT row = by * 4 + (UINT)yy;
                if (row >= validRows) row = validRows - 1;
                for (xx = 0; xx < 4; xx++)
                {
                    UINT col = bx * 4 + (UINT)xx;
                    if (col >= dstW) col = dstW - 1;
                    {
                        const float *p = strip + (row * dstW + col) * 4;
                        blk[yy * 4 + xx][0] = p[0];
                        blk[yy * 4 + xx][1] = p[1];
                        blk[yy * 4 + xx][2] = p[2];
                        blk[yy * 4 + xx][3] = p[3];
                    }
                }
            }
            dx9c_EncodeDXTBlock(blk, fmt, enc);
            memcpy(dstBase + (y0 + by * 4) / 4 * (UINT)dstPitch + bx * (UINT)bb, enc, (size_t)bb);
        }
    }
}

// Core surface load: reader -> locked destination surface.
static HRESULT dx9c_LoadSurfaceCore(LPDIRECT3DSURFACE9 pDestSurface, CONST PALETTEENTRY *pDestPalette,
                                    CONST RECT *pDestRect, dx9c_SrcReader *src,
                                    UINT srcImgW, UINT srcImgH, CONST PALETTEENTRY *pSrcPalette,
                                    CONST RECT *pSrcRect, DWORD Filter, D3DCOLOR ColorKey)
{
    D3DSURFACE_DESC desc;
    RECT dstRect, srcRect;
    D3DLOCKED_RECT locked;
    HRESULT hr;
    UINT dstW, dstH, srcW, srcH;
    int bpp;
    (void)pSrcPalette;
    if (!pDestSurface || !src) return D3DERR_INVALIDCALL;
    hr = pDestSurface->GetDesc(&desc);
    if (FAILED(hr)) return hr;
    if (pDestRect)
    {
        dstRect = *pDestRect;
    }
    else
    {
        dstRect.left = 0; dstRect.top = 0;
        dstRect.right = (LONG)desc.Width; dstRect.bottom = (LONG)desc.Height;
    }
    if (dstRect.left < 0 || dstRect.top < 0 ||
        dstRect.right > (LONG)desc.Width || dstRect.bottom > (LONG)desc.Height ||
        dstRect.right <= dstRect.left || dstRect.bottom <= dstRect.top)
        return D3DERR_INVALIDCALL;
    dstW = (UINT)(dstRect.right - dstRect.left);
    dstH = (UINT)(dstRect.bottom - dstRect.top);
    if (pSrcRect)
    {
        srcRect = *pSrcRect;
    }
    else
    {
        srcRect.left = 0; srcRect.top = 0;
        srcRect.right = (LONG)(srcImgW ? srcImgW : dstW);
        srcRect.bottom = (LONG)(srcImgH ? srcImgH : dstH);
    }
    if (srcRect.left < 0 || srcRect.top < 0 ||
        srcRect.right <= srcRect.left || srcRect.bottom <= srcRect.top)
        return D3DERR_INVALIDCALL;
    if (srcImgW && (UINT)srcRect.right > srcImgW) return D3DERR_INVALIDCALL;
    if (srcImgH && (UINT)srcRect.bottom > srcImgH) return D3DERR_INVALIDCALL;
    srcW = (UINT)(srcRect.right - srcRect.left);
    srcH = (UINT)(srcRect.bottom - srcRect.top);
    bpp = dx9c_BPP(desc.Format);

    hr = pDestSurface->LockRect(&locked, pDestRect, 0);
    if (FAILED(hr)) return hr;
    if (!locked.pBits)
    {
        pDestSurface->UnlockRect();
        return D3DERR_INVALIDCALL;
    }
    if (dx9c_IsDXT(desc.Format))
    {
        float *strip = (float *)malloc(sizeof(float) * 4 * dstW * 4);
        UINT y;
        if (!strip)
        {
            pDestSurface->UnlockRect();
            return E_OUTOFMEMORY;
        }
        for (y = 0; y < dstH; y += 4)
        {
            UINT rows = (dstH - y < 4) ? (dstH - y) : 4;
            UINT xx, yy;
            for (yy = 0; yy < rows; yy++)
            {
                for (xx = 0; xx < dstW; xx++)
                {
                    float *out = strip + (yy * dstW + xx) * 4;
                    hr = dx9c_SampleSrc(src, srcRect.left, srcRect.top, srcW, srcH,
                                        dstW, dstH, xx, y + yy, Filter, out);
                    if (SUCCEEDED(hr)) dx9c_ApplyColorKey(out, ColorKey);
                }
            }
            if (FAILED(hr)) break;
            dx9c_WriteDXTStrip((unsigned char *)locked.pBits, locked.Pitch, desc.Format,
                               dstW, y, strip, rows);
        }
        free(strip);
    }
    else
    {
        UINT x, y;
        if (bpp <= 0)
        {
            pDestSurface->UnlockRect();
            return E_NOTIMPL;
        }
        for (y = 0; y < dstH && SUCCEEDED(hr); y++)
        {
            unsigned char *row = (unsigned char *)locked.pBits + (size_t)y * (size_t)locked.Pitch;
            for (x = 0; x < dstW; x++)
            {
                float px[4];
                hr = dx9c_SampleSrc(src, srcRect.left, srcRect.top, srcW, srcH,
                                    dstW, dstH, x, y, Filter, px);
                if (FAILED(hr)) break;
                dx9c_ApplyColorKey(px, ColorKey);
                hr = dx9c_PackPixel(row + (size_t)x * (UINT)bpp, desc.Format, px, pDestPalette);
                if (FAILED(hr)) break;
            }
        }
    }
    pDestSurface->UnlockRect();
    return hr;
}

extern "C" HRESULT WINAPI D3DXLoadSurfaceFromMemory(LPDIRECT3DSURFACE9 pDestSurface,
    CONST PALETTEENTRY *pDestPalette, CONST RECT *pDestRect, LPCVOID pSrcMemory,
    D3DFORMAT SrcFormat, UINT SrcPitch, CONST PALETTEENTRY *pSrcPalette,
    CONST RECT *pSrcRect, DWORD Filter, D3DCOLOR ColorKey)
{
    dx9c_SrcReader r;
    UINT srcImgW = 0, srcImgH = 0;
    if (!pDestSurface || !pSrcMemory) return D3DERR_INVALIDCALL;
    // Image dimensions: from srcRect if given, else dest-rect size (the
    // caller passes one mip level per call, as in D3DTexture.cpp).
    if (pSrcRect)
    {
        srcImgW = (UINT)(pSrcRect->right > pSrcRect->left ? pSrcRect->right : 0);
        srcImgH = (UINT)(pSrcRect->bottom > pSrcRect->top ? pSrcRect->bottom : 0);
    }
    memset(&r, 0, sizeof(r));
    r.base = (const unsigned char *)pSrcMemory;
    r.fmt = SrcFormat;
    r.pitch = SrcPitch;
    r.pal = pSrcPalette;
    return dx9c_LoadSurfaceCore(pDestSurface, pDestPalette, pDestRect, &r,
                                srcImgW, srcImgH, pSrcPalette, pSrcRect, Filter, ColorKey);
}

extern "C" HRESULT WINAPI D3DXLoadSurfaceFromSurface(LPDIRECT3DSURFACE9 pDestSurface,
    CONST PALETTEENTRY *pDestPalette, CONST RECT *pDestRect, LPDIRECT3DSURFACE9 pSrcSurface,
    CONST PALETTEENTRY *pSrcPalette, CONST RECT *pSrcRect, DWORD Filter, D3DCOLOR ColorKey)
{
    D3DSURFACE_DESC srcDesc;
    D3DLOCKED_RECT srcLocked;
    dx9c_SrcReader r;
    HRESULT hr;
    if (!pDestSurface || !pSrcSurface) return D3DERR_INVALIDCALL;
    hr = pSrcSurface->GetDesc(&srcDesc);
    if (FAILED(hr)) return hr;
    hr = pSrcSurface->LockRect(&srcLocked, pSrcRect, 0);
    if (FAILED(hr)) return hr;
    memset(&r, 0, sizeof(r));
    r.base = (const unsigned char *)srcLocked.pBits;
    r.fmt = srcDesc.Format;
    r.pitch = (UINT)srcLocked.Pitch;
    r.pal = pSrcPalette;
    // When the source was locked with a rect, pBits is rect-relative;
    // compensate by passing a zero-based effective rect to the core.
    if (pSrcRect)
    {
        RECT adj;
        adj.left = 0; adj.top = 0;
        adj.right = pSrcRect->right - pSrcRect->left;
        adj.bottom = pSrcRect->bottom - pSrcRect->top;
        hr = dx9c_LoadSurfaceCore(pDestSurface, pDestPalette, pDestRect, &r,
                                  srcDesc.Width, srcDesc.Height, pSrcPalette, &adj, Filter, ColorKey);
    }
    else
    {
        hr = dx9c_LoadSurfaceCore(pDestSurface, pDestPalette, pDestRect, &r,
                                  srcDesc.Width, srcDesc.Height, pSrcPalette, NULL, Filter, ColorKey);
    }
    pSrcSurface->UnlockRect();
    return hr;
}

// ============================================================================
// Texture creation (forward to device; D3DX_DEFAULT levels -> 0 = full chain)
// ============================================================================

extern "C" HRESULT WINAPI D3DXCreateTexture(LPDIRECT3DDEVICE9 pDevice, UINT Width, UINT Height,
    UINT MipLevels, DWORD Usage, D3DFORMAT Format, D3DPOOL Pool, LPDIRECT3DTEXTURE9 *ppTexture)
{
    if (!pDevice || !ppTexture) return E_INVALIDARG;
    *ppTexture = NULL;
    return pDevice->CreateTexture(Width, Height, MipLevels == D3DX_DEFAULT ? 0 : MipLevels,
                                  Usage, Format, Pool, ppTexture, NULL);
}

extern "C" HRESULT WINAPI D3DXCreateCubeTexture(LPDIRECT3DDEVICE9 pDevice, UINT Size,
    UINT MipLevels, DWORD Usage, D3DFORMAT Format, D3DPOOL Pool, LPDIRECT3DCUBETEXTURE9 *ppCubeTexture)
{
    if (!pDevice || !ppCubeTexture) return E_INVALIDARG;
    *ppCubeTexture = NULL;
    return pDevice->CreateCubeTexture(Size, MipLevels == D3DX_DEFAULT ? 0 : MipLevels,
                                      Usage, Format, Pool, ppCubeTexture, NULL);
}

extern "C" HRESULT WINAPI D3DXCreateVolumeTexture(LPDIRECT3DDEVICE9 pDevice, UINT Width, UINT Height,
    UINT Depth, UINT MipLevels, DWORD Usage, D3DFORMAT Format, D3DPOOL Pool,
    LPDIRECT3DVOLUMETEXTURE9 *ppVolumeTexture)
{
    if (!pDevice || !ppVolumeTexture) return E_INVALIDARG;
    *ppVolumeTexture = NULL;
    return pDevice->CreateVolumeTexture(Width, Height, Depth, MipLevels == D3DX_DEFAULT ? 0 : MipLevels,
                                        Usage, Format, Pool, ppVolumeTexture, NULL);
}

extern "C" HRESULT WINAPI D3DXCheckTextureRequirements(LPDIRECT3DDEVICE9 pDevice, UINT *pWidth,
    UINT *pHeight, UINT *pNumMipLevels, DWORD Usage, D3DFORMAT *pFormat, D3DPOOL Pool)
{
    (void)pDevice; (void)pWidth; (void)pHeight; (void)pNumMipLevels;
    (void)Usage; (void)pFormat; (void)Pool;
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXCheckCubeTextureRequirements(LPDIRECT3DDEVICE9 pDevice, UINT *pSize,
    UINT *pNumMipLevels, DWORD Usage, D3DFORMAT *pFormat, D3DPOOL Pool)
{
    (void)pDevice; (void)pSize; (void)pNumMipLevels; (void)Usage; (void)pFormat; (void)Pool;
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXCheckVolumeTextureRequirements(LPDIRECT3DDEVICE9 pDevice, UINT *pWidth,
    UINT *pHeight, UINT *pDepth, UINT *pNumMipLevels, DWORD Usage, D3DFORMAT *pFormat, D3DPOOL Pool)
{
    (void)pDevice; (void)pWidth; (void)pHeight; (void)pDepth; (void)pNumMipLevels;
    (void)Usage; (void)pFormat; (void)Pool;
    return S_OK;
}

// ============================================================================
// D3DXFilterTexture — generate sublevels from previous level (box / point)
// ============================================================================

static HRESULT dx9c_GenerateMipFromReader(dx9c_SrcReader *src, UINT srcW, UINT srcH,
                                          unsigned char *dstBits, INT dstPitch, D3DFORMAT dstFmt,
                                          UINT dstW, UINT dstH, DWORD filter)
{
    if (dx9c_IsDXT(dstFmt))
    {
        float *strip = (float *)malloc(sizeof(float) * 4 * dstW * 4);
        UINT y;
        HRESULT hr = S_OK;
        if (!strip) return E_OUTOFMEMORY;
        for (y = 0; y < dstH && SUCCEEDED(hr); y += 4)
        {
            UINT rows = (dstH - y < 4) ? (dstH - y) : 4;
            UINT xx, yy;
            for (yy = 0; yy < rows; yy++)
            {
                for (xx = 0; xx < dstW; xx++)
                {
                    // Reuse the box/point sampling via a 1-level mapping:
                    // evaluate manually below instead of dx9c_SampleSrc
                    // (which expects a rect inside a larger image).
                    float *out = strip + (yy * dstW + xx) * 4;
                    UINT dy = y + yy;
                    if (filter == D3DX_FILTER_POINT)
                    {
                        int sx = dx9c_ClampInt((int)(xx * 2), 0, (int)srcW - 1);
                        int sy = dx9c_ClampInt((int)(dy * 2), 0, (int)srcH - 1);
                        hr = dx9c_ReadPixel(src, sx, sy, out);
                    }
                    else
                    {
                        int sx0 = dx9c_ClampInt((int)(xx * 2), 0, (int)srcW - 1);
                        int sx1 = dx9c_ClampInt((int)(xx * 2 + 1), 0, (int)srcW - 1);
                        int sy0 = dx9c_ClampInt((int)(dy * 2), 0, (int)srcH - 1);
                        int sy1 = dx9c_ClampInt((int)(dy * 2 + 1), 0, (int)srcH - 1);
                        float acc[4] = {0, 0, 0, 0};
                        int sx, sy;
                        unsigned count = 0;
                        for (sy = sy0; sy <= sy1; sy++)
                        {
                            for (sx = sx0; sx <= sx1; sx++)
                            {
                                float px[4];
                                hr = dx9c_ReadPixel(src, sx, sy, px);
                                if (FAILED(hr)) break;
                                acc[0] += px[0]; acc[1] += px[1]; acc[2] += px[2]; acc[3] += px[3];
                                count++;
                            }
                            if (FAILED(hr)) break;
                        }
                        if (count)
                        {
                            out[0] = acc[0] / (float)count;
                            out[1] = acc[1] / (float)count;
                            out[2] = acc[2] / (float)count;
                            out[3] = acc[3] / (float)count;
                        }
                    }
                    if (FAILED(hr)) break;
                }
                if (FAILED(hr)) break;
            }
            if (FAILED(hr)) break;
            dx9c_WriteDXTStrip(dstBits, dstPitch, dstFmt, dstW, y, strip, rows);
        }
        free(strip);
        return hr;
    }
    {
        int bpp = dx9c_BPP(dstFmt);
        UINT x, y;
        HRESULT hr = S_OK;
        if (bpp <= 0) return E_NOTIMPL;
        for (y = 0; y < dstH && SUCCEEDED(hr); y++)
        {
            unsigned char *row = dstBits + (size_t)y * (size_t)dstPitch;
            for (x = 0; x < dstW; x++)
            {
                float out[4];
                if (filter == D3DX_FILTER_POINT)
                {
                    int sx = dx9c_ClampInt((int)(x * 2), 0, (int)srcW - 1);
                    int sy = dx9c_ClampInt((int)(y * 2), 0, (int)srcH - 1);
                    hr = dx9c_ReadPixel(src, sx, sy, out);
                }
                else
                {
                    int sx0 = dx9c_ClampInt((int)(x * 2), 0, (int)srcW - 1);
                    int sx1 = dx9c_ClampInt((int)(x * 2 + 1), 0, (int)srcW - 1);
                    int sy0 = dx9c_ClampInt((int)(y * 2), 0, (int)srcH - 1);
                    int sy1 = dx9c_ClampInt((int)(y * 2 + 1), 0, (int)srcH - 1);
                    float acc[4] = {0, 0, 0, 0};
                    int sx, sy;
                    unsigned count = 0;
                    for (sy = sy0; sy <= sy1 && SUCCEEDED(hr); sy++)
                    {
                        for (sx = sx0; sx <= sx1; sx++)
                        {
                            float px[4];
                            hr = dx9c_ReadPixel(src, sx, sy, px);
                            if (FAILED(hr)) break;
                            acc[0] += px[0]; acc[1] += px[1]; acc[2] += px[2]; acc[3] += px[3];
                            count++;
                        }
                    }
                    if (count)
                    {
                        out[0] = acc[0] / (float)count;
                        out[1] = acc[1] / (float)count;
                        out[2] = acc[2] / (float)count;
                        out[3] = acc[3] / (float)count;
                    }
                    else out[0] = out[1] = out[2] = out[3] = 0.0f;
                }
                if (FAILED(hr)) break;
                hr = dx9c_PackPixel(row + (size_t)x * (UINT)bpp, dstFmt, out, NULL);
                if (FAILED(hr)) break;
            }
        }
        return hr;
    }
}

static HRESULT dx9c_FilterSurfaceChain(LPDIRECT3DBASETEXTURE9 pBase, UINT srcLevel, DWORD filter, BOOL isCube)
{
    DWORD levels = pBase->GetLevelCount();
    UINT start = (srcLevel == D3DX_DEFAULT) ? 0 : srcLevel;
    UINT face;
    UINT numFaces = isCube ? 6 : 1;
    if (levels <= 1) return S_OK;
    if (start >= levels) return E_INVALIDARG;
    for (face = 0; face < numFaces; face++)
    {
        UINT level;
        for (level = start + 1; level < levels; level++)
        {
            LPDIRECT3DSURFACE9 prevSurf = NULL, dstSurf = NULL;
            D3DSURFACE_DESC prevDesc, dstDesc;
            D3DLOCKED_RECT prevLock, dstLock;
            HRESULT hr;
            dx9c_SrcReader r;
            if (isCube)
            {
                hr = ((LPDIRECT3DCUBETEXTURE9)pBase)->GetCubeMapSurface((D3DCUBEMAP_FACES)face, level - 1, &prevSurf);
                if (FAILED(hr)) return hr;
                hr = ((LPDIRECT3DCUBETEXTURE9)pBase)->GetCubeMapSurface((D3DCUBEMAP_FACES)face, level, &dstSurf);
            }
            else
            {
                hr = ((LPDIRECT3DTEXTURE9)pBase)->GetSurfaceLevel(level - 1, &prevSurf);
                if (FAILED(hr)) return hr;
                hr = ((LPDIRECT3DTEXTURE9)pBase)->GetSurfaceLevel(level, &dstSurf);
            }
            if (FAILED(hr)) { if (prevSurf) prevSurf->Release(); return hr; }
            hr = prevSurf->GetDesc(&prevDesc);
            if (SUCCEEDED(hr)) hr = dstSurf->GetDesc(&dstDesc);
            if (SUCCEEDED(hr)) hr = prevSurf->LockRect(&prevLock, NULL, 0);
            if (SUCCEEDED(hr)) hr = dstSurf->LockRect(&dstLock, NULL, 0);
            if (SUCCEEDED(hr))
            {
                memset(&r, 0, sizeof(r));
                r.base = (const unsigned char *)prevLock.pBits;
                r.fmt = prevDesc.Format;
                r.pitch = (UINT)prevLock.Pitch;
                hr = dx9c_GenerateMipFromReader(&r, prevDesc.Width, prevDesc.Height,
                                                (unsigned char *)dstLock.pBits, dstLock.Pitch,
                                                dstDesc.Format, dstDesc.Width, dstDesc.Height, filter);
                dstSurf->UnlockRect();
            }
            if (prevSurf) { prevSurf->UnlockRect(); prevSurf->Release(); }
            if (dstSurf) dstSurf->Release();
            if (FAILED(hr)) return hr;
        }
    }
    return S_OK;
}

static HRESULT dx9c_FilterVolumeChain(LPDIRECT3DVOLUMETEXTURE9 pTex, UINT srcLevel, DWORD filter)
{
    DWORD levels = pTex->GetLevelCount();
    UINT start = (srcLevel == D3DX_DEFAULT) ? 0 : srcLevel;
    UINT level;
    if (levels <= 1) return S_OK;
    if (start >= levels) return E_INVALIDARG;
    for (level = start + 1; level < levels; level++)
    {
        LPDIRECT3DVOLUME9 prevVol = NULL, dstVol = NULL;
        D3DVOLUME_DESC prevDesc, dstDesc;
        D3DLOCKED_BOX prevLock, dstLock;
        HRESULT hr;
        dx9c_SrcReader r;
        int bpp;
        UINT x, y, z;
        hr = pTex->GetVolumeLevel(level - 1, &prevVol);
        if (FAILED(hr)) return hr;
        hr = pTex->GetVolumeLevel(level, &dstVol);
        if (FAILED(hr)) { prevVol->Release(); return hr; }
        hr = prevVol->GetDesc(&prevDesc);
        if (SUCCEEDED(hr)) hr = dstVol->GetDesc(&dstDesc);
        if (SUCCEEDED(hr)) hr = prevVol->LockBox(&prevLock, NULL, 0);
        if (SUCCEEDED(hr)) hr = dstVol->LockBox(&dstLock, NULL, 0);
        if (SUCCEEDED(hr))
        {
            if (dx9c_IsDXT(dstDesc.Format) || dx9c_IsDXT(prevDesc.Format))
            {
                hr = E_NOTIMPL;
            }
            else
            {
                memset(&r, 0, sizeof(r));
                r.base = (const unsigned char *)prevLock.pBits;
                r.fmt = prevDesc.Format;
                r.pitch = (UINT)prevLock.RowPitch;
                bpp = dx9c_BPP(dstDesc.Format);
                if (bpp <= 0) hr = E_NOTIMPL;
                else
                {
                    for (z = 0; z < dstDesc.Depth && SUCCEEDED(hr); z++)
                    {
                        for (y = 0; y < dstDesc.Height && SUCCEEDED(hr); y++)
                        {
                            for (x = 0; x < dstDesc.Width; x++)
                            {
                                float acc[4] = {0, 0, 0, 0};
                                unsigned count = 0;
                                int sx, sy, sz;
                                unsigned char *dpx;
                                for (sz = 0; sz < 2 && SUCCEEDED(hr); sz++)
                                {
                                    for (sy = 0; sy < 2 && SUCCEEDED(hr); sy++)
                                    {
                                        for (sx = 0; sx < 2; sx++)
                                        {
                                            int px = dx9c_ClampInt((int)(x * 2 + sx), 0, (int)prevDesc.Width - 1);
                                            int py = dx9c_ClampInt((int)(y * 2 + sy), 0, (int)prevDesc.Height - 1);
                                            int pz = dx9c_ClampInt((int)(z * 2 + sz), 0, (int)prevDesc.Depth - 1);
                                            float pxv[4];
                                            // Volume source is 3D: read via
                                            // slice pitch (reader is 2D, so
                                            // fetch directly).
                                            const unsigned char *spx =
                                                (const unsigned char *)prevLock.pBits +
                                                (size_t)pz * (size_t)prevLock.SlicePitch +
                                                (size_t)py * (size_t)prevLock.RowPitch +
                                                (size_t)px * (size_t)dx9c_BPP(prevDesc.Format);
                                            hr = dx9c_UnpackPixel(spx, prevDesc.Format, NULL, pxv);
                                            if (FAILED(hr)) break;
                                            acc[0] += pxv[0]; acc[1] += pxv[1];
                                            acc[2] += pxv[2]; acc[3] += pxv[3];
                                            count++;
                                            if (filter == D3DX_FILTER_POINT) break;
                                        }
                                        if (filter == D3DX_FILTER_POINT) break;
                                    }
                                    if (filter == D3DX_FILTER_POINT) break;
                                }
                                if (FAILED(hr)) break;
                                if (count)
                                {
                                    acc[0] /= (float)count; acc[1] /= (float)count;
                                    acc[2] /= (float)count; acc[3] /= (float)count;
                                }
                                dpx = (unsigned char *)dstLock.pBits +
                                      (size_t)z * (size_t)dstLock.SlicePitch +
                                      (size_t)y * (size_t)dstLock.RowPitch +
                                      (size_t)x * (size_t)bpp;
                                hr = dx9c_PackPixel(dpx, dstDesc.Format, acc, NULL);
                                if (FAILED(hr)) break;
                            }
                        }
                    }
                }
                dstVol->UnlockBox();
            }
        }
        if (prevVol) { prevVol->UnlockBox(); prevVol->Release(); }
        if (dstVol) dstVol->Release();
        if (FAILED(hr)) return hr;
        (void)r;
    }
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXFilterTexture(LPDIRECT3DBASETEXTURE9 pBaseTexture,
    CONST PALETTEENTRY *pPalette, UINT SrcLevel, DWORD Filter)
{
    D3DRESOURCETYPE type;
    (void)pPalette;
    if (!pBaseTexture) return D3DERR_INVALIDCALL;
    type = pBaseTexture->GetType();
    if (type == D3DRTYPE_VOLUMETEXTURE)
        return dx9c_FilterVolumeChain((LPDIRECT3DVOLUMETEXTURE9)pBaseTexture, SrcLevel, Filter);
    return dx9c_FilterSurfaceChain(pBaseTexture, SrcLevel, Filter, type == D3DRTYPE_CUBETEXTURE);
}

// ============================================================================
// D3DXFillTexture / FillCubeTexture / FillVolumeTexture
// ============================================================================

// 2D-only helper (cube faces are filled by D3DXFillCubeTexture itself,
// which needs per-face 3D coordinates).
static HRESULT dx9c_FillSurface(LPDIRECT3DSURFACE9 surf, D3DFORMAT fmt, UINT w, UINT h,
                                LPD3DXFILL2D fn, LPVOID data)
{
    D3DLOCKED_RECT locked;
    HRESULT hr = surf->LockRect(&locked, NULL, 0);
    UINT x, y;
    if (FAILED(hr)) return hr;
    if (!locked.pBits) { surf->UnlockRect(); return D3DERR_INVALIDCALL; }
    if (dx9c_IsDXT(fmt))
    {
        float *strip = (float *)malloc(sizeof(float) * 4 * w * 4);
        if (!strip) { surf->UnlockRect(); return E_OUTOFMEMORY; }
        for (y = 0; y < h && SUCCEEDED(hr); y += 4)
        {
            UINT rows = (h - y < 4) ? (h - y) : 4;
            UINT yy;
            for (yy = 0; yy < rows; yy++)
            {
                for (x = 0; x < w; x++)
                {
                    float *out = strip + (yy * w + x) * 4;
                    D3DXVECTOR4 col;
                    {
                        D3DXVECTOR2 coord, size;
                        coord.x = ((float)x + 0.5f) / (float)w;
                        coord.y = ((float)(y + yy) + 0.5f) / (float)h;
                        size.x = 1.0f / (float)w;
                        size.y = 1.0f / (float)h;
                        fn(&col, &coord, &size, data);
                    }
                    out[0] = col.x; out[1] = col.y; out[2] = col.z; out[3] = col.w;
                }
            }
            dx9c_WriteDXTStrip((unsigned char *)locked.pBits, locked.Pitch, fmt, w, y, strip, rows);
        }
        free(strip);
        surf->UnlockRect();
        return hr;
    }
    {
        int bpp = dx9c_BPP(fmt);
        if (bpp <= 0) { surf->UnlockRect(); return E_NOTIMPL; }
        for (y = 0; y < h && SUCCEEDED(hr); y++)
        {
            unsigned char *row = (unsigned char *)locked.pBits + (size_t)y * (size_t)locked.Pitch;
            for (x = 0; x < w; x++)
            {
                D3DXVECTOR4 col;
                float rgba[4];
                {
                    D3DXVECTOR2 coord, size;
                    coord.x = ((float)x + 0.5f) / (float)w;
                    coord.y = ((float)y + 0.5f) / (float)h;
                    size.x = 1.0f / (float)w;
                    size.y = 1.0f / (float)h;
                    fn(&col, &coord, &size, data);
                }
                rgba[0] = col.x; rgba[1] = col.y; rgba[2] = col.z; rgba[3] = col.w;
                hr = dx9c_PackPixel(row + (size_t)x * (UINT)bpp, fmt, rgba, NULL);
                if (FAILED(hr)) break;
            }
        }
    }
    surf->UnlockRect();
    return hr;
}

extern "C" HRESULT WINAPI D3DXFillTexture(LPDIRECT3DTEXTURE9 pTexture, LPD3DXFILL2D pFunction, LPVOID pData)
{
    DWORD levels;
    UINT level;
    if (!pTexture || !pFunction) return D3DERR_INVALIDCALL;
    levels = pTexture->GetLevelCount();
    for (level = 0; level < levels; level++)
    {
        LPDIRECT3DSURFACE9 surf = NULL;
        D3DSURFACE_DESC desc;
        HRESULT hr = pTexture->GetSurfaceLevel(level, &surf);
        if (FAILED(hr)) return hr;
        hr = surf->GetDesc(&desc);
        if (SUCCEEDED(hr))
            hr = dx9c_FillSurface(surf, desc.Format, desc.Width, desc.Height, pFunction, pData);
        surf->Release();
        if (FAILED(hr)) return hr;
    }
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXFillCubeTexture(LPDIRECT3DCUBETEXTURE9 pCubeTexture, LPD3DXFILL3D pFunction, LPVOID pData)
{
    DWORD levels;
    UINT level, face;
    if (!pCubeTexture || !pFunction) return D3DERR_INVALIDCALL;
    levels = pCubeTexture->GetLevelCount();
    for (face = 0; face < 6; face++)
    {
        for (level = 0; level < levels; level++)
        {
            LPDIRECT3DSURFACE9 surf = NULL;
            D3DSURFACE_DESC desc;
            D3DLOCKED_RECT locked;
            HRESULT hr = pCubeTexture->GetCubeMapSurface((D3DCUBEMAP_FACES)face, level, &surf);
            int bpp;
            UINT x, y;
            if (FAILED(hr)) return hr;
            hr = surf->GetDesc(&desc);
            if (FAILED(hr)) { surf->Release(); return hr; }
            if (dx9c_IsDXT(desc.Format))
            {
                // Evaluate into a strip then encode (reuse 2D filler by
                // temporarily adapting: simpler to evaluate inline here).
                hr = surf->LockRect(&locked, NULL, 0);
                if (SUCCEEDED(hr))
                {
                    float *strip = (float *)malloc(sizeof(float) * 4 * desc.Width * 4);
                    if (!strip) { surf->UnlockRect(); surf->Release(); return E_OUTOFMEMORY; }
                    for (y = 0; y < desc.Height && SUCCEEDED(hr); y += 4)
                    {
                        UINT rows = (desc.Height - y < 4) ? (desc.Height - y) : 4;
                        UINT yy;
                        for (yy = 0; yy < rows; yy++)
                        {
                            for (x = 0; x < desc.Width; x++)
                            {
                                D3DXVECTOR4 col;
                                D3DXVECTOR3 coord, size;
                                float u = (((float)x + 0.5f) / (float)desc.Width) * 2.0f - 1.0f;
                                float v = (((float)(y + yy) + 0.5f) / (float)desc.Height) * 2.0f - 1.0f;
                                switch (face)
                                {
                                case 0: coord.x = 1.0f; coord.y = -v; coord.z = -u; break;  // +X
                                case 1: coord.x = -1.0f; coord.y = -v; coord.z = u; break;   // -X
                                case 2: coord.x = u; coord.y = 1.0f; coord.z = v; break;     // +Y
                                case 3: coord.x = u; coord.y = -1.0f; coord.z = -v; break;   // -Y
                                case 4: coord.x = u; coord.y = -v; coord.z = 1.0f; break;    // +Z
                                default: coord.x = -u; coord.y = -v; coord.z = -1.0f; break; // -Z
                                }
                                size.x = 2.0f / (float)desc.Width;
                                size.y = 2.0f / (float)desc.Height;
                                size.z = 0.0f;
                                pFunction(&col, &coord, &size, pData);
                                strip[(yy * desc.Width + x) * 4 + 0] = col.x;
                                strip[(yy * desc.Width + x) * 4 + 1] = col.y;
                                strip[(yy * desc.Width + x) * 4 + 2] = col.z;
                                strip[(yy * desc.Width + x) * 4 + 3] = col.w;
                            }
                        }
                        dx9c_WriteDXTStrip((unsigned char *)locked.pBits, locked.Pitch,
                                           desc.Format, desc.Width, y, strip, rows);
                    }
                    free(strip);
                    surf->UnlockRect();
                }
                surf->Release();
                if (FAILED(hr)) return hr;
                continue;
            }
            bpp = dx9c_BPP(desc.Format);
            if (bpp <= 0) { surf->Release(); return E_NOTIMPL; }
            hr = surf->LockRect(&locked, NULL, 0);
            if (FAILED(hr)) { surf->Release(); return hr; }
            for (y = 0; y < desc.Height && SUCCEEDED(hr); y++)
            {
                unsigned char *row = (unsigned char *)locked.pBits + (size_t)y * (size_t)locked.Pitch;
                for (x = 0; x < desc.Width; x++)
                {
                    D3DXVECTOR4 col;
                    D3DXVECTOR3 coord, size;
                    float rgba[4];
                    float u = (((float)x + 0.5f) / (float)desc.Width) * 2.0f - 1.0f;
                    float v = (((float)y + 0.5f) / (float)desc.Height) * 2.0f - 1.0f;
                    switch (face)
                    {
                    case 0: coord.x = 1.0f; coord.y = -v; coord.z = -u; break;
                    case 1: coord.x = -1.0f; coord.y = -v; coord.z = u; break;
                    case 2: coord.x = u; coord.y = 1.0f; coord.z = v; break;
                    case 3: coord.x = u; coord.y = -1.0f; coord.z = -v; break;
                    case 4: coord.x = u; coord.y = -v; coord.z = 1.0f; break;
                    default: coord.x = -u; coord.y = -v; coord.z = -1.0f; break;
                    }
                    size.x = 2.0f / (float)desc.Width;
                    size.y = 2.0f / (float)desc.Height;
                    size.z = 0.0f;
                    pFunction(&col, &coord, &size, pData);
                    rgba[0] = col.x; rgba[1] = col.y; rgba[2] = col.z; rgba[3] = col.w;
                    hr = dx9c_PackPixel(row + (size_t)x * (UINT)bpp, desc.Format, rgba, NULL);
                    if (FAILED(hr)) break;
                }
            }
            surf->UnlockRect();
            surf->Release();
            if (FAILED(hr)) return hr;
        }
    }
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXFillVolumeTexture(LPDIRECT3DVOLUMETEXTURE9 pVolumeTexture,
    LPD3DXFILL3D pFunction, LPVOID pData)
{
    DWORD levels;
    UINT level;
    if (!pVolumeTexture || !pFunction) return D3DERR_INVALIDCALL;
    levels = pVolumeTexture->GetLevelCount();
    for (level = 0; level < levels; level++)
    {
        LPDIRECT3DVOLUME9 vol = NULL;
        D3DVOLUME_DESC desc;
        D3DLOCKED_BOX locked;
        HRESULT hr = pVolumeTexture->GetVolumeLevel(level, &vol);
        int bpp;
        UINT x, y, z;
        if (FAILED(hr)) return hr;
        hr = vol->GetDesc(&desc);
        if (FAILED(hr)) { vol->Release(); return hr; }
        if (dx9c_IsDXT(desc.Format)) { vol->Release(); return E_NOTIMPL; }
        bpp = dx9c_BPP(desc.Format);
        if (bpp <= 0) { vol->Release(); return E_NOTIMPL; }
        hr = vol->LockBox(&locked, NULL, 0);
        if (FAILED(hr)) { vol->Release(); return hr; }
        for (z = 0; z < desc.Depth && SUCCEEDED(hr); z++)
        {
            for (y = 0; y < desc.Height && SUCCEEDED(hr); y++)
            {
                unsigned char *row = (unsigned char *)locked.pBits +
                    (size_t)z * (size_t)locked.SlicePitch + (size_t)y * (size_t)locked.RowPitch;
                for (x = 0; x < desc.Width; x++)
                {
                    D3DXVECTOR4 col;
                    D3DXVECTOR3 coord, size;
                    float rgba[4];
                    coord.x = ((float)x + 0.5f) / (float)desc.Width;
                    coord.y = ((float)y + 0.5f) / (float)desc.Height;
                    coord.z = ((float)z + 0.5f) / (float)desc.Depth;
                    size.x = 1.0f / (float)desc.Width;
                    size.y = 1.0f / (float)desc.Height;
                    size.z = 1.0f / (float)desc.Depth;
                    pFunction(&col, &coord, &size, pData);
                    rgba[0] = col.x; rgba[1] = col.y; rgba[2] = col.z; rgba[3] = col.w;
                    hr = dx9c_PackPixel(row + (size_t)x * (UINT)bpp, desc.Format, rgba, NULL);
                    if (FAILED(hr)) break;
                }
            }
        }
        vol->UnlockBox();
        vol->Release();
        if (FAILED(hr)) return hr;
    }
    return S_OK;
}

extern "C" HRESULT WINAPI D3DXFillTextureTX(LPDIRECT3DTEXTURE9 pTexture, LPD3DXTEXTURESHADER pTextureShader)
{
    (void)pTexture; (void)pTextureShader;
    return E_NOTIMPL;
}

extern "C" HRESULT WINAPI D3DXFillCubeTextureTX(LPDIRECT3DCUBETEXTURE9 pCubeTexture, LPD3DXTEXTURESHADER pTextureShader)
{
    (void)pCubeTexture; (void)pTextureShader;
    return E_NOTIMPL;
}

extern "C" HRESULT WINAPI D3DXFillVolumeTextureTX(LPDIRECT3DVOLUMETEXTURE9 pVolumeTexture, LPD3DXTEXTURESHADER pTextureShader)
{
    (void)pVolumeTexture; (void)pTextureShader;
    return E_NOTIMPL;
}

// ============================================================================
// Volume load from memory / volume (uncompressed formats, nearest mapping)
// ============================================================================

static HRESULT dx9c_LoadVolumeCore(LPDIRECT3DVOLUME9 pDestVolume, CONST PALETTEENTRY *pDestPalette,
                                   CONST D3DBOX *pDestBox, const unsigned char *pSrc,
                                   D3DFORMAT SrcFormat, UINT SrcRowPitch, UINT SrcSlicePitch,
                                   CONST PALETTEENTRY *pSrcPalette, const D3DBOX *pSrcBox,
                                   DWORD Filter, D3DCOLOR ColorKey)
{
    D3DVOLUME_DESC desc;
    D3DBOX dstBox, srcBox;
    D3DLOCKED_BOX locked;
    HRESULT hr;
    UINT dstW, dstH, dstD, srcW, srcH, srcD;
    int dstBpp, srcBpp;
    UINT x, y, z;
    (void)Filter;
    if (!pDestVolume || !pSrc) return D3DERR_INVALIDCALL;
    hr = pDestVolume->GetDesc(&desc);
    if (FAILED(hr)) return hr;
    if (pDestBox) dstBox = *pDestBox;
    else { dstBox.Left = 0; dstBox.Top = 0; dstBox.Front = 0; dstBox.Right = desc.Width; dstBox.Bottom = desc.Height; dstBox.Back = desc.Depth; }
    if (pSrcBox) srcBox = *pSrcBox;
    else { srcBox.Left = 0; srcBox.Top = 0; srcBox.Front = 0; srcBox.Right = (dstBox.Right - dstBox.Left); srcBox.Bottom = (dstBox.Bottom - dstBox.Top); srcBox.Back = (dstBox.Back - dstBox.Front); }
    if (dstBox.Right <= dstBox.Left || dstBox.Bottom <= dstBox.Top || dstBox.Back <= dstBox.Front ||
        srcBox.Right <= srcBox.Left || srcBox.Bottom <= srcBox.Top || srcBox.Back <= srcBox.Front)
        return D3DERR_INVALIDCALL;
    dstW = dstBox.Right - dstBox.Left;
    dstH = dstBox.Bottom - dstBox.Top;
    dstD = dstBox.Back - dstBox.Front;
    srcW = srcBox.Right - srcBox.Left;
    srcH = srcBox.Bottom - srcBox.Top;
    srcD = srcBox.Back - srcBox.Front;
    if (dx9c_IsDXT(desc.Format) || dx9c_IsDXT(SrcFormat)) return E_NOTIMPL;
    dstBpp = dx9c_BPP(desc.Format);
    srcBpp = dx9c_BPP(SrcFormat);
    if (dstBpp <= 0 || srcBpp <= 0) return E_NOTIMPL;
    hr = pDestVolume->LockBox(&locked, pDestBox, 0);
    if (FAILED(hr)) return hr;
    for (z = 0; z < dstD && SUCCEEDED(hr); z++)
    {
        unsigned sz = (srcD == dstD) ? z : (z * srcD) / dstD;
        for (y = 0; y < dstH && SUCCEEDED(hr); y++)
        {
            unsigned sy = (srcH == dstH) ? y : (y * srcH) / dstH;
            unsigned char *drow = (unsigned char *)locked.pBits +
                (size_t)z * (size_t)locked.SlicePitch + (size_t)y * (size_t)locked.RowPitch;
            const unsigned char *srow = pSrc +
                (size_t)(srcBox.Front + sz) * (size_t)SrcSlicePitch +
                (size_t)(srcBox.Top + sy) * (size_t)SrcRowPitch +
                (size_t)srcBox.Left * (size_t)srcBpp;
            for (x = 0; x < dstW; x++)
            {
                unsigned sx = (srcW == dstW) ? x : (x * srcW) / dstW;
                float px[4];
                hr = dx9c_UnpackPixel(srow + (size_t)sx * (size_t)srcBpp, SrcFormat, pSrcPalette, px);
                if (FAILED(hr)) break;
                dx9c_ApplyColorKey(px, ColorKey);
                hr = dx9c_PackPixel(drow + (size_t)x * (size_t)dstBpp, desc.Format, px, pDestPalette);
                if (FAILED(hr)) break;
            }
        }
    }
    pDestVolume->UnlockBox();
    return hr;
}

extern "C" HRESULT WINAPI D3DXLoadVolumeFromMemory(LPDIRECT3DVOLUME9 pDestVolume,
    CONST PALETTEENTRY *pDestPalette, CONST D3DBOX *pDestBox, LPCVOID pSrcMemory,
    D3DFORMAT SrcFormat, UINT SrcRowPitch, UINT SrcSlicePitch,
    CONST PALETTEENTRY *pSrcPalette, CONST D3DBOX *pSrcBox, DWORD Filter, D3DCOLOR ColorKey)
{
    if (!pDestVolume || !pSrcMemory) return D3DERR_INVALIDCALL;
    return dx9c_LoadVolumeCore(pDestVolume, pDestPalette, pDestBox,
                               (const unsigned char *)pSrcMemory, SrcFormat, SrcRowPitch, SrcSlicePitch,
                               pSrcPalette, pSrcBox, Filter, ColorKey);
}

extern "C" HRESULT WINAPI D3DXLoadVolumeFromVolume(LPDIRECT3DVOLUME9 pDestVolume,
    CONST PALETTEENTRY *pDestPalette, CONST D3DBOX *pDestBox, LPDIRECT3DVOLUME9 pSrcVolume,
    CONST PALETTEENTRY *pSrcPalette, CONST D3DBOX *pSrcBox, DWORD Filter, D3DCOLOR ColorKey)
{
    D3DVOLUME_DESC srcDesc;
    D3DLOCKED_BOX srcLocked;
    HRESULT hr;
    if (!pDestVolume || !pSrcVolume) return D3DERR_INVALIDCALL;
    hr = pSrcVolume->GetDesc(&srcDesc);
    if (FAILED(hr)) return hr;
    hr = pSrcVolume->LockBox(&srcLocked, pSrcBox, 0);
    if (FAILED(hr)) return hr;
    {
        // Locked with a box: pBits is box-relative, so use a zero-based box.
        D3DBOX adj;
        adj.Left = 0; adj.Top = 0; adj.Front = 0;
        if (pSrcBox)
        {
            adj.Right = pSrcBox->Right - pSrcBox->Left;
            adj.Bottom = pSrcBox->Bottom - pSrcBox->Top;
            adj.Back = pSrcBox->Back - pSrcBox->Front;
        }
        else
        {
            adj.Right = srcDesc.Width; adj.Bottom = srcDesc.Height; adj.Back = srcDesc.Depth;
        }
        hr = dx9c_LoadVolumeCore(pDestVolume, pDestPalette, pDestBox,
                                 (const unsigned char *)srcLocked.pBits, srcDesc.Format,
                                 (UINT)srcLocked.RowPitch, (UINT)srcLocked.SlicePitch,
                                 pSrcPalette, &adj, Filter, ColorKey);
    }
    pSrcVolume->UnlockBox();
    return hr;
}

// ============================================================================
// Save-to-file stubs (debug/screenshot paths only; callers ignore failure)
// ============================================================================


// ============================================================================
// Save-to-file (BMP/TGA): real implementation via locked surface pixels.
// CaptureFrameBufferToFile (capture_frames cvar) and the Win32 screenshot
// path funnel through here; backbuffer pixels are ground truth for what
// the engine drew, independent of window presentation.
// ============================================================================

static bool dx9c_SurfaceToBGRA(IDirect3DSurface9 *pSurf, CONST RECT *pSrcRect,
                               std::vector<unsigned char> *outBGRA, int *outW, int *outH)
{
    if (!pSurf || !outBGRA) return false;
    D3DSURFACE_DESC desc;
    if (FAILED(pSurf->GetDesc(&desc))) return false;
    RECT rc = pSrcRect ? *pSrcRect : RECT();
    if (!pSrcRect) { rc.left = rc.top = 0; rc.right = (LONG)desc.Width; rc.bottom = (LONG)desc.Height; }
    if (rc.left < 0 || rc.top < 0 || rc.right > (LONG)desc.Width || rc.bottom > (LONG)desc.Height || rc.right <= rc.left || rc.bottom <= rc.top)
        return false;
    const int w = rc.right - rc.left, h = rc.bottom - rc.top;
    D3DLOCKED_RECT lr;
    memset(&lr, 0, sizeof(lr));
    if (FAILED(pSurf->LockRect(&lr, &rc, D3DLOCK_READONLY))) return false;
    outBGRA->assign((size_t)w * h * 4, 0);
    const unsigned char *src0 = (const unsigned char *)lr.pBits;
    unsigned char *dst = outBGRA->data();
    bool ok = true;
    for (int y = 0; y < h && ok; ++y)
    {
        const unsigned char *s = src0 + (size_t)y * lr.Pitch;
        unsigned char *d = dst + (size_t)y * w * 4;
        if (desc.Format == D3DFMT_A8R8G8B8 || desc.Format == D3DFMT_X8R8G8B8)
        {
            memcpy(d, s, (size_t)w * 4); // LE dword AARRGGBB == bytes B,G,R,A
        }
        else if (desc.Format == D3DFMT_A8B8G8R8 || desc.Format == D3DFMT_X8B8G8R8)
        {
            for (int x = 0; x < w; ++x) { d[x*4+0]=s[x*4+2]; d[x*4+1]=s[x*4+1]; d[x*4+2]=s[x*4+0]; d[x*4+3]=s[x*4+3]; }
        }
        else if (desc.Format == D3DFMT_R8G8B8)
        {
            for (int x = 0; x < w; ++x) { d[x*4+0]=s[x*3+2]; d[x*4+1]=s[x*3+1]; d[x*4+2]=s[x*3+0]; d[x*4+3]=255; }
        }
        else if (desc.Format == D3DFMT_A16B16G16R16F)
        {
            // Memory order R,G,B,A halfs (LE). Clamp-to-byte for diagnostics
            // (HDR values >1 saturate; structure/tonemap presence is the signal).
            for (int x = 0; x < w; ++x)
            {
                const unsigned short *hp = (const unsigned short *)(s + x*8);
                float fr = dx9c_HalfToFloat(hp[0]), fg = dx9c_HalfToFloat(hp[1]), fb = dx9c_HalfToFloat(hp[2]);
                d[x*4+0] = dx9c_ToUNorm(fb, 255);
                d[x*4+1] = dx9c_ToUNorm(fg, 255);
                d[x*4+2] = dx9c_ToUNorm(fr, 255);
                d[x*4+3] = 255;
            }
        }
        else if (desc.Format == D3DFMT_A32B32G32R32F)
        {
            for (int x = 0; x < w; ++x)
            {
                const float *fp = (const float *)(s + x*16); // R,G,B,A
                d[x*4+0] = dx9c_ToUNorm(fp[2], 255);
                d[x*4+1] = dx9c_ToUNorm(fp[1], 255);
                d[x*4+2] = dx9c_ToUNorm(fp[0], 255);
                d[x*4+3] = 255;
            }
        }
        else if (desc.Format == D3DFMT_R5G6B5 || desc.Format == D3DFMT_X1R5G5B5 || desc.Format == D3DFMT_A1R5G5B5)
        {
            for (int x = 0; x < w; ++x)
            {
                unsigned short v; memcpy(&v, s + x*2, 2);
                d[x*4+0] = (unsigned char)(((v >> 0) & 31) * 255 / 31);
                d[x*4+1] = (unsigned char)(((v >> 5) & 63) * 255 / 63);
                d[x*4+2] = (unsigned char)(((v >> 11) & 31) * 255 / 31);
                d[x*4+3] = 255;
            }
        }
        else ok = false;
    }
    pSurf->UnlockRect();
    if (!ok) { outBGRA->clear(); return false; }
    *outW = w; *outH = h;
    return true;
}

static bool dx9c_SerializeSurface(IDirect3DSurface9 *pSurf, D3DXIMAGE_FILEFORMAT fmt,
                                  CONST RECT *pSrcRect, std::vector<unsigned char> *out)
{
    std::vector<unsigned char> bgra; int w = 0, h = 0;
    if (!dx9c_SurfaceToBGRA(pSurf, pSrcRect, &bgra, &w, &h)) return false;
    if (fmt == D3DXIFF_BMP || fmt == D3DXIFF_HDR) // HDR: BMP bytes (diagnostic capture; .hdr container not written)
    {
        const unsigned imgSize = (unsigned)(bgra.size());
        unsigned char fh[54]; memset(fh, 0, sizeof(fh));
        fh[0] = 'B'; fh[1] = 'M';
        dx9c_Wr32(fh + 2, 54 + imgSize);
        dx9c_Wr32(fh + 10, 54);
        dx9c_Wr32(fh + 14, 40);
        dx9c_Wr32(fh + 18, (unsigned)w);
        dx9c_Wr32(fh + 22, (unsigned)h); // positive: bottom-up
        dx9c_Wr16(fh + 26, 1);
        dx9c_Wr16(fh + 28, 32);
        dx9c_Wr32(fh + 34, imgSize);
        dx9c_Wr32(fh + 38, 2835); dx9c_Wr32(fh + 42, 2835);
        out->assign(fh, fh + 54);
        for (int y = h - 1; y >= 0; --y)
            out->insert(out->end(), bgra.begin() + (size_t)y * w * 4, bgra.begin() + (size_t)(y + 1) * w * 4);
        return true;
    }
    if (fmt == D3DXIFF_TGA)
    {
        unsigned char th[18]; memset(th, 0, sizeof(th));
        th[2] = 2; // uncompressed true-color
        dx9c_Wr16(th + 12, (unsigned short)w);
        dx9c_Wr16(th + 14, (unsigned short)h);
        th[16] = 32;
        out->assign(th, th + 18);
        for (int y = h - 1; y >= 0; --y)
            out->insert(out->end(), bgra.begin() + (size_t)y * w * 4, bgra.begin() + (size_t)(y + 1) * w * 4);
        return true;
    }
    return false;
}

// Diagnostic gate for frame capture: capture_frames saves every frame, so
// DX9C_CAPTURE_SKIP=n DX9C_CAPTURE_MAX=m saves only frames [n, n+m) of the
// save calls (pretending success for skipped ones so capture continues).
// DX9C_CAPTURE_DELAY_SEC=s additionally requires s seconds (monotonic,
// from the first save call) to elapse before saving -- wall-time based,
// so steady-state captures don't need tens of thousands of frames.
// Defaults (unset) preserve stock behaviour: save everything.
static bool dx9c_CaptureGate()
{
    struct Gate { long skip, max, delaySec, seen, saved; long t0sec; bool t0set;
        Gate() : skip(0), max(0), delaySec(0), seen(0), saved(0), t0sec(0), t0set(false) {
            const char *s = getenv("DX9C_CAPTURE_SKIP"); if (s) skip = atol(s);
            const char *m = getenv("DX9C_CAPTURE_MAX"); if (m) max = atol(m);
            const char *d = getenv("DX9C_CAPTURE_DELAY_SEC"); if (d) delaySec = atol(d);
            if (skip < 0) skip = 0; if (max < 0) max = 0; if (delaySec < 0) delaySec = 0;
        }
        long NowSec() { struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts); return (long)ts.tv_sec; }
    };
    static Gate gate;
    long cur = gate.seen++;
    if (!gate.t0set) { gate.t0sec = gate.NowSec(); gate.t0set = true; }
    if ((gate.skip > 0 || gate.delaySec > 0) && (cur % 250) == 0)
        fprintf(stderr, "[dx9c] capture seen=%ld skip=%ld saved=%ld elapsed=%lds\n", cur, gate.skip, gate.saved, gate.NowSec() - gate.t0sec);
    if (cur < gate.skip) return false;
    if (gate.delaySec > 0 && gate.NowSec() - gate.t0sec < gate.delaySec) return false;
    if (gate.max > 0 && gate.saved >= gate.max) return false;
    ++gate.saved;
    return true;
}

static HRESULT dx9c_SaveSurfaceToFileCore(LPCSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
                                          IDirect3DSurface9 *pSrcSurface, CONST RECT *pSrcRect)
{
    if (!pDestFile || !pSrcSurface) return E_INVALIDARG;
    if (!dx9c_CaptureGate()) return S_OK;
    std::vector<unsigned char> buf;
    if (!dx9c_SerializeSurface(pSrcSurface, DestFormat, pSrcRect, &buf)) return E_NOTIMPL;
    FILE *f = fopen(pDestFile, "wb");
    if (!f) return E_FAIL;
    size_t wr = buf.empty() ? 0 : fwrite(buf.data(), 1, buf.size(), f);
    fclose(f);
    return wr == buf.size() ? S_OK : E_FAIL;
}

extern "C" HRESULT WINAPI D3DXSaveSurfaceToFileA(LPCSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DSURFACE9 pSrcSurface, CONST PALETTEENTRY *pSrcPalette, CONST RECT *pSrcRect)
{
    (void)pSrcPalette;
    return dx9c_SaveSurfaceToFileCore(pDestFile, DestFormat, pSrcSurface, pSrcRect);
}

extern "C" HRESULT WINAPI D3DXSaveSurfaceToFileW(LPCWSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DSURFACE9 pSrcSurface, CONST PALETTEENTRY *pSrcPalette, CONST RECT *pSrcRect)
{
    (void)pSrcPalette;
    if (!pDestFile) return E_INVALIDARG;
    std::string narrow;
    for (const wchar_t *w = pDestFile; *w; ++w) narrow += (char)(*w < 128 ? *w : '?');
    return dx9c_SaveSurfaceToFileCore(narrow.c_str(), DestFormat, pSrcSurface, pSrcRect);
}

extern "C" HRESULT WINAPI D3DXSaveSurfaceToFileInMemory(LPD3DXBUFFER *ppDestBuf, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DSURFACE9 pSrcSurface, CONST PALETTEENTRY *pSrcPalette, CONST RECT *pSrcRect)
{
    (void)pSrcPalette;
    if (!ppDestBuf || !pSrcSurface) return E_INVALIDARG;
    *ppDestBuf = NULL;
    std::vector<unsigned char> buf;
    if (!dx9c_SerializeSurface(pSrcSurface, DestFormat, pSrcRect, &buf)) return E_NOTIMPL;
    return dx9c_MakeBuffer(buf.data(), (DWORD)buf.size(), ppDestBuf);
}

static HRESULT dx9c_SaveTextureToFileCore(LPCSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
                                          LPDIRECT3DBASETEXTURE9 pSrcTexture)
{
    if (!pSrcTexture) return E_INVALIDARG;
    LPDIRECT3DSURFACE9 pSurf = NULL;
    if (FAILED(((LPDIRECT3DTEXTURE9)pSrcTexture)->GetSurfaceLevel(0, &pSurf)) || !pSurf) return E_FAIL;
    HRESULT hr = dx9c_SaveSurfaceToFileCore(pDestFile, DestFormat, pSurf, NULL);
    pSurf->Release();
    return hr;
}

extern "C" HRESULT WINAPI D3DXSaveTextureToFileA(LPCSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DBASETEXTURE9 pSrcTexture, CONST PALETTEENTRY *pSrcPalette)
{
    (void)pSrcPalette;
    return dx9c_SaveTextureToFileCore(pDestFile, DestFormat, pSrcTexture);
}

extern "C" HRESULT WINAPI D3DXSaveTextureToFileW(LPCWSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DBASETEXTURE9 pSrcTexture, CONST PALETTEENTRY *pSrcPalette)
{
    (void)pSrcPalette;
    if (!pDestFile) return E_INVALIDARG;
    std::string narrow;
    for (const wchar_t *w = pDestFile; *w; ++w) narrow += (char)(*w < 128 ? *w : '?');
    return dx9c_SaveTextureToFileCore(narrow.c_str(), DestFormat, pSrcTexture);
}

extern "C" HRESULT WINAPI D3DXSaveTextureToFileInMemory(LPD3DXBUFFER *ppDestBuf, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DBASETEXTURE9 pSrcTexture, CONST PALETTEENTRY *pSrcPalette)
{
    (void)pSrcPalette;
    if (!ppDestBuf || !pSrcTexture) return E_INVALIDARG;
    *ppDestBuf = NULL;
    LPDIRECT3DSURFACE9 pSurf = NULL;
    if (FAILED(((LPDIRECT3DTEXTURE9)pSrcTexture)->GetSurfaceLevel(0, &pSurf)) || !pSurf) return E_FAIL;
    std::vector<unsigned char> buf;
    bool ok = dx9c_SerializeSurface(pSurf, DestFormat, NULL, &buf);
    pSurf->Release();
    if (!ok) return E_NOTIMPL;
    return dx9c_MakeBuffer(buf.data(), (DWORD)buf.size(), ppDestBuf);
}






extern "C" HRESULT WINAPI D3DXSaveVolumeToFileA(LPCSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DVOLUME9 pSrcVolume, CONST PALETTEENTRY *pSrcPalette, CONST D3DBOX *pSrcBox)
{
    (void)pDestFile; (void)DestFormat; (void)pSrcVolume; (void)pSrcPalette; (void)pSrcBox;
    return E_NOTIMPL;
}

extern "C" HRESULT WINAPI D3DXSaveVolumeToFileW(LPCWSTR pDestFile, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DVOLUME9 pSrcVolume, CONST PALETTEENTRY *pSrcPalette, CONST D3DBOX *pSrcBox)
{
    (void)pDestFile; (void)DestFormat; (void)pSrcVolume; (void)pSrcPalette; (void)pSrcBox;
    return E_NOTIMPL;
}

extern "C" HRESULT WINAPI D3DXSaveVolumeToFileInMemory(LPD3DXBUFFER *ppDestBuf, D3DXIMAGE_FILEFORMAT DestFormat,
    LPDIRECT3DVOLUME9 pSrcVolume, CONST PALETTEENTRY *pSrcPalette, CONST D3DBOX *pSrcBox)
{
    (void)DestFormat; (void)pSrcVolume; (void)pSrcPalette; (void)pSrcBox;
    if (ppDestBuf) *ppDestBuf = NULL;
    return E_NOTIMPL;
}









// DXUT error-string lookup (d3dxerr.h). DXUT prints these in error
// dialogs; exact wording is cosmetic, codes are the standard D3D ones.
extern "C" const char *DXGetErrorString9A(HRESULT hr)
{
    switch (hr)
    {
    case S_OK: return "No error";
    case E_FAIL: return "Unspecified error";
    case E_INVALIDARG: return "Invalid argument";
    case E_OUTOFMEMORY: return "Out of memory";
    case E_NOTIMPL: return "Not implemented";
    case E_UNEXPECTED: return "Unexpected failure";
    case E_ABORT: return "Operation aborted";
    case D3DERR_INVALIDCALL: return "The method call is invalid";
    case D3DERR_OUTOFVIDEOMEMORY: return "Out of video memory";
    case D3DERR_UNSUPPORTEDTEXTUREFILTER: return "Capabilities do not support the requested texture filtering";
    case D3DERR_DEVICELOST: return "The device was lost";
    case D3DERR_DEVICENOTRESET: return "The device was lost, but has not been reset";
    case D3DERR_DEVICEHUNG: return "Device hung";
    default: return "Unknown error";
    }
}
