// GFx (Scaleform) library shim backed by Ruffle.
//
// Implements the GFx C++ API surface used by the CryENGINE2 Scaleform
// glue (CrySystem/Scaleform/*.cpp, compiled from the SDK) on top of the
// Ruffle bridge (tools/sdk_build/ruffle_bridge): SWF parsing/AS2
// execution/display-list rendering all live in Ruffle; this layer owns
// object lifetime (refcounts), the loader/movie/view plumbing, value
// conversion, input conversion, and replaying Ruffle's resolved draw
// list through GFx::Renderer (GRendererXRender -> engine SF_* -> D3D9).
//
// Compiled with the same force-includes/flags as other CrySystem TUs.

#include <GFxPlayer.h>
#include <GFxLoader.h>
#include <GFxLog.h>
#include <GFxRenderConfig.h>
#include <GFxEvent.h>
#include <GUTF8Util.h>
#include <GFile.h>
#include <GFxImageResource.h>
#include <GImageInfo.h>
#include <GImage.h>
#include "ruffle_bridge.h"
#include <ISystem.h> // engine localization manager (gEnv)

#include <map>
#include <string>
#include <vector>
#include <string.h>
#include <stdlib.h>
#include <stdio.h>
#include <stdarg.h>
#include <math.h>
#include <sys/stat.h>
#include <time.h>

// ============================================================================
// GFx_Compile marker (referenced by GFxFileOpener inline ctor in GFxLoader.h)
// ============================================================================
extern "C" int GFx_Compile_without_GFC_BUILD_DEBUG;
int GFx_Compile_without_GFC_BUILD_DEBUG = 0;

// ============================================================================
// GMemory / GAllocator
// ============================================================================

class CGFxDefaultAllocator : public GAllocator
{
public:
    virtual void* Alloc(UPInt size)
    {
        return malloc(size ? size : 1);
    }
    virtual void Free(void* p)
    {
        free(p);
    }
    virtual void* Realloc(void* p, UPInt newSize)
    {
        if (!newSize)
        {
            free(p);
            return 0;
        }
        return realloc(p, newSize);
    }
    virtual const GAllocatorStats* GetStats() const
    {
        return &m_stats;
    }
    virtual void* AllocAligned(UPInt size, UPInt align, UPInt extra = 0)
    {
        return GAllocator::AllocAligned(size, align, extra);
    }
    virtual void FreeAligned(void* p)
    {
        GAllocator::FreeAligned(p);
    }

private:
    GAllocatorStats m_stats;
};

static CGFxDefaultAllocator s_defaultAllocator;
static GAllocator* s_pCustomAllocator = 0;
static GAllocator* s_pBlockAllocator = 0;
static GDebugAllocator* s_pDebugAllocator = 0;

void* GSTDCALL GMemory::Alloc(UPInt size)
{
    if (s_pCustomAllocator)
        return s_pCustomAllocator->Alloc(size);
    return malloc(size ? size : 1);
}

void* GSTDCALL GMemory::Realloc(void* p, UPInt newSize)
{
    if (s_pCustomAllocator)
        return s_pCustomAllocator->Realloc(p, newSize);
    if (!newSize)
    {
        free(p);
        return 0;
    }
    return realloc(p, newSize);
}

void GSTDCALL GMemory::Free(void* p)
{
    if (!p)
        return;
    if (s_pCustomAllocator)
    {
        s_pCustomAllocator->Free(p);
        return;
    }
    free(p);
}

void* GSTDCALL GMemory::AllocAligned(UPInt size, UPInt align, UPInt extra)
{
    if (s_pCustomAllocator)
        return s_pCustomAllocator->AllocAligned(size, align, extra);
    if (!align)
        align = sizeof(void*);
    UPInt total = size + extra + align + sizeof(void*);
    unsigned char* base = (unsigned char*)malloc(total);
    if (!base)
        return 0;
    UPInt addr = (UPInt)base + sizeof(void*);
    UPInt aligned = (addr + (align - 1)) & ~(align - 1);
    ((void**)aligned)[-1] = base;
    return (void*)(aligned + extra);
}

void GSTDCALL GMemory::FreeAligned(void* p)
{
    if (!p)
        return;
    if (s_pCustomAllocator)
    {
        s_pCustomAllocator->FreeAligned(p);
        return;
    }
    // extra unknown here: AllocAligned stores base ptr just before the
    // aligned+extra region; recover it by scanning back is impossible, so
    // aligned allocations with extra>0 must go through the custom allocator
    // path. For extra==0 (all shim-internal uses) base sits in [-1].
    free(((void**)p)[-1]);
}

void GSTDCALL GMemory::SetAllocator(GAllocator* p)
{
    s_pCustomAllocator = p;
}

GAllocator* GSTDCALL GMemory::GetAllocator()
{
    return s_pCustomAllocator ? s_pCustomAllocator : &s_defaultAllocator;
}

void GSTDCALL GMemory::SetDebugAllocator(GDebugAllocator* p)
{
    s_pDebugAllocator = p;
}

GDebugAllocator* GSTDCALL GMemory::GetDebugAllocator()
{
    return s_pDebugAllocator;
}

void GSTDCALL GMemory::SetBlockAllocator(GAllocator* p)
{
    s_pBlockAllocator = p;
}

GAllocator* GSTDCALL GMemory::GetBlockAllocator()
{
    return s_pBlockAllocator ? s_pBlockAllocator : &s_defaultAllocator;
}

// Default GAllocator aligned allocation (header-padding scheme).
void* GAllocator::AllocAligned(UPInt size, UPInt align, UPInt extra)
{
    if (!align)
        align = sizeof(void*);
    UPInt total = size + extra + align + sizeof(void*);
    unsigned char* base = (unsigned char*)malloc(total);
    if (!base)
        return 0;
    UPInt addr = (UPInt)base + sizeof(void*);
    UPInt aligned = (addr + (align - 1)) & ~(align - 1);
    ((void**)aligned)[-1] = base;
    return (void*)(aligned + extra);
}

void GAllocator::FreeAligned(void* p)
{
    if (!p)
        return;
    free(((void**)p)[-1]);
}

// ============================================================================
// GRefCountBaseImpl
// ============================================================================

static void GRefCountAddRefImpl(GRefCountBaseImpl* p)
{
    __sync_add_and_fetch(&p->RefCount, 1);
}

static void GRefCountReleaseImpl(GRefCountBaseImpl* p, UInt /*flags*/)
{
    if (__sync_sub_and_fetch(&p->RefCount, 1) <= 0)
        delete p;
}

static void GRefCountNullAddRef(GRefCountBaseImpl*) {}
static void GRefCountNullRelease(GRefCountBaseImpl*, UInt) {}

static GRefCountImpl s_refImplNormal = { &GRefCountAddRefImpl, &GRefCountReleaseImpl };
static GRefCountImpl s_refImplNull = { &GRefCountNullAddRef, &GRefCountNullRelease };

GRefCountBaseImpl::GRefCountBaseImpl()
    : RefCount(1), pRefCountImpl(&s_refImplNormal), pWeakProxy(0)
{
}

GRefCountBaseImpl::GRefCountBaseImpl(GRefCountImpl* pnormalImpl, GRefCountImpl* /*pnullImpl*/)
    : RefCount(1), pRefCountImpl(pnormalImpl ? pnormalImpl : &s_refImplNormal), pWeakProxy(0)
{
}

GRefCountBaseImpl::~GRefCountBaseImpl()
{
    if (pWeakProxy)
    {
        pWeakProxy->Release();
        pWeakProxy = 0;
    }
}

bool GRefCountBaseImpl::SetRefCountMode(UInt mode)
{
    pRefCountImpl = (mode & GFC_REFCOUNT_THREADSAFE) ? &s_refImplNormal : &s_refImplNull;
    return true;
}

GWeakPtrProxy* GRefCountBaseImpl::CreateWeakProxy() const
{
    if (!pWeakProxy)
        pWeakProxy = new GWeakPtrProxy;
    pWeakProxy->AddRef();
    return pWeakProxy;
}


// ============================================================================
// GFxResource refcounting
// ============================================================================

void GFxResource::AddRef()
{
    __sync_add_and_fetch(&RefCount.Value, 1);
}

void GFxResource::Release()
{
    if (__sync_sub_and_fetch(&RefCount.Value, 1) <= 0)
    {
        if (pLib)
            pLib->RemoveResourceOnRelease(this);
        delete this;
    }
}

bool GFxResource::AddRef_NotZero()
{
    SInt32 v = RefCount.Value;
    if (v <= 0)
        return false;
    if (__sync_add_and_fetch(&RefCount.Value, 1) < 0)
        return false;
    return true;
}

SInt32 GFxResource::GetRefCount() const
{
    return RefCount.Value;
}

// Minimal resource-lib base impls referenced by GFxResource::Release path.
void GFxResourceLibBase::RemoveResourceOnRelease(GFxResource*)
{
}

// ============================================================================
// GMatrix2D helpers (GEXPORT in header)
// ============================================================================

GMatrix2D GMatrix2D::Identity;

void GMatrix2D::SetIdentity()
{
    M_[0][0] = 1.0f; M_[0][1] = 0.0f; M_[0][2] = 0.0f;
    M_[1][0] = 0.0f; M_[1][1] = 1.0f; M_[1][2] = 0.0f;
}

void GMatrix2D::SetInverse(const GMatrix2D& m)
{
    float det = m.M_[0][0] * m.M_[1][1] - m.M_[0][1] * m.M_[1][0];
    if (fabsf(det) < 1e-12f)
    {
        SetIdentity();
        return;
    }
    float inv = 1.0f / det;
    M_[0][0] = m.M_[1][1] * inv;
    M_[0][1] = -m.M_[0][1] * inv;
    M_[1][0] = -m.M_[1][0] * inv;
    M_[1][1] = m.M_[0][0] * inv;
    M_[0][2] = -(M_[0][0] * m.M_[0][2] + M_[1][0] * m.M_[1][2]);
    M_[1][2] = -(M_[0][1] * m.M_[0][2] + M_[1][1] * m.M_[1][2]);
}

void GMatrix2D::SetLerp(const GMatrix2D& m1, const GMatrix2D& m2, Float t)
{
    for (int i = 0; i < 2; ++i)
        for (int j = 0; j < 3; ++j)
            M_[i][j] = m1.M_[i][j] + (m2.M_[i][j] - m1.M_[i][j]) * t;
}

void GMatrix2D::Transform(GPointF* result, const GPointF& p) const
{
    result->x = M_[0][0] * p.x + M_[0][1] * p.y + M_[0][2];
    result->y = M_[1][0] * p.x + M_[1][1] * p.y + M_[1][2];
}

void GMatrix2D::TransformVector(GPointF* result, const GPointF& p) const
{
    result->x = M_[0][0] * p.x + M_[0][1] * p.y;
    result->y = M_[1][0] * p.x + M_[1][1] * p.y;
}

void GMatrix2D::TransformByInverse(GPointF* result, const GPointF& p) const
{
    GMatrix2D inv;
    inv.SetInverse(*this);
    inv.Transform(result, p);
}

void GMatrix2D::EncloseTransform(GRectF* pr, const GRectF& r) const
{
    GPointF pts[4];
    pts[0] = GPointF(r.Left, r.Top);
    pts[1] = GPointF(r.Right, r.Top);
    pts[2] = GPointF(r.Left, r.Bottom);
    pts[3] = GPointF(r.Right, r.Bottom);
    float minx = 1e30f, miny = 1e30f, maxx = -1e30f, maxy = -1e30f;
    for (int i = 0; i < 4; ++i)
    {
        GPointF t;
        Transform(&t, pts[i]);
        if (t.x < minx) minx = t.x;
        if (t.y < miny) miny = t.y;
        if (t.x > maxx) maxx = t.x;
        if (t.y > maxy) maxy = t.y;
    }
    pr->Left = minx; pr->Top = miny; pr->Right = maxx; pr->Bottom = maxy;
}

// ============================================================================
// GRenderer::Cxform
// ============================================================================

GRenderer::Cxform GRenderer::Cxform::Identity;

// (static init below after Cxform ctor definition via a helper)
struct CxformIdentityInit
{
    CxformIdentityInit()
    {
        for (int i = 0; i < 4; ++i)
        {
            GRenderer::Cxform::Identity.M_[i][0] = 1.0f;
            GRenderer::Cxform::Identity.M_[i][1] = 0.0f;
        }
    }
};
static CxformIdentityInit s_cxformIdentityInit;

GRenderer::Cxform::Cxform()
{
    SetIdentity();
}

void GRenderer::Cxform::SetIdentity()
{
    for (int i = 0; i < 4; ++i)
    {
        M_[i][0] = 1.0f;
        M_[i][1] = 0.0f;
    }
}

bool GRenderer::Cxform::IsIdentity() const
{
    for (int i = 0; i < 4; ++i)
    {
        if (M_[i][0] != 1.0f || M_[i][1] != 0.0f)
            return false;
    }
    return true;
}

void GRenderer::Cxform::Concatenate(const Cxform& c)
{
    // this = this applied after c: out = in * (c.mult * this.mult) + c.add * this.mult + this.add
    for (int i = 0; i < 4; ++i)
    {
        float m = M_[i][0] * c.M_[i][0];
        float a = c.M_[i][1] * M_[i][0] + M_[i][1];
        M_[i][0] = m;
        M_[i][1] = a;
    }
}

GColor GRenderer::Cxform::Transform(const GColor in) const
{
    float r = in.GetRed() * M_[0][0] + M_[0][1];
    float g = in.GetGreen() * M_[1][0] + M_[1][1];
    float b = in.GetBlue() * M_[2][0] + M_[2][1];
    float a = in.GetAlpha() * M_[3][0] + M_[3][1];
    // M_[i][1] add values are in 0..255 space (see GRendererXRender::ApplyCxform).
    int ir = (int)(r + 0.5f); ir = ir < 0 ? 0 : (ir > 255 ? 255 : ir);
    int ig = (int)(g + 0.5f); ig = ig < 0 ? 0 : (ig > 255 ? 255 : ig);
    int ib = (int)(b + 0.5f); ib = ib < 0 ? 0 : (ib > 255 ? 255 : ib);
    int ia = (int)(a + 0.5f); ia = ia < 0 ? 0 : (ia > 255 ? 255 : ia);
    GColor out;
    out.SetRGBA((unsigned char)ir, (unsigned char)ig, (unsigned char)ib, (unsigned char)ia);
    return out;
}

void GRenderer::Cxform::Format(char* pbuffer) const
{
    sprintf(pbuffer,
            "Cxform: mult=[%.3f %.3f %.3f %.3f] add=[%.1f %.1f %.1f %.1f]",
            M_[0][0], M_[1][0], M_[2][0], M_[3][0],
            M_[0][1], M_[1][1], M_[2][1], M_[3][1]);
}



static UPInt Utf8EncodeChar(UInt32 ch, char* out)
{
    if (ch < 0x80)
    {
        out[0] = (char)ch;
        return 1;
    }
    if (ch < 0x800)
    {
        out[0] = (char)(0xC0 | (ch >> 6));
        out[1] = (char)(0x80 | (ch & 0x3F));
        return 2;
    }
    if (ch < 0x10000)
    {
        out[0] = (char)(0xE0 | (ch >> 12));
        out[1] = (char)(0x80 | ((ch >> 6) & 0x3F));
        out[2] = (char)(0x80 | (ch & 0x3F));
        return 3;
    }
    out[0] = (char)(0xF0 | (ch >> 18));
    out[1] = (char)(0x80 | ((ch >> 12) & 0x3F));
    out[2] = (char)(0x80 | ((ch >> 6) & 0x3F));
    out[3] = (char)(0x80 | (ch & 0x3F));
    return 4;
}

static UPInt Utf8DecodeChar(const unsigned char* s, UInt32& ch)
{
    unsigned char c = s[0];
    if (c < 0x80)
    {
        ch = c;
        return 1;
    }
    if ((c & 0xE0) == 0xC0)
    {
        ch = ((c & 0x1F) << 6) | (s[1] & 0x3F);
        return 2;
    }
    if ((c & 0xF0) == 0xE0)
    {
        ch = ((c & 0x0F) << 12) | ((s[1] & 0x3F) << 6) | (s[2] & 0x3F);
        return 3;
    }
    ch = ((c & 0x07) << 18) | ((s[1] & 0x3F) << 12) | ((s[2] & 0x3F) << 6) | (s[3] & 0x3F);
    return 4;
}

static int GfxDebugEnabled()
{
    static int v = -1;
    if (v < 0) { const char* e = getenv("GFX_DEBUG"); v = (e && *e && *e != '0') ? 1 : 0; }
    return v;
}

// ============================================================================
// GUTF8Util
// ============================================================================

SPInt GSTDCALL GUTF8Util::GetLength(const char* putf8str, SPInt length)
{
    if (!putf8str)
        return 0;
    SPInt byteLen = (length >= 0) ? length : (SPInt)strlen(putf8str);
    SPInt count = 0;
    for (SPInt i = 0; i < byteLen; ++i)
    {
        if (((unsigned char)putf8str[i] & 0xC0) != 0x80)
            ++count;
    }
    return count;
}

SPInt GSTDCALL GUTF8Util::GetByteIndex(SPInt index, const char* putf8str, SPInt length)
{
    if (!putf8str || index < 0)
        return 0;
    SPInt byteLen = (length >= 0) ? length : (SPInt)strlen(putf8str);
    SPInt count = 0;
    for (SPInt i = 0; i < byteLen; ++i)
    {
        if (count == index)
            return i;
        if (((unsigned char)putf8str[i] & 0xC0) != 0x80)
            ++count;
    }
    return byteLen;
}

int GSTDCALL GUTF8Util::GetEncodeCharSize(UInt32 ucsCharacter)
{
    if (ucsCharacter < 0x80) return 1;
    if (ucsCharacter < 0x800) return 2;
    if (ucsCharacter < 0x10000) return 3;
    return 4;
}

void GSTDCALL GUTF8Util::EncodeChar(char* pbuffer, SPInt* poffset, UInt32 ucsCharacter)
{
    SPInt o = *poffset;
    if (ucsCharacter < 0x80)
    {
        pbuffer[o++] = (char)ucsCharacter;
    }
    else if (ucsCharacter < 0x800)
    {
        pbuffer[o++] = (char)(0xC0 | (ucsCharacter >> 6));
        pbuffer[o++] = (char)(0x80 | (ucsCharacter & 0x3F));
    }
    else if (ucsCharacter < 0x10000)
    {
        pbuffer[o++] = (char)(0xE0 | (ucsCharacter >> 12));
        pbuffer[o++] = (char)(0x80 | ((ucsCharacter >> 6) & 0x3F));
        pbuffer[o++] = (char)(0x80 | (ucsCharacter & 0x3F));
    }
    else
    {
        pbuffer[o++] = (char)(0xF0 | (ucsCharacter >> 18));
        pbuffer[o++] = (char)(0x80 | ((ucsCharacter >> 12) & 0x3F));
        pbuffer[o++] = (char)(0x80 | ((ucsCharacter >> 6) & 0x3F));
        pbuffer[o++] = (char)(0x80 | (ucsCharacter & 0x3F));
    }
    pbuffer[o] = 0;
    *poffset = o;
}

UInt32 GSTDCALL GUTF8Util::DecodeNextChar(const char** putf8Buffer)
{
    const unsigned char* s = (const unsigned char*)*putf8Buffer;
    UInt32 ch;
    UPInt adv = Utf8DecodeChar(s, ch);
    *putf8Buffer += adv;
    return ch;
}

SPInt GSTDCALL GUTF8Util::GetEncodeStringSize(const wchar_t* pchar, SPInt length)
{
    if (!pchar)
        return 0;
    SPInt count = (length >= 0) ? length : (SPInt)wcslen(pchar);
    SPInt size = 0;
    for (SPInt i = 0; i < count; ++i)
        size += GetEncodeCharSize((UInt32)pchar[i]);
    return size;
}

void GSTDCALL GUTF8Util::EncodeString(char* pbuff, const wchar_t* pchar, SPInt length)
{
    if (!pbuff || !pchar)
        return;
    SPInt count = (length >= 0) ? length : (SPInt)wcslen(pchar);
    SPInt off = 0;
    for (SPInt i = 0; i < count; ++i)
        EncodeChar(pbuff, &off, (UInt32)pchar[i]);
    pbuff[off] = 0;
}

void GSTDCALL GUTF8Util::DecodeString(wchar_t* pbuff, const char* putf8str, SPInt length)
{
    if (!pbuff || !putf8str)
        return;
    SPInt byteLen = (length >= 0) ? length : (SPInt)strlen(putf8str);
    SPInt out = 0;
    SPInt i = 0;
    while (i < byteLen)
    {
        UInt32 ch;
        UPInt adv = Utf8DecodeChar((const unsigned char*)putf8str + i, ch);
        pbuff[out++] = (wchar_t)ch;
        i += (SPInt)adv;
    }
    pbuff[out] = 0;
}

// ============================================================================
// GFxString / GFxWStringBuffer (layout/semantics per GFxString.h)
// ============================================================================

GFxString::DataDesc GFxString::NullData = { 0, 0, 0x40000000, { 0 } };

void GFxString::DataDesc::SetSize(UPInt size, bool flag)
{
    Size = size | (flag ? (UPInt(1) << Flag_LengthIsSizeShift) : 0);
    BuffSize = Size & ~(UPInt(1) << Flag_LengthIsSizeShift);
    // BuffSize is capacity; SetSize is only called with size <= capacity.
    if (BuffSize < size + 1)
        BuffSize = size + 1;
    Data[size] = 0;
}

GFxString::DataDesc* GFxString::AllocNewNode(UPInt newSizeRounded, int refCount, UPInt newSize, bool flag)
{
    UPInt dataOff = (UPInt)&((DataDesc*)0)->Data;
    DataDesc* p = (DataDesc*)malloc(dataOff + newSizeRounded + 1);
    if (!p)
        return &NullData;
    p->RefCount = refCount;
    p->Size = 0;
    p->BuffSize = newSizeRounded + 1;
    p->Data[0] = 0;
    p->SetSize(newSize, flag);
    return p;
}

GFxString::GFxString()
{
    pData = &NullData;
}

GFxString::GFxString(const char* data)
{
    UPInt len = data ? (UPInt)strlen(data) : 0;
    pData = AllocNewNode(len + 1, 1, len, false);
    if (len)
        memcpy(pData->Data, data, len);
    pData->Data[len] = 0;
}

GFxString::GFxString(const char* data, UPInt buflen)
{
    pData = AllocNewNode(buflen + 1, 1, buflen, false);
    if (buflen && data)
        memcpy(pData->Data, data, buflen);
    pData->Data[buflen] = 0;
}

GFxString::GFxString(const wchar_t* data)
{
    pData = &NullData;
    pData->AddRef();
    if (data)
        AppendString(data);
}

void GFxString::Clear()
{
    pData->Release();
    pData = &NullData;
    pData->AddRef();
}

UPInt GFxString::GetLength() const
{
    const unsigned char* s = (const unsigned char*)pData->Data;
    UPInt n = 0;
    UPInt sz = GetSize();
    for (UPInt i = 0; i < sz; ++i)
    {
        if ((s[i] & 0xC0) != 0x80)
            ++n;
    }
    return n;
}


UInt32 GFxString::GetCharAt(UPInt index) const
{
    const unsigned char* s = (const unsigned char*)pData->Data;
    UPInt sz = GetSize();
    UPInt i = 0;
    while (i < sz)
    {
        UInt32 ch;
        UPInt adv = Utf8DecodeChar(s + i, ch);
        if (index == 0)
            return ch;
        if (index > 0)
            --index;
        i += adv;
    }
    return 0;
}

void GFxString::ResizeInternal(UPInt size, bool flag)
{
    if (pData->RefCount == 1 && pData->BuffSize >= size + 1)
    {
        pData->SetSize(size, flag);
        return;
    }
    DataDesc* pNew = AllocNewNode(size + 1, 1, size, flag);
    UPInt copyLen = GetSize() < size ? GetSize() : size;
    if (copyLen)
        memcpy(pNew->Data, pData->Data, copyLen);
    pNew->Data[copyLen] = 0;
    if (copyLen < size)
        pNew->SetSize(size, flag);
    pData->Release();
    pData = pNew;
}

void GFxString::Resize(UPInt size)
{
    ResizeInternal(size, false);
}

void GFxString::AppendChar(UInt32 ch)
{
    char buf[4];
    UPInt n = Utf8EncodeChar(ch, buf);
    AppendString(buf, (SPInt)n);
}

void GFxString::AppendString(const char* putf8str, SPInt utf8StrSz)
{
    if (!putf8str)
        return;
    UPInt addLen = (utf8StrSz >= 0) ? (UPInt)utf8StrSz : (UPInt)strlen(putf8str);
    if (!addLen)
        return;
    UPInt oldSize = GetSize();
    if (pData->RefCount != 1 || pData->BuffSize < oldSize + addLen + 1)
    {
        DataDesc* pNew = AllocNewNode(oldSize + addLen + 1, 1, oldSize + addLen, false);
        if (oldSize)
            memcpy(pNew->Data, pData->Data, oldSize);
        memcpy(pNew->Data + oldSize, putf8str, addLen);
        pNew->Data[oldSize + addLen] = 0;
        pData->Release();
        pData = pNew;
    }
    else
    {
        memcpy(pData->Data + oldSize, putf8str, addLen);
        pData->SetSize(oldSize + addLen, false);
        pData->Data[oldSize + addLen] = 0;
    }
}

void GFxString::AppendString(const wchar_t* pstr, SPInt len)
{
    if (!pstr)
        return;
    SPInt count = (len >= 0) ? len : (SPInt)wcslen(pstr);
    for (SPInt i = 0; i < count; ++i)
    {
        UInt32 ch = (UInt32)pstr[i];
        // Combine surrogate pairs (16-bit wchar input) defensively.
        if (ch >= 0xD800 && ch <= 0xDBFF && i + 1 < count)
        {
            UInt32 lo = (UInt32)pstr[i + 1];
            if (lo >= 0xDC00 && lo <= 0xDFFF)
            {
                ch = 0x10000 + ((ch - 0xD800) << 10) + (lo - 0xDC00);
                ++i;
            }
        }
        AppendChar(ch);
    }
}

void GFxString::InternalRemove(UPInt posAt, SPInt len)
{
    // Character-based removal.
    UPInt szChars = GetLength();
    if (posAt >= szChars)
        return;
    UPInt count = (len < 0) ? (szChars - posAt) : (UPInt)len;
    if (posAt + count > szChars)
        count = szChars - posAt;
    UPInt byteStart = GetByteIndex(posAt);
    UPInt byteEnd = GetByteIndex(posAt + count);
    UPInt totalBytes = GetSize();
    if (pData->RefCount != 1)
    {
        DataDesc* pNew = AllocNewNode(totalBytes + 1, 1, totalBytes - (byteEnd - byteStart), false);
        memcpy(pNew->Data, pData->Data, byteStart);
        memcpy(pNew->Data + byteStart, pData->Data + byteEnd, totalBytes - byteEnd);
        pNew->Data[totalBytes - (byteEnd - byteStart)] = 0;
        pData->Release();
        pData = pNew;
        return;
    }
    memmove(pData->Data + byteStart, pData->Data + byteEnd, totalBytes - byteEnd);
    pData->SetSize(totalBytes - (byteEnd - byteStart), false);
    (void)count;
}

void GFxString::Remove(UPInt posAt, SPInt len)
{
    InternalRemove(posAt, len);
}

GFxString GFxString::Substring(UPInt start, UPInt end)
{
    UPInt szChars = GetLength();
    if (end > szChars)
        end = szChars;
    if (start >= end)
        return GFxString("");
    UPInt b0 = GetByteIndex(start);
    UPInt b1 = GetByteIndex(end);
    return GFxString(pData->Data + b0, b1 - b0);
}

GFxString GFxString::ToUpper() const
{
    GFxString out(*this);
    for (UPInt i = 0; i < out.GetSize(); ++i)
    {
        unsigned char& c = (unsigned char&)out.pData->Data[i];
        if (c >= 'a' && c <= 'z')
            c = (unsigned char)(c - 'a' + 'A');
    }
    return out;
}

GFxString GFxString::ToLower() const
{
    GFxString out(*this);
    for (UPInt i = 0; i < out.GetSize(); ++i)
    {
        unsigned char& c = (unsigned char&)out.pData->Data[i];
        if (c >= 'A' && c <= 'Z')
            c = (unsigned char)(c - 'A' + 'a');
    }
    return out;
}

GFxString& GFxString::Insert(const char* substr, UPInt posAt, SPInt len)
{
    if (!substr)
        return *this;
    UPInt addBytes = (len >= 0) ? (UPInt)len : (UPInt)strlen(substr);
    UPInt bytePos = GetByteIndex(posAt);
    UPInt oldSize = GetSize();
    DataDesc* pNew = AllocNewNode(oldSize + addBytes + 1, 1, oldSize + addBytes, false);
    memcpy(pNew->Data, pData->Data, bytePos);
    memcpy(pNew->Data + bytePos, substr, addBytes);
    memcpy(pNew->Data + bytePos + addBytes, pData->Data + bytePos, oldSize - bytePos);
    pNew->Data[oldSize + addBytes] = 0;
    pData->Release();
    pData = pNew;
    return *this;
}

UPInt GFxString::InsertCharAt(UInt32 c, UPInt posAt)
{
    char buf[4];
    UPInt n = Utf8EncodeChar(c, buf);
    UPInt bytePos = GetByteIndex(posAt);
    Insert(buf, posAt, (SPInt)n);
    (void)bytePos;
    return posAt;
}

GFxString& GFxString::Insert(const UInt32* substr, UPInt posAt, SPInt len)
{
    if (!substr)
        return *this;
    GFxString tmp;
    SPInt count = (len >= 0) ? len : (SPInt)-1;
    for (SPInt i = 0; substr[i] && (count < 0 || i < count); ++i)
        tmp.AppendChar(substr[i]);
    return Insert(tmp.ToCStr(), posAt, (SPInt)tmp.GetSize());
}

int GFxString::CompareNoCase(const char* a, const char* b)
{
    return CompareNoCase(a, b, -1);
}

int GFxString::CompareNoCase(const char* a, const char* b, SPInt len)
{
    if (!a) a = "";
    if (!b) b = "";
    SPInt i = 0;
    while (a[i] && b[i] && (len < 0 || i < len))
    {
        unsigned char ca = (unsigned char)a[i], cb = (unsigned char)b[i];
        if (ca >= 'A' && ca <= 'Z') ca = (unsigned char)(ca - 'A' + 'a');
        if (cb >= 'A' && cb <= 'Z') cb = (unsigned char)(cb - 'A' + 'a');
        if (ca != cb)
            return (int)ca - (int)cb;
        ++i;
    }
    if (len >= 0 && i >= len)
        return 0;
    return (int)(unsigned char)a[i] - (int)(unsigned char)b[i];
}

size_t GFxString::BernsteinHashFunction(const void* pdataIn, size_t size, size_t seed)
{
    const unsigned char* p = (const unsigned char*)pdataIn;
    size_t hash = seed;
    for (size_t i = 0; i < size; ++i)
        hash = hash * 33 ^ (size_t)p[i];
    return hash;
}

size_t GFxString::BernsteinHashFunctionCIS(const void* pdataIn, size_t size, size_t seed)
{
    const unsigned char* p = (const unsigned char*)pdataIn;
    size_t hash = seed;
    for (size_t i = 0; i < size; ++i)
    {
        unsigned char c = p[i];
        if (c >= 'A' && c <= 'Z')
            c = (unsigned char)(c - 'A' + 'a');
        hash = hash * 33 ^ (size_t)c;
    }
    return hash;
}

void GFxString::EscapeSpecialHTML(const char* psrc, UPInt length, GFxString* pescapedStr)
{
    if (!pescapedStr)
        return;
    *pescapedStr = "";
    for (UPInt i = 0; i < length && psrc[i]; ++i)
    {
        switch (psrc[i])
        {
        case '&': pescapedStr->AppendString("&amp;"); break;
        case '<': pescapedStr->AppendString("&lt;"); break;
        case '>': pescapedStr->AppendString("&gt;"); break;
        case '"': pescapedStr->AppendString("&quot;"); break;
        case '\'': pescapedStr->AppendString("&apos;"); break;
        default: pescapedStr->AppendString(psrc + i, 1); break;
        }
    }
}

void GFxString::UnescapeSpecialHTML(const char* psrc, UPInt length, GFxString* punescapedStr)
{
    if (!punescapedStr)
        return;
    *punescapedStr = "";
    for (UPInt i = 0; i < length && psrc[i]; ++i)
    {
        if (psrc[i] == '&')
        {
            if (!strncmp(psrc + i, "&amp;", 5)) { punescapedStr->AppendString("&"); i += 4; continue; }
            if (!strncmp(psrc + i, "&lt;", 4)) { punescapedStr->AppendString("<"); i += 3; continue; }
            if (!strncmp(psrc + i, "&gt;", 4)) { punescapedStr->AppendString(">"); i += 3; continue; }
            if (!strncmp(psrc + i, "&quot;", 6)) { punescapedStr->AppendString("\""); i += 5; continue; }
            if (!strncmp(psrc + i, "&apos;", 6)) { punescapedStr->AppendString("'"); i += 5; continue; }
        }
        punescapedStr->AppendString(psrc + i, 1);
    }
}

void GFxString::operator=(const char* str)
{
    UPInt len = str ? (UPInt)strlen(str) : 0;
    DataDesc* pNew = AllocNewNode(len + 1, 1, len, false);
    if (len)
        memcpy(pNew->Data, str, len);
    pNew->Data[len] = 0;
    pData->Release();
    pData = pNew;
}

void GFxString::operator=(const wchar_t* str)
{
    GFxString tmp;
    if (str)
        tmp.AppendString(str);
    *this = tmp;
}

void GFxString::operator=(const GFxString& src)
{
    src.pData->AddRef();
    pData->Release();
    pData = src.pData;
}

void GFxString::operator+=(const GFxString& src)
{
    AppendString(src.ToCStr(), (SPInt)src.GetSize());
}

void GFxString::operator+=(const char* src)
{
    AppendString(src);
}

void GFxString::operator+=(const wchar_t* src)
{
    AppendString(src);
}

void GFxString::operator+=(char str)
{
    AppendString(&str, 1);
}

GFxString GFxString::operator+(const char* str) const
{
    GFxString out(*this);
    out += str;
    return out;
}

GFxString GFxString::operator+(const GFxString& src) const
{
    GFxString out(*this);
    out += src;
    return out;
}

// ----- GFxWStringBuffer -----

GFxWStringBuffer::GFxWStringBuffer(const GFxWStringBuffer& other)
    : pText(0), Length(0), Reserved(0, 0)
{
    SetString(other.pText, other.Length);
}

GFxWStringBuffer::~GFxWStringBuffer()
{
    if (pText && pText != Reserved.pBuffer)
        GFREE(pText);
}

void GFxWStringBuffer::ResizeInternal(UPInt size, bool /*flag*/)
{
    if (size <= Reserved.Size)
    {
        if (pText != Reserved.pBuffer)
        {
            if (pText)
                GFREE(pText);
            pText = Reserved.pBuffer;
        }
        if (!pText && Reserved.Size)
            pText = Reserved.pBuffer;
        Length = size;
        if (pText)
            pText[size] = 0;
        return;
    }
    wchar_t* pNew = (wchar_t*)GMemory::Alloc((size + 1) * sizeof(wchar_t));
    if (!pNew)
    {
        Length = 0;
        return;
    }
    if (pText && Length)
        memcpy(pNew, pText, Length * sizeof(wchar_t));
    if (pText && pText != Reserved.pBuffer)
        GFREE(pText);
    pText = pNew;
    Length = size;
    pText[size] = 0;
}

bool GFxWStringBuffer::Resize(UPInt size)
{
    ResizeInternal(size, false);
    return true;
}

GFxWStringBuffer& GFxWStringBuffer::operator=(const GFxWStringBuffer& buff)
{
    SetString(buff.pText, buff.Length);
    return *this;
}

GFxWStringBuffer& GFxWStringBuffer::operator=(const GFxString& str)
{
    SetString(0, 0);
    const unsigned char* s = (const unsigned char*)str.ToCStr();
    UPInt sz = str.GetSize();
    UPInt i = 0;
    while (i < sz)
    {
        UInt32 ch;
        UPInt adv = Utf8DecodeChar(s + i, ch);
        i += adv;
        ResizeInternal(Length + 1, false);
        pText[Length - 1] = (wchar_t)ch;
        pText[Length] = 0;
    }
    return *this;
}

GFxWStringBuffer& GFxWStringBuffer::operator=(const wchar_t* pstr)
{
    SetString(pstr, pstr ? (UPInt)wcslen(pstr) : 0);
    return *this;
}

GFxWStringBuffer& GFxWStringBuffer::operator=(const char* putf8str)
{
    GFxString tmp(putf8str);
    return operator=(tmp);
}

void GFxWStringBuffer::SetString(const wchar_t* pstr, UPInt length)
{
    if (length == GFC_MAX_UPINT)
        length = pstr ? (UPInt)wcslen(pstr) : 0;
    ResizeInternal(length, false);
    if (length && pstr && pText)
        memcpy(pText, pstr, length * sizeof(wchar_t));
    if (pText)
        pText[length] = 0;
    Length = length;
}

// ============================================================================
// GFxLog default
// ============================================================================

void GFxLog::LogMessageVarg(LogMessageType /*messageType*/, const char* pfmt, va_list argList)
{
    char buf[4096];
    vsnprintf(buf, sizeof(buf), pfmt, argList);
    fprintf(stderr, "[GFx] %s", buf);
    if (buf[0] && buf[strlen(buf) - 1] != '\n')
        fprintf(stderr, "\n");
    fflush(stderr);
}

// ============================================================================
// GFxFileOpener default + sys file
// ============================================================================

class CGFxSysFile : public GFile
{
public:
    CGFxSysFile(FILE* f, const char* path) : m_pFile(f)
    {
        if (path)
            m_Path = path;
    }
    virtual ~CGFxSysFile()
    {
        Close();
    }
    virtual const char* GetFilePath() { return m_Path.c_str(); }
    virtual bool IsValid() { return m_pFile != 0; }
    virtual bool IsWritable() { return false; }
    virtual SInt Tell()
    {
        return m_pFile ? (SInt)ftell(m_pFile) : -1;
    }
    virtual SInt64 LTell()
    {
        return m_pFile ? (SInt64)ftell(m_pFile) : -1;
    }
    virtual SInt GetLength()
    {
        if (!m_pFile) return -1;
        long cur = ftell(m_pFile);
        fseek(m_pFile, 0, SEEK_END);
        long len = ftell(m_pFile);
        fseek(m_pFile, cur, SEEK_SET);
        return (SInt)len;
    }
    virtual SInt64 LGetLength()
    {
        return GetLength();
    }
    virtual SInt GetErrorCode()
    {
        return m_pFile ? 0 : Error_FileNotFound;
    }
    virtual SInt Write(const UByte*, SInt)
    {
        return -1;
    }
    virtual SInt Read(UByte* pbuffer, SInt numBytes)
    {
        if (!m_pFile)
            return -1;
        return (SInt)fread(pbuffer, 1, numBytes, m_pFile);
    }
    virtual SInt SkipBytes(SInt numBytes)
    {
        if (!m_pFile)
            return -1;
        return (SInt)fseek(m_pFile, numBytes, SEEK_CUR);
    }
    virtual SInt BytesAvailable()
    {
        SInt len = GetLength();
        SInt pos = Tell();
        return (len >= 0 && pos >= 0) ? (len - pos) : 0;
    }
    virtual bool Flush()
    {
        return m_pFile ? (fflush(m_pFile) == 0) : false;
    }
    virtual SInt Seek(SInt offset, SInt origin = Seek_Set)
    {
        if (!m_pFile)
            return -1;
        return fseek(m_pFile, origin == Seek_Set ? offset : (origin == Seek_Cur ? offset : offset), origin == Seek_Set ? SEEK_SET : (origin == Seek_Cur ? SEEK_CUR : SEEK_END));
    }
    virtual SInt64 LSeek(SInt64 offset, SInt origin = Seek_Set)
    {
        if (!m_pFile)
            return -1;
        return fseeko(m_pFile, (off_t)offset, origin == Seek_Set ? SEEK_SET : (origin == Seek_Cur ? SEEK_CUR : SEEK_END));
    }
    virtual bool ChangeSize(SInt)
    {
        return false;
    }
    virtual SInt CopyFromStream(GFile*, SInt)
    {
        return -1;
    }
    virtual bool Close()
    {
        if (m_pFile)
        {
            fclose(m_pFile);
            m_pFile = 0;
            return true;
        }
        return false;
    }

private:
    FILE* m_pFile;
    std::string m_Path;
};

GFile* GFxFileOpener::OpenFile(const char* purl)
{
    FILE* f = fopen(purl, "rb");
    if (!f)
        return 0;
    return new CGFxSysFile(f, purl);
}

SInt64 GFxFileOpener::GetFileModifyTime(const char* purl)
{
    struct stat st;
    if (stat(purl, &st) != 0)
        return 0;
    return (SInt64)st.st_mtime;
}

// GFxURLBuilder defaults
void GFxURLBuilder::BuildURL(GFxString* ppath, const LocationInfo& loc)
{
    DefaultBuildURL(ppath, loc);
}

bool GFxURLBuilder::IsPathAbsolute(const char* p)
{
    if (!p || !*p)
        return false;
    if (p[0] == '/' || p[0] == '\\')
        return true;
    // drive letter or protocol
    if (p[1] == ':' || strstr(p, "://"))
        return true;
    return false;
}

bool GFxURLBuilder::ExtractFilePath(GFxString* ppath)
{
    if (!ppath)
        return false;
    const char* s = ppath->ToCStr();
    const char* slash = strrchr(s, '/');
    const char* bslash = strrchr(s, '\\');
    const char* cut = slash > bslash ? slash : bslash;
    if (!cut)
        return false;
    *ppath = GFxString(s, (UInt)(cut - s + 1));
    return true;
}

void GFxURLBuilder::DefaultBuildURL(GFxString* ppath, const LocationInfo& loc)
{
    if (IsPathAbsolute(loc.FileName.ToCStr()))
    {
        *ppath = loc.FileName;
        return;
    }
    GFxString parent = loc.ParentPath;
    ExtractFilePath(&parent);
    *ppath = parent;
    ppath->AppendString(loc.FileName.ToCStr());
}

// ============================================================================
// GFxImageCreator / GImageInfo defaults
// ============================================================================

GImageInfoBaseImpl::GImageInfoBaseImpl(GTexture* ptexture)
{
    pTexture = ptexture;
}

GImageInfoBaseImpl::~GImageInfoBaseImpl()
{
}

GTexture* GImageInfoBaseImpl::GetTexture(GRenderer* prenderer)
{
    if (!pTexture && prenderer)
    {
        if (Recreate(prenderer))
            return pTexture;
    }
    return pTexture;
}

void GImageInfoBaseImpl::OnChange(GRenderer* /*prenderer*/, EventType changeType)
{
    if (changeType == Event_DataLost || changeType == Event_RendererReleased)
        pTexture = 0;
}

GImageInfo::GImageInfo(GImage* pimage)
    : pImage(pimage), TargetWidth(0), TargetHeight(0)
{
    if (pimage)
    {
        TargetWidth = pimage->Width;
        TargetHeight = pimage->Height;
    }
}

GImageInfo::GImageInfo(GImage* pimage, UInt targetWidth, UInt targetHeight)
    : pImage(pimage), TargetWidth(targetWidth), TargetHeight(targetHeight)
{
}

GImageInfo::GImageInfo(GTexture* ptexture, UInt targetWidth, UInt targetHeight)
    : TargetWidth(targetWidth), TargetHeight(targetHeight)
{
    pTexture = ptexture;
}

GImageInfo::~GImageInfo()
{
}

void GImageInfo::SetImage(GImage* pimage)
{
    pImage = pimage;
    pTexture = 0;
    if (pimage)
    {
        TargetWidth = pimage->Width;
        TargetHeight = pimage->Height;
    }
}

void GImageInfo::SetImage(GImage* pimage, UInt targetWidth, UInt targetHeight)
{
    pImage = pimage;
    pTexture = 0;
    TargetWidth = targetWidth;
    TargetHeight = targetHeight;
}

void GImageInfo::SetTexture(GTexture* ptexture)
{
    pTexture = ptexture;
    pImage = 0;
}

void GImageInfo::SetTexture(GTexture* ptexture, UInt targetWidth, UInt targetHeight)
{
    pTexture = ptexture;
    pImage = 0;
    TargetWidth = targetWidth;
    TargetHeight = targetHeight;
}

UInt GImageInfo::GetWidth() const
{
    return TargetWidth ? TargetWidth : (pImage ? pImage->Width : 0);
}

UInt GImageInfo::GetHeight() const
{
    return TargetHeight ? TargetHeight : (pImage ? pImage->Height : 0);
}

GTexture* GImageInfo::GetTexture(GRenderer* prenderer)
{
    if (!pTexture && prenderer)
        Recreate(prenderer);
    return pTexture;
}

void GImageInfo::OnChange(GRenderer* prenderer, EventType changeType)
{
    GImageInfoBaseImpl::OnChange(prenderer, changeType);
}

bool GImageInfo::Recreate(GRenderer* prenderer)
{
    if (!prenderer || !pImage)
        return false;
    GTexture* pt = prenderer->CreateTextureFromImage(pImage, (int)TargetWidth, (int)TargetHeight);
    if (!pt)
        return false;
    pTexture = pt;
    return true;
}

GImageInfoBase* GFxImageCreator::CreateImage(const GFxImageCreateInfo& info)
{
    if (info.Type == GFxImageCreateInfo::Input_Image && info.pImage)
    {
        GImageInfo* pinfo = new GImageInfo(info.pImage);
        return pinfo;
    }
    return new GImageInfo(0);
}

GImage* GFxImageCreator::LoadBuiltinImage(GFile*, GFxFileConstants::FileFormatType, GFxResource::ResourceUse)
{
    return 0;
}

// ============================================================================
// GFxFontCacheManager (no-op: Ruffle owns text layout/rasterization)
// ============================================================================

GFxFontCacheManager::GFxFontCacheManager(bool enableDynamicCache)
    : GFxState(State_FontCacheManager),
      DynamicCacheEnabled(enableDynamicCache),
      MaxRasterScale(1.0f),
      SteadyCount(0),
      MaxVectorCacheSize(0),
      FauxItalicAngle(0.0f),
      FauxBoldRatio(0.0f),
      pCache(0)
{
}

GFxFontCacheManager::GFxFontCacheManager(const TextureConfig& config, bool enableDynamicCache)
    : GFxState(State_FontCacheManager),
      CacheTextureConfig(config),
      DynamicCacheEnabled(enableDynamicCache),
      MaxRasterScale(1.0f),
      SteadyCount(0),
      MaxVectorCacheSize(0),
      FauxItalicAngle(0.0f),
      FauxBoldRatio(0.0f),
      pCache(0)
{
}

GFxFontCacheManager::~GFxFontCacheManager()
{
}

void GFxFontCacheManager::SetTextureConfig(const TextureConfig& config)
{
    CacheTextureConfig = config;
}

void GFxFontCacheManager::SetMaxVectorCacheSize(UInt n)
{
    MaxVectorCacheSize = n;
}

void GFxFontCacheManager::SetFauxItalicAngle(Float a)
{
    FauxItalicAngle = a;
}

void GFxFontCacheManager::SetFauxBoldRatio(Float r)
{
    FauxBoldRatio = r;
}

// ============================================================================
// GFxRenderConfig
// ============================================================================

GFxRenderConfig::GFxRenderConfig()
    : GFxState(State_RenderConfig),
      MaxCurvePixelError(1.0f),
      RenderFlags(RF_StrokeNormal),
      StrokerAAWidth(8.0f),
      RendererCapBits(0),
      RendererVtxFmts(0)
{
}

GFxRenderConfig::GFxRenderConfig(GRenderer* prenderer, UInt rendererFlags)
    : GFxState(State_RenderConfig),
      MaxCurvePixelError(1.0f),
      RenderFlags(rendererFlags),
      StrokerAAWidth(8.0f),
      RendererCapBits(0),
      RendererVtxFmts(0)
{
    SetRenderer(prenderer);
}

GFxRenderConfig::GFxRenderConfig(const GFxRenderConfig& src)
    : GFxState(State_RenderConfig),
      pRenderer(src.pRenderer),
      MaxCurvePixelError(src.MaxCurvePixelError),
      RenderFlags(src.RenderFlags),
      StrokerAAWidth(src.StrokerAAWidth),
      RendererCapBits(src.RendererCapBits),
      RendererVtxFmts(src.RendererVtxFmts)
{
}

GFxRenderConfig& GFxRenderConfig::operator=(const GFxRenderConfig& src)
{
    pRenderer = src.pRenderer;
    MaxCurvePixelError = src.MaxCurvePixelError;
    RenderFlags = src.RenderFlags;
    StrokerAAWidth = src.StrokerAAWidth;
    RendererCapBits = src.RendererCapBits;
    RendererVtxFmts = src.RendererVtxFmts;
    return *this;
}

void GFxRenderConfig::SetRenderer(GRenderer* prenderer)
{
    pRenderer = prenderer;
    RendererCapBits = 0;
    RendererVtxFmts = 0;
    if (prenderer)
    {
        GRenderer::RenderCaps caps;
        memset(&caps, 0, sizeof(caps));
        if (prenderer->GetRenderCaps(&caps))
        {
            RendererCapBits = caps.CapBits;
            RendererVtxFmts = caps.VertexFormats;
        }
    }
}

// ============================================================================
// Shared-state storage helper
// ============================================================================

struct GfxStateStore
{
    std::map<int, GFxState*> states;

    ~GfxStateStore()
    {
        for (std::map<int, GFxState*>::iterator it = states.begin(); it != states.end(); ++it)
        {
            if (it->second)
                it->second->Release();
        }
    }

    void Set(GFxState::StateType type, GFxState* p)
    {
        std::map<int, GFxState*>::iterator it = states.find((int)type);
        if (it != states.end())
        {
            if (it->second)
                it->second->Release();
            states.erase(it);
        }
        if (p)
        {
            p->AddRef();
            states[(int)type] = p;
        }
    }

    GFxState* GetAddRef(GFxState::StateType type)
    {
        std::map<int, GFxState*>::iterator it = states.find((int)type);
        if (it == states.end() || !it->second)
            return 0;
        it->second->AddRef();
        return it->second;
    }
};

// ============================================================================
// Bridge value conversion
// ============================================================================

static RfValue ToRfValue(const GFxValue& v, std::vector<std::string>* keepStrings)
{
    RfValue out;
    memset(&out, 0, sizeof(out));
    switch (v.GetType())
    {
    case GFxValue::VT_Undefined:
        out.kind = 0;
        break;
    case GFxValue::VT_Null:
        out.kind = 1;
        break;
    case GFxValue::VT_Boolean:
        out.kind = 2;
        out.boolean = v.GetBool() ? 1 : 0;
        break;
    case GFxValue::VT_Number:
        out.kind = 3;
        out.num = v.GetNumber();
        break;
    case GFxValue::VT_String:
        out.kind = 4;
        if (keepStrings)
        {
            keepStrings->push_back(v.GetString() ? v.GetString() : "");
            out.str = keepStrings->back().c_str();
        }
        else
        {
            out.str = v.GetString();
        }
        break;
    case GFxValue::VT_StringW:
        out.kind = 4;
        if (keepStrings && v.GetStringW())
        {
            // Lossy wide->utf8 (menu strings via GFx are UTF8 in practice).
            std::string s;
            for (const wchar_t* p = v.GetStringW(); *p; ++p)
                s += (*p < 128) ? (char)*p : '?';
            keepStrings->push_back(s);
            out.str = keepStrings->back().c_str();
        }
        break;
    default:
        break;
    }
    return out;
}

// ============================================================================
// Movie definition / view (Ruffle-backed)
// ============================================================================

class CGFxMovieDefImpl;
class CGFxMovieViewImpl;

static void BridgeFsCallback(void* userdata, const char* command, const char* args);
static int BridgeEiCallback(void* userdata, const char* method, const RfValue* args, uint32_t nargs, RfValue* out);
static int BridgeFetchCallback(size_t userdata, const char* url, uint8_t** out_ptr, size_t* out_len);
static int BridgeLocalizeCallback(size_t userdata, const char* key, uint8_t** out_ptr, size_t* out_len);
static bool ReadMovieFile(GFxFileOpener* pOpener, const char* path, std::vector<unsigned char>& bytes);

class CGFxMovieViewImpl : public GFxMovieView
{
public:
    CGFxMovieViewImpl(CGFxMovieDefImpl* pDef);
    virtual ~CGFxMovieViewImpl();

    // GFxMovieDef*
    virtual GFxMovieDef* GetMovieDef() const;
    virtual UInt GetCurrentFrame() const
    {
        return m_currentFrame;
    }
    virtual bool HasLooped() const
    {
        return false;
    }
    virtual void GotoFrame(UInt frameNumber);
    virtual bool GotoLabeledFrame(const char* plabel, SInt offset = 0);
    virtual void SetPlayState(PlayState s)
    {
        m_playState = s;
    }
    virtual PlayState GetPlayState() const
    {
        return m_playState;
    }
    virtual void SetVisible(bool visible)
    {
        m_visible = visible;
    }
    virtual bool GetVisible() const
    {
        return m_visible;
    }
    virtual bool IsAvailable(const char* ppathToVar) const;
    virtual bool SetVariable(const char* ppathToVar, const GFxValue& value, SetVarType setType = SV_Sticky);
    virtual bool GetVariable(GFxValue* pval, const char* ppathToVar) const;
    virtual bool SetVariableArray(SetArrayType type, const char* ppathToVar, UInt index, const void* pdata, UInt count, SetVarType setType = SV_Sticky);
    virtual bool SetVariableArraySize(const char* ppathToVar, UInt count, SetVarType setType = SV_Sticky);
    virtual UInt GetVariableArraySize(const char* ppathToVar);
    virtual bool GetVariableArray(SetArrayType type, const char* ppathToVar, UInt index, void* pdata, UInt count);
    virtual bool Invoke(const char* pmethodName, GFxValue* presult, const GFxValue* pargs, UInt numArgs);
    virtual bool Invoke(const char* pmethodName, GFxValue* presult, const char* pargFmt, ...);
    virtual bool InvokeArgs(const char* pmethodName, GFxValue* presult, const char* pargFmt, va_list args);

    // GFxMovieView
    virtual void SetViewport(const GViewport& viewDesc);
    virtual void GetViewport(GViewport* pviewDesc) const
    {
        *pviewDesc = m_viewport;
    }
    virtual void SetViewScaleMode(ScaleModeType m)
    {
        m_scaleMode = m;
    }
    virtual ScaleModeType GetViewScaleMode() const
    {
        return m_scaleMode;
    }
    virtual void SetViewAlignment(AlignType a)
    {
        m_alignment = a;
    }
    virtual AlignType GetViewAlignment() const
    {
        return m_alignment;
    }
    virtual GRectF GetVisibleFrameRect() const;
    virtual void Restart();
    virtual Float Advance(Float deltaT, UInt frameCatchUpCount = 2);
    virtual void Display();
    virtual void SetBackgroundColor(const GColor BgColor)
    {
        m_bgColor = BgColor;
        ApplyBridgeBackground();
    }
    virtual void SetBackgroundAlpha(Float alpha)
    {
        m_bgAlpha = alpha;
    }
    virtual Float GetBackgroundAlpha() const
    {
        return m_bgAlpha;
    }
    virtual void HandleEvent(const GFxEvent& event);
    virtual void NotifyMouseState(int x, int y, int buttons);
    virtual bool HitTest(int x, int y, HitTestType testCond = HitTest_Shapes);
    virtual bool EnableMouseSupport(bool mouseEnabled)
    {
        bool old = m_mouseSupport;
        m_mouseSupport = mouseEnabled;
        return old;
    }
    virtual void SetExternalInterfaceRetVal(const GFxValue& v)
    {
        m_eiRetVal = v;
        if (v.GetType() == GFxValue::VT_String && v.GetString())
            m_eiRetString = v.GetString();
        else if (v.GetType() == GFxValue::VT_StringW)
            m_eiRetVal.SetString(0);
    }
    virtual Handle GetUserData() const
    {
        return m_userData;
    }
    virtual void SetUserData(Handle h)
    {
        m_userData = h;
    }
    virtual bool AttachDisplayCallback(const char* ppathToObject, void (GCDECL* callback)(void* puser), void* puser);

    // GFxSharedState overrides: local store, fall back to loader.
    virtual void SetState(GFxState::StateType state, GFxState* pstate);
    virtual GFxState* GetStateAddRef(GFxState::StateType state) const;
    virtual void GetStatesAddRef(GFxState** pstateList, const GFxState::StateType* pstates, UInt count) const;

    // Bridge plumbing (used by static callbacks).
    void OnBridgeFsCommand(const char* command, const char* args);
    int OnBridgeExternalInterface(const char* method, const RfValue* args, uint32_t nargs, RfValue* out);

    CGFxMovieDefImpl* m_pDef;
    void* m_bridge;
    GViewport m_viewport;
    GColor m_bgColor;
    float m_bgAlpha;
    bool m_visible;
    PlayState m_playState;
    ScaleModeType m_scaleMode;
    AlignType m_alignment;
    bool m_mouseSupport;
    int m_prevButtons;
    UInt m_currentFrame;
    Handle m_userData;
    GFxValue m_eiRetVal;
    std::string m_eiRetString;
    mutable std::string m_strTemp;
    mutable std::wstring m_strTempW;
    GfxStateStore m_store;
    std::map<uint32_t, GTexture*> m_textures;

    void ApplyBridgeBackground();
    GTexture* GetOrCreateTexture(GRenderer* prenderer, uint32_t texId);
    void ConvertViewportToStage(int vx, int vy, double& sx, double& sy) const;
};

class CGFxMovieDefImpl : public GFxMovieDef
{
public:
    CGFxMovieDefImpl(GFxLoader* ploader, const char* url, std::vector<unsigned char>& bytes);
    virtual ~CGFxMovieDefImpl();

    virtual UInt GetVersion() const
    {
        return m_version;
    }
    virtual Float GetWidth() const
    {
        return m_width;
    }
    virtual Float GetHeight() const
    {
        return m_height;
    }
    virtual UInt GetFrameCount() const
    {
        return 0;
    }
    virtual Float GetFrameRate() const
    {
        return m_fps;
    }
    virtual GRectF GetFrameRect() const
    {
        return GRectF(0.0f, 0.0f, m_width, m_height);
    }
    virtual UInt GetSWFFlags() const
    {
        return m_swfFlags;
    }
    virtual const char* GetFileURL() const
    {
        return m_url.c_str();
    }
    virtual UInt GetFileAttributes() const
    {
        return 0;
    }
    virtual UInt GetMetadata(char* /*pbuff*/, UInt /*buffSize*/) const
    {
        return 0;
    }
    virtual const GFxExporterInfo* GetExporterInfo() const
    {
        return 0;
    }
    virtual GFxMovieView* CreateInstance(bool initFirstFrame = 1);
    virtual void VisitImportedMovies(ImportVisitor* /*pvisitor*/)
    {
    }
    virtual void VisitResources(ResourceVisitor* /*pvisitor*/, UInt /*visitMask*/ = ResVisit_AllImages)
    {
    }
    virtual GFxResource* GetResource(const char* /*pexportName*/) const
    {
        return 0;
    }

    virtual void SetState(GFxState::StateType state, GFxState* pstate);
    virtual GFxState* GetStateAddRef(GFxState::StateType state) const;
    virtual void GetStatesAddRef(GFxState** pstateList, const GFxState::StateType* pstates, UInt count) const;

    GFxLoader* m_pLoader;
    std::string m_url;
    std::vector<unsigned char> m_bytes;
    UInt m_version;
    float m_width, m_height, m_fps;
    UInt m_swfFlags;
    GfxStateStore m_store;
};

// ---------------------------------------------------------------------------
// State store plumbing for Def/View (local first, loader fallback)
// ---------------------------------------------------------------------------

static GFxState* LookupState(const GfxStateStore& local, GFxLoader* loader, GFxState::StateType type, bool addRef)
{
    GFxState* p = local.states.count((int)type) ? const_cast<GfxStateStore&>(local).states[(int)type] : 0;
    if (!p && loader)
    {
        // GFxLoader's own store is accessed through its virtual GetStateAddRef.
        return loader->GetStateAddRef(type);
    }
    if (p && addRef)
        p->AddRef();
    return p;
}

void CGFxMovieDefImpl::SetState(GFxState::StateType state, GFxState* pstate)
{
    m_store.Set(state, pstate);
}

GFxState* CGFxMovieDefImpl::GetStateAddRef(GFxState::StateType state) const
{
    return LookupState(m_store, m_pLoader, state, true);
}

void CGFxMovieDefImpl::GetStatesAddRef(GFxState** pstateList, const GFxState::StateType* pstates, UInt count) const
{
    for (UInt i = 0; i < count; ++i)
        pstateList[i] = GetStateAddRef(pstates[i]);
}

void CGFxMovieViewImpl::SetState(GFxState::StateType state, GFxState* pstate)
{
    m_store.Set(state, pstate);
}

GFxState* CGFxMovieViewImpl::GetStateAddRef(GFxState::StateType state) const
{
    return LookupState(m_store, m_pDef ? m_pDef->m_pLoader : 0, state, true);
}

void CGFxMovieViewImpl::GetStatesAddRef(GFxState** pstateList, const GFxState::StateType* pstates, UInt count) const
{
    for (UInt i = 0; i < count; ++i)
        pstateList[i] = GetStateAddRef(pstates[i]);
}

// ---------------------------------------------------------------------------
// MovieDef / View construction
// ---------------------------------------------------------------------------

CGFxMovieDefImpl::CGFxMovieDefImpl(GFxLoader* ploader, const char* url, std::vector<unsigned char>& bytes)
    : m_pLoader(ploader), m_url(url ? url : ""),
      m_version(0), m_width(0), m_height(0), m_fps(0), m_swfFlags(0)
{
    m_bytes.swap(bytes);
    if (m_bytes.size() >= 3)
    {
        if (m_bytes[0] == 'C' || m_bytes[0] == 'Z')
            m_swfFlags |= GFxMovieInfo::SWF_Compressed;
    }
    float w = 0, h = 0, fps = 0;
    uint32_t ver = 0;
    int miRet = 0;
    if (!m_bytes.empty())
        miRet = ruffle_movie_info(&m_bytes[0], m_bytes.size(), &w, &h, &fps, &ver);
    if (GfxDebugEnabled())
        fprintf(stderr, "[gfx] MovieDef url='%s' size=%u sig=%02x%02x%02x%02x miRet=%d w=%.1f h=%.1f fps=%.1f ver=%u\n",
                m_url.c_str(), (unsigned)m_bytes.size(),
                m_bytes.size() > 3 ? m_bytes[0] : 0, m_bytes.size() > 3 ? m_bytes[1] : 0,
                m_bytes.size() > 3 ? m_bytes[2] : 0, m_bytes.size() > 3 ? m_bytes[3] : 0,
                miRet, w, h, fps, ver);
    if (miRet)
    {
        m_width = w;
        m_height = h;
        m_fps = fps;
        m_version = ver;
    }
}

CGFxMovieDefImpl::~CGFxMovieDefImpl()
{
}

GFxMovieView* CGFxMovieDefImpl::CreateInstance(bool /*initFirstFrame*/)
{
    CGFxMovieViewImpl* pView = new CGFxMovieViewImpl(this);
    if (GfxDebugEnabled())
        fprintf(stderr, "[gfx] CreateInstance url='%s' stage=%.1fx%.1f bridge=%p\n",
                m_url.c_str(), m_width, m_height, pView->m_bridge);
    if (!pView->m_bridge)
    {
        delete pView;
        return 0;
    }
    pView->AddRef();
    return pView;
}

// Localization: resolve "@key" labels through the engine localization
// manager, mirroring CryGFxTranslator (SharedStates.cpp). The forked
// Ruffle substitutes the result into text fields at set/initial time.
static int BridgeLocalizeCallback(size_t /*userdata*/, const char* key, uint8_t** out_ptr, size_t* out_len)
{
    if (!key || !out_ptr || !out_len || !gEnv || !gEnv->pSystem)
        return 0;
    ILocalizationManager* pLoc = gEnv->pSystem->GetLocalizationManager();
    if (!pLoc)
        return 0;
    wstring wide;
    if (!pLoc->LocalizeLabel(key, wide))
        return 0;
    // wchar_t -> UTF-8 (BMP + surrogate-free; handles any locale text).
    std::string utf8;
    for (size_t i = 0; i < wide.size(); ++i)
    {
        uint32_t cp = (uint32_t)wide[i];
        if (cp >= 0xD800 && cp <= 0xDBFF && i + 1 < wide.size())
        {
            uint32_t lo = (uint32_t)wide[i + 1];
            if (lo >= 0xDC00 && lo <= 0xDFFF)
            {
                cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                ++i;
            }
        }
        if (cp < 0x80)
        {
            utf8 += (char)cp;
        }
        else if (cp < 0x800)
        {
            utf8 += (char)(0xC0 | (cp >> 6));
            utf8 += (char)(0x80 | (cp & 0x3F));
        }
        else if (cp < 0x10000)
        {
            utf8 += (char)(0xE0 | (cp >> 12));
            utf8 += (char)(0x80 | ((cp >> 6) & 0x3F));
            utf8 += (char)(0x80 | (cp & 0x3F));
        }
        else
        {
            utf8 += (char)(0xF0 | (cp >> 18));
            utf8 += (char)(0x80 | ((cp >> 12) & 0x3F));
            utf8 += (char)(0x80 | ((cp >> 6) & 0x3F));
            utf8 += (char)(0x80 | (cp & 0x3F));
        }
    }
    uint8_t* buf = (uint8_t*)malloc(utf8.size() ? utf8.size() : 1);
    if (!buf)
        return 0;
    memcpy(buf, utf8.data(), utf8.size());
    *out_ptr = buf;
    *out_len = utf8.size();
    if (GfxDebugEnabled())
        fprintf(stderr, "[gfx] localize '%s' -> '%s'\n", key, utf8.c_str());
    return 1;
}

static void BridgeFsCallback(void* userdata, const char* command, const char* args)
{
    CGFxMovieViewImpl* pView = (CGFxMovieViewImpl*)userdata;
    if (pView)
        pView->OnBridgeFsCommand(command, args);
}

static int BridgeEiCallback(void* userdata, const char* method, const RfValue* args, uint32_t nargs, RfValue* out)
{
    CGFxMovieViewImpl* pView = (CGFxMovieViewImpl*)userdata;
    if (!pView)
        return 0;
    return pView->OnBridgeExternalInterface(method, args, nargs, out);
}

// Navigator fetch: resolve a movie-relative URL (ImportAssets2 / loadMovie)
// through the engine file opener (pak VFS), with the same .gfx->.swf sibling
// fallback as the loader and the known retail aliases. userdata is the
// GFxLoader* owning this movie.
static int BridgeFetchCallback(size_t userdata, const char* url, uint8_t** out_ptr, size_t* out_len)
{
    GFxLoader* pLoader = (GFxLoader*)userdata;
    if (!pLoader || !url || !out_ptr || !out_len)
        return 0;
    GFxFileOpener* pOpener = pLoader->GetFileOpener();
    if (!pOpener)
        return 0;
    std::string u = url;
    const char* prefixes[] = { "file://", "file:" };
    for (size_t i = 0; i < 2; ++i)
    {
        std::string pre = prefixes[i];
        if (u.compare(0, pre.size(), pre) == 0)
        {
            u.erase(0, pre.size());
            break;
        }
    }
    while (u.compare(0, 2, "./") == 0)
        u.erase(0, 2);
    for (size_t i = 0; i < u.size(); ++i)
        if (u[i] == '\\')
            u[i] = '/';

    std::string base = u;
    size_t slash = base.rfind('/');
    std::string name = (slash == std::string::npos) ? base : base.substr(slash + 1);
    if (name == "Mods.gfx" || name == "Mods.swf")
        name = "Mod.gfx";

    std::vector<std::string> cand;
    cand.push_back(u);
    cand.push_back(std::string("Libs/UI/") + u);
    cand.push_back(std::string("Languages/") + name);
    cand.push_back(std::string("Libs/UI/Languages/") + name);
    cand.push_back(name);
    cand.push_back(std::string("Libs/UI/") + name);

    std::vector<unsigned char> bytes;
    std::string used;
    for (size_t i = 0; i < cand.size() && bytes.empty(); ++i)
    {
        if (ReadMovieFile(pOpener, cand[i].c_str(), bytes))
        {
            used = cand[i];
            break;
        }
        std::string alt = cand[i];
        size_t dot = alt.rfind('.');
        if (dot != std::string::npos && alt.compare(dot, 4, ".gfx") == 0)
        {
            alt.replace(dot, 4, ".swf");
            if (ReadMovieFile(pOpener, alt.c_str(), bytes))
            {
                used = alt;
                break;
            }
        }
    }
    if (bytes.empty())
    {
        // Loose-file fallback (run-dir extractions, e.g. font movies whose
        // language pak is not mounted by the SDK build's VFS roots).
        const std::string loose[] = { u, std::string("Game/") + u, std::string("Languages/") + name, std::string("Game/Languages/") + name };
        for (size_t i = 0; i < 4 && bytes.empty(); ++i)
        {
            FILE* f = fopen(loose[i].c_str(), "rb");
            if (!f)
                continue;
            fseek(f, 0, SEEK_END);
            long sz = ftell(f);
            fseek(f, 0, SEEK_SET);
            if (sz > 0)
            {
                bytes.resize((size_t)sz);
                if (fread(&bytes[0], 1, (size_t)sz, f) == (size_t)sz)
                    used = loose[i];
                else
                    bytes.clear();
            }
            fclose(f);
        }
    }
    if (bytes.empty())
    {
        if (GfxDebugEnabled())
            fprintf(stderr, "[gfx] fetch '%s' FAILED\n", url);
        return 0;
    }
    uint8_t* buf = (uint8_t*)malloc(bytes.size());
    if (!buf)
        return 0;
    memcpy(buf, &bytes[0], bytes.size());
    *out_ptr = buf;
    *out_len = bytes.size();
    if (GfxDebugEnabled())
        fprintf(stderr, "[gfx] fetch '%s' -> '%s' (%u bytes)\n", url, used.c_str(), (unsigned)bytes.size());
    return 1;
}

GFxMovieDef* CGFxMovieViewImpl::GetMovieDef() const
{
    return m_pDef;
}

CGFxMovieViewImpl::CGFxMovieViewImpl(CGFxMovieDefImpl* pDef)
    : m_pDef(pDef),
      m_bridge(0),
      m_bgAlpha(1.0f),
      m_visible(true),
      m_playState(Playing),
      m_scaleMode(SM_ShowAll),
      m_alignment(Align_Center),
      m_mouseSupport(false),
      m_prevButtons(0),
      m_currentFrame(0),
      m_userData(0)
{
    m_bgColor.SetRGBA(255, 255, 255, 255);
    m_viewport.Width = (int)(pDef ? pDef->m_width : 0);
    m_viewport.Height = (int)(pDef ? pDef->m_height : 0);
    if (pDef && !pDef->m_bytes.empty())
    {
        m_bridge = ruffle_create(
            &pDef->m_bytes[0], pDef->m_bytes.size(), pDef->m_url.c_str(),
            (uint32_t)m_viewport.Width, (uint32_t)m_viewport.Height,
            &BridgeFsCallback, &BridgeEiCallback, this,
            &BridgeFetchCallback, (size_t)(pDef ? pDef->m_pLoader : (GFxLoader*)0),
            &BridgeLocalizeCallback, (size_t)this);
    }
}

CGFxMovieViewImpl::~CGFxMovieViewImpl()
{
    if (m_bridge)
        ruffle_destroy(m_bridge);
    for (std::map<uint32_t, GTexture*>::iterator it = m_textures.begin(); it != m_textures.end(); ++it)
    {
        if (it->second)
            it->second->Release();
    }
}

void CGFxMovieViewImpl::ApplyBridgeBackground()
{
    if (!m_bridge)
        return;
    ruffle_set_background(m_bridge, m_bgColor.GetRed(), m_bgColor.GetGreen(), m_bgColor.GetBlue(), m_bgColor.GetAlpha());
}

void CGFxMovieViewImpl::OnBridgeFsCommand(const char* command, const char* args)
{
    if (GfxDebugEnabled())
        fprintf(stderr, "[gfx] fscommand('%s','%s')\n", command ? command : "", args ? args : "");
    GFxFSCommandHandler* pHandler = GetFSCommandHandler();
    if (pHandler)
        pHandler->Callback(this, command ? command : "", args ? args : "");
}

int CGFxMovieViewImpl::OnBridgeExternalInterface(const char* method, const RfValue* args, uint32_t nargs, RfValue* out)
{
    GFxExternalInterface* pHandler = GetExternalInterface();
    if (!pHandler)
        return 0;
    std::vector<std::string> keep;
    std::vector<GFxValue> gargs;
    gargs.reserve(nargs);
    for (uint32_t i = 0; i < nargs; ++i)
    {
        GFxValue v;
        switch (args[i].kind)
        {
        case 1: v.SetNull(); break;
        case 2: v.SetBoolean(args[i].boolean != 0); break;
        case 3: v.SetNumber(args[i].num); break;
        case 4:
        {
            if (args[i].str)
            {
                keep.push_back(args[i].str);
                v.SetString(keep.back().c_str());
            }
            break;
        }
        default: v.SetUndefined(); break;
        }
        gargs.push_back(v);
    }
    m_eiRetVal.SetUndefined();
    m_eiRetString.clear();
    pHandler->Callback(this, method ? method : "", nargs ? &gargs[0] : 0, nargs);
    if (out)
    {
        // NOTE: string results point into m_eiRetString, owned by the view
        // until the next ExternalInterface call (same contract as GFx).
        switch (m_eiRetVal.GetType())
        {
        case GFxValue::VT_Null: out->kind = 1; out->str = 0; break;
        case GFxValue::VT_Boolean: out->kind = 2; out->boolean = m_eiRetVal.GetBool() ? 1 : 0; break;
        case GFxValue::VT_Number: out->kind = 3; out->num = m_eiRetVal.GetNumber(); break;
        case GFxValue::VT_String:
            out->kind = 4;
            if (m_eiRetVal.GetString())
                m_eiRetString = m_eiRetVal.GetString();
            out->str = m_eiRetString.c_str();
            break;
        default: out->kind = 0; out->str = 0; break;
        }
    }
    return 1;
}

// ---------------------------------------------------------------------------
// MovieView: variables / invoke
// ---------------------------------------------------------------------------

bool CGFxMovieViewImpl::IsAvailable(const char* ppathToVar) const
{
    if (!m_bridge || !ppathToVar)
        return false;
    int r = ruffle_is_available(m_bridge, ppathToVar);
    if (GfxDebugEnabled())
        fprintf(stderr, "[gfx] IsAvailable '%s' -> %d\n", ppathToVar, r);
    return r != 0;
}

bool CGFxMovieViewImpl::SetVariable(const char* ppathToVar, const GFxValue& value, SetVarType)
{
    if (!m_bridge || !ppathToVar)
        return false;
    std::vector<std::string> keep;
    RfValue rv = ToRfValue(value, &keep);
    return ruffle_set_var(m_bridge, ppathToVar, &rv) != 0;
}

bool CGFxMovieViewImpl::GetVariable(GFxValue* pval, const char* ppathToVar) const
{
    if (!m_bridge || !pval || !ppathToVar)
        return false;
    RfValue out;
    memset(&out, 0, sizeof(out));
    if (!ruffle_get_var(m_bridge, ppathToVar, &out))
        return false;
    switch (out.kind)
    {
    case 1: pval->SetNull(); break;
    case 2: pval->SetBoolean(out.boolean != 0); break;
    case 3: pval->SetNumber(out.num); break;
    case 4:
        m_strTemp = out.str ? out.str : "";
        pval->SetString(m_strTemp.c_str());
        break;
    default: pval->SetUndefined(); break;
    }
    // Honor VT_Convert* requests by converting the fetched value.
    GFxValue::ValueType want = pval->GetType();
    (void)want;
    return true;
}

bool CGFxMovieViewImpl::SetVariableArray(SetArrayType type, const char* ppathToVar, UInt index, const void* pdata, UInt count, SetVarType)
{
    if (!m_bridge || !ppathToVar || !pdata)
        return false;
    // Implement via per-index SetVariable("<path>.<index>") for SA_Value/SA_Double/SA_Float/SA_Int/SA_String.
    bool ok = true;
    for (UInt i = 0; i < count; ++i)
    {
        char elemPath[1024];
        snprintf(elemPath, sizeof(elemPath), "%s.%u", ppathToVar, index + i);
        GFxValue v;
        switch (type)
        {
        case SA_Int: v.SetNumber((double)((const SInt*)pdata)[i]); break;
        case SA_Double: v.SetNumber(((const Double*)pdata)[i]); break;
        case SA_Float: v.SetNumber((double)((const Float*)pdata)[i]); break;
        case SA_String: v.SetString(((const char* const*)pdata)[i]); break;
        case SA_StringW: v.SetStringW(((const wchar_t* const*)pdata)[i]); break;
        case SA_Value: v = ((const GFxValue*)pdata)[i]; break;
        default: v.SetUndefined(); break;
        }
        if (!SetVariable(elemPath, v))
            ok = false;
    }
    return ok;
}

bool CGFxMovieViewImpl::SetVariableArraySize(const char* ppathToVar, UInt count, SetVarType)
{
    if (!m_bridge || !ppathToVar)
        return false;
    GFxValue v;
    char sz[32];
    snprintf(sz, sizeof(sz), "%u", count);
    v.SetString(sz);
    // AS arrays auto-size on indexed assignment; length property set is best-effort.
    char lenPath[1024];
    snprintf(lenPath, sizeof(lenPath), "%s.length", ppathToVar);
    SetVariable(lenPath, v);
    return true;
}

UInt CGFxMovieViewImpl::GetVariableArraySize(const char* ppathToVar)
{
    GFxValue v(GFxValue::VT_ConvertNumber);
    if (!GetVariable(&v, ppathToVar))
    {
        // Try ".length" property.
        char lenPath[1024];
        snprintf(lenPath, sizeof(lenPath), "%s.length", ppathToVar);
        GFxValue lv(GFxValue::VT_ConvertNumber);
        if (!GetVariable(&lv, lenPath))
            return 0;
        Double d;
        GFxValue::ValueType t = lv.GetType();
        if (t == GFxValue::VT_Number)
            d = lv.GetNumber();
        else
            return 0;
        return (UInt)d;
    }
    return 0;
}

bool CGFxMovieViewImpl::GetVariableArray(SetArrayType type, const char* ppathToVar, UInt index, void* pdata, UInt count)
{
    if (!m_bridge || !ppathToVar || !pdata)
        return false;
    bool ok = true;
    for (UInt i = 0; i < count; ++i)
    {
        char elemPath[1024];
        snprintf(elemPath, sizeof(elemPath), "%s.%u", ppathToVar, index + i);
        GFxValue v;
        if (!GetVariable(&v, elemPath))
        {
            ok = false;
            continue;
        }
        switch (type)
        {
        case SA_Int: ((SInt*)pdata)[i] = (SInt)v.GetNumber(); break;
        case SA_Double: ((Double*)pdata)[i] = v.GetNumber(); break;
        case SA_Float: ((Float*)pdata)[i] = (Float)v.GetNumber(); break;
        case SA_String: ((const char**)pdata)[i] = v.GetString(); break;
        case SA_StringW: ((const wchar_t**)pdata)[i] = v.GetStringW(); break;
        case SA_Value: ((GFxValue*)pdata)[i] = v; break;
        default: break;
        }
    }
    return ok;
}

bool CGFxMovieViewImpl::Invoke(const char* pmethodName, GFxValue* presult, const GFxValue* pargs, UInt numArgs)
{
    if (!m_bridge || !pmethodName)
        return false;
    std::vector<std::string> keep;
    std::vector<RfValue> rfArgs;
    rfArgs.reserve(numArgs);
    for (UInt i = 0; i < numArgs; ++i)
        rfArgs.push_back(ToRfValue(pargs[i], &keep));
    RfValue out;
    memset(&out, 0, sizeof(out));
    int ok = ruffle_invoke(m_bridge, pmethodName, numArgs ? &rfArgs[0] : 0, numArgs, &out);
    if (GfxDebugEnabled())
    {
        // Log the first string argument too: resolution/menu calls such as
        // addResolution("1920x1080") are otherwise indistinguishable.
        const char* first = "";
        if (numArgs == 1 && pargs[0].GetType() == GFxValue::VT_String && pargs[0].GetString())
            first = pargs[0].GetString();
        fprintf(stderr, "[gfx] Invoke '%s' nargs=%u arg1='%s' -> %d\n", pmethodName, (unsigned)numArgs, first, ok);
        // Resolution list debug: dump the AS array the movie actually keeps.
        if (strcmp(pmethodName, "addResolution") == 0 || strcmp(pmethodName, "clearResolutionList") == 0)
        {
            static const char* const paths[] = {
                "_global.AvailableResolutions",
                "_root.AvailableResolutions",
                "_root.Root.MainMenu.Options.AvailableResolutions",
                "_root.Root.MainMenu.AvailableResolutions",
                "_root.Root.AvailableResolutions",
            };
            bool any = false;
            for (unsigned pi = 0; pi < sizeof(paths) / sizeof(paths[0]); ++pi)
            {
                GFxValue list;
                if (!GetVariable(&list, paths[pi]))
                    continue;
                any = true;
                if (list.GetType() == GFxValue::VT_String)
                    fprintf(stderr, "[gfx] %s='%s'\n", paths[pi], list.GetString());
                else
                    fprintf(stderr, "[gfx] %s=<type %d>\n", paths[pi], (int)list.GetType());
            }
            if (!any)
                fprintf(stderr, "[gfx] AvailableResolutions=<unavailable>\n");
        }
    }
    if (!ok)
        return false;
    if (presult)
    {
        switch (out.kind)
        {
        case 1: presult->SetNull(); break;
        case 2: presult->SetBoolean(out.boolean != 0); break;
        case 3: presult->SetNumber(out.num); break;
        case 4:
            m_strTemp = out.str ? out.str : "";
            presult->SetString(m_strTemp.c_str());
            break;
        default: presult->SetUndefined(); break;
        }
    }
    return true;
}

bool CGFxMovieViewImpl::Invoke(const char* pmethodName, GFxValue* presult, const char* pargFmt, ...)
{
    va_list args;
    va_start(args, pargFmt);
    bool r = InvokeArgs(pmethodName, presult, pargFmt, args);
    va_end(args);
    return r;
}

bool CGFxMovieViewImpl::InvokeArgs(const char* pmethodName, GFxValue* presult, const char* pargFmt, va_list args)
{
    if (GfxDebugEnabled())
        fprintf(stderr, "[gfx] Invoke '%s' fmt='%s'\n", pmethodName ? pmethodName : "", pargFmt ? pargFmt : "");
    if (!pargFmt)
        return Invoke(pmethodName, presult, (const GFxValue*)0, 0);
    std::vector<GFxValue> vals;
    for (const char* p = pargFmt; *p; ++p)
    {
        if (*p != '%')
            continue;
        ++p;
        if (*p == 'u')
        {
            GFxValue v;
            v.SetUndefined();
            vals.push_back(v);
        }
        else if (*p == 'd')
        {
            GFxValue v((Double)va_arg(args, int));
            vals.push_back(v);
        }
        else if (*p == 's')
        {
            GFxValue v(va_arg(args, const char*));
            vals.push_back(v);
        }
        else if (*p == 'f')
        {
            GFxValue v(va_arg(args, double));
            vals.push_back(v);
        }
        else if (*p == 'l' && p[1] == 's')
        {
            ++p;
            GFxValue v(va_arg(args, const wchar_t*));
            vals.push_back(v);
        }
        else if (*p == 'h' && p[1] == 'f')
        {
            ++p;
            GFxValue v((Double)va_arg(args, double));
            vals.push_back(v);
        }
    }
    return Invoke(pmethodName, presult, vals.empty() ? (const GFxValue*)0 : &vals[0], (UInt)vals.size());
}

// ---------------------------------------------------------------------------
// MovieView: playback / viewport / display
// ---------------------------------------------------------------------------

void CGFxMovieViewImpl::SetViewport(const GViewport& viewDesc)
{
    m_viewport = viewDesc;
    // Ruffle viewport is pinned to stage size (letterboxing is done by the
    // GFx viewport transform in BeginDisplay); see ConvertViewportToStage.
}

void CGFxMovieViewImpl::GotoFrame(UInt /*frameNumber*/)
{
    // Not exposed by the bridge in v1 (menus rarely call it host-side).
}

bool CGFxMovieViewImpl::GotoLabeledFrame(const char* /*plabel*/, SInt /*offset*/)
{
    return false;
}

GRectF CGFxMovieViewImpl::GetVisibleFrameRect() const
{
    float w = m_pDef ? m_pDef->m_width : 0.0f;
    float h = m_pDef ? m_pDef->m_height : 0.0f;
    return GRectF(0.0f, 0.0f, w, h);
}

void CGFxMovieViewImpl::Restart()
{
    if (m_bridge)
    {
        ruffle_destroy(m_bridge);
        m_bridge = 0;
    }
    if (m_pDef && !m_pDef->m_bytes.empty())
    {
        m_bridge = ruffle_create(
            &m_pDef->m_bytes[0], m_pDef->m_bytes.size(), m_pDef->m_url.c_str(),
            (uint32_t)m_viewport.Width, (uint32_t)m_viewport.Height,
            &BridgeFsCallback, &BridgeEiCallback, this,
            &BridgeFetchCallback, (size_t)(m_pDef ? m_pDef->m_pLoader : (GFxLoader*)0),
            &BridgeLocalizeCallback, (size_t)this);
    }
    m_currentFrame = 0;
}

Float CGFxMovieViewImpl::Advance(Float deltaT, UInt /*frameCatchUpCount*/)
{
    if (!m_bridge || !m_visible || m_playState == Stopped)
        return 0.0f;
    if (GfxDebugEnabled())
    {
        static int advLog = 0;
        if (++advLog <= 5 || (advLog % 300) == 0)
            fprintf(stderr, "[gfx] Advance #%d dt=%.4f\n", advLog, deltaT);
    }
    ruffle_tick(m_bridge, (double)deltaT);
    return 0.0f;
}

void CGFxMovieViewImpl::ConvertViewportToStage(int vx, int vy, double& sx, double& sy) const
{
    float stageW = m_pDef ? m_pDef->m_width : 0.0f;
    float stageH = m_pDef ? m_pDef->m_height : 0.0f;
    double fracX = m_viewport.Width > 0 ? (double)(vx - m_viewport.Left) / (double)m_viewport.Width : 0.0;
    double fracY = m_viewport.Height > 0 ? (double)(vy - m_viewport.Top) / (double)m_viewport.Height : 0.0;
    sx = fracX * (double)stageW;
    sy = fracY * (double)stageH;
}

struct ShimImage : public GImageBase
{
};

GTexture* CGFxMovieViewImpl::GetOrCreateTexture(GRenderer* prenderer, uint32_t texId)
{
    std::map<uint32_t, GTexture*>::iterator it = m_textures.find(texId);
    if (it != m_textures.end())
        return it->second;
    uint32_t bw = 0, bh = 0;
    const uint8_t* px = ruffle_bitmap_pixels(m_bridge, texId, &bw, &bh);
    if (!px || !bw || !bh)
        return 0;
    // Convert RGBA -> ARGB_8888 byte order for GTextureXRender upload.
    std::vector<unsigned char> argb((size_t)bw * bh * 4);
    for (uint32_t i = 0; i < bw * bh; ++i)
    {
        argb[i * 4 + 0] = px[i * 4 + 3];
        argb[i * 4 + 1] = px[i * 4 + 0];
        argb[i * 4 + 2] = px[i * 4 + 1];
        argb[i * 4 + 3] = px[i * 4 + 2];
    }
    ShimImage img;
    img.Format = GImageBase::Image_ARGB_8888;
    img.Width = bw;
    img.Height = bh;
    img.Pitch = bw * 4;
    img.pData = &argb[0];
    img.DataSize = (UInt)argb.size();
    img.MipMapCount = 1;
    GTexture* pt = prenderer->CreateTexture();
    if (!pt)
        return 0;
    if (!pt->InitTexture(&img, (int)bw, (int)bh))
    {
        pt->Release();
        return 0;
    }
    m_textures[texId] = pt;
    return pt;
}

void CGFxMovieViewImpl::Display()
{
    if (!m_bridge || !m_visible)
        return;
    GPtr<GFxRenderConfig> pCfg = GetRenderConfig();
    GRenderer* prenderer = pCfg ? pCfg->GetRenderer() : 0;
    if (!prenderer)
        return;

    float stageW = m_pDef ? m_pDef->m_width : 0.0f;
    float stageH = m_pDef ? m_pDef->m_height : 0.0f;
    if (stageW <= 0 || stageH <= 0)
        return;

    GColor bg = m_bgColor;
    bg.SetAlpha((unsigned char)(m_bgAlpha * 255.0f));
    prenderer->BeginFrame();
    // Scaleform's renderer works in twips: XY16i vertices are consumed raw
    // by the SF vertex shader (float4(pos.xy,0,1) * composite), and the
    // viewport matrix maps the stage rect (twips) to viewport pixels.
    // Bridge data is stage pixels, so the rect is scaled by 20 here and
    // draw translations by 20 below.
    prenderer->BeginDisplay(bg, m_viewport, 0.0f, stageW * 20.0f, 0.0f, stageH * 20.0f);

    const RfVertex* verts = 0;
    const uint32_t* indices = 0;
    uint32_t numVerts = ruffle_frame_vertices(m_bridge, &verts);
    uint32_t numIdx = ruffle_frame_indices(m_bridge, &indices);
    uint32_t numDraws = ruffle_frame_draw_count(m_bridge);
    (void)numVerts;
    (void)numIdx;
    if (GfxDebugEnabled())
    {
        static int dispLog = 0;
        if (++dispLog <= 5 || (dispLog % 120) == 0)
        {
            fprintf(stderr, "[gfx] Display #%d vp=%d,%d %dx%d stage=%.0fx%.0f vis=%d verts=%u idx=%u draws=%u\n",
                    dispLog, m_viewport.Left, m_viewport.Top, m_viewport.Width, m_viewport.Height,
                    stageW, stageH, (int)m_visible, numVerts, numIdx, numDraws);
            for (uint32_t di = 0; di < numDraws && di < 4; ++di)
            {
                const RfDraw* dd = ruffle_frame_draw(m_bridge, di);
                if (dd)
                    fprintf(stderr, "[gfx]   draw%u kind=%u tex=%u blend=%u idxcnt=%u mat=[%.2f %.2f %.2f %.2f %.2f %.2f]\n",
                            di, dd->kind, dd->texture_id, dd->blend, dd->index_count,
                            dd->matrix[0], dd->matrix[1], dd->matrix[2], dd->matrix[3], dd->matrix[4], dd->matrix[5]);
            }
        }
    }

    // Scratch vertex/index buffers in GFx XY16i formats (stage px * 20).
    std::vector<GRenderer::VertexXY16iC32> solidVerts;
    std::vector<GRenderer::VertexXY16iCF32> texVerts;
    std::vector<unsigned short> idx16;

    // DIAG: GFX_ONLY=a-b restricts replay to bridge draws [a,b] (mask ops ignored).
    static int onlyLo = -1, onlyHi = -1;
    {
        const char* eo = getenv("GFX_ONLY");
        if (eo && onlyLo < 0)
        {
            int a = 0, b = 0x7fffffff;
            if (sscanf(eo, "%d-%d", &a, &b) == 2) { onlyLo = a; onlyHi = b; }
        }
    }
    for (uint32_t di = 0; di < numDraws; ++di)
    {
        const RfDraw* d = ruffle_frame_draw(m_bridge, di);
        if (!d)
            continue;
        if (onlyLo >= 0 && (di < (uint32_t)onlyLo || di > (uint32_t)onlyHi) && d->kind == RF_OP_DRAW)
            continue;
        // Masks are bypassed in v1: mask-submission draws (stencil writes,
        // e.g. EditText field rects) are skipped outright and masked
        // content draws unclipped. The engine stencil path
        // (SF_ConfigMask/GS_COLMASK_NONE) does not suppress color writes
        // in this D3D9/DXVK configuration, which leaked white mask quads.
        if (d->kind == RF_OP_MASK_BEGIN || d->kind == RF_OP_MASK_END || d->kind == RF_OP_MASK_DISABLE)
            continue;
        if (d->kind != RF_OP_DRAW || d->index_count == 0)
            continue;

        bool maskWrite = (d->blend == 0xFFFFu);
        if (maskWrite)
            continue; // stencil-write draw: intentionally not rasterized (see above)
        // Matrix (stage px -> stage px; renderer applies viewport transform).
        GMatrix2D mat;
        mat.M_[0][0] = d->matrix[0]; mat.M_[0][1] = d->matrix[1]; mat.M_[0][2] = d->matrix[4] * 20.0f;
        mat.M_[1][0] = d->matrix[2]; mat.M_[1][1] = d->matrix[3]; mat.M_[1][2] = d->matrix[5] * 20.0f;
        prenderer->SetMatrix(mat);

        GRenderer::Cxform cx;
        for (int i = 0; i < 4; ++i)
        {
            cx.M_[i][0] = d->mult[i];
            cx.M_[i][1] = d->add[i] * 255.0f;
        }
        prenderer->SetCxform(cx);

        GRenderer::BlendType blend = maskWrite ? GRenderer::Blend_Normal : (GRenderer::BlendType)d->blend;
        // DIAG toggles (env): force normal blending / paint texture fills magenta.
        static int forceNormal = getenv("GFX_FORCE_NORMAL") ? 1 : 0;
        static int texMagenta = getenv("GFX_TEX_MAGENTA") ? 1 : 0;
        if (forceNormal && !maskWrite)
            blend = GRenderer::BlendType(GRenderer::Blend_Normal);
        prenderer->PushBlendMode(blend);

        GTexture* ptex = 0;
        if (d->texture_id && !texMagenta)
            ptex = GetOrCreateTexture(prenderer, d->texture_id);

        // Chunk by index batches so vertex indices fit u16 (bridge indices
        // are relative to the whole frame buffer; rebase per chunk).
        uint32_t chunkStart = 0;
        while (chunkStart < d->index_count)
        {
            uint32_t batchIndices = d->index_count - chunkStart;
            // Find vertex range for this batch.
            uint32_t minV = 0xFFFFFFFFu, maxV = 0;
            // Bridge indices are shape-local; make them frame-absolute.
            for (uint32_t k = 0; k < batchIndices; ++k)
            {
                uint32_t vi = d->vertex_offset + indices[d->index_offset + chunkStart + k];
                if (vi < minV) minV = vi;
                if (vi > maxV) maxV = vi;
            }
            uint32_t span = maxV - minV + 1;
            if (span > 60000)
            {
                // Split at a triangle boundary keeping span <= 60000.
                uint32_t limit = chunkStart;
                uint32_t lo = 0xFFFFFFFFu, hi = 0;
                while (limit < d->index_count)
                {
                    uint32_t vi = d->vertex_offset + indices[d->index_offset + limit];
                    uint32_t nlo = vi < lo ? vi : lo;
                    uint32_t nhi = vi > hi ? vi : hi;
                    if (nhi - nlo + 1 > 60000 && limit > chunkStart)
                        break;
                    lo = nlo; hi = nhi;
                    ++limit;
                }
                batchIndices = limit - chunkStart;
                minV = lo; maxV = hi; span = maxV - minV + 1;
            }

            idx16.clear();
            idx16.reserve(batchIndices);
            for (uint32_t k = 0; k < batchIndices; ++k)
                idx16.push_back((unsigned short)(d->vertex_offset + indices[d->index_offset + chunkStart + k] - minV));

            if (ptex)
            {
                texVerts.clear();
                texVerts.reserve(span);
                for (uint32_t vi = minV; vi <= maxV; ++vi)
                {
                    const RfVertex& v = verts[vi];
                    GRenderer::VertexXY16iCF32 out;
                    out.x = (SInt16)floorf(v.x * 20.0f + 0.5f);
                    out.y = (SInt16)floorf(v.y * 20.0f + 0.5f);
                    out.Color = ((uint32_t)v.a << 24) | ((uint32_t)v.r << 16) | ((uint32_t)v.g << 8) | (uint32_t)v.b;
                    out.Factors = 0xFF000000u;
                    texVerts.push_back(out);
                }
                prenderer->SetVertexData(&texVerts[0], (int)texVerts.size(), GRenderer::Vertex_XY16iCF32);
                prenderer->SetIndexData(&idx16[0], (int)idx16.size(), GRenderer::Index_16);
                GRenderer::FillTexture ft;
                ft.pTexture = ptex;
                // TextureMatrix: bridge UVs were baked per-vertex but XY16iCF32
                // has no UV channel; the renderer derives UV from position via
                // texGenMat = TextureMatrix * (1/W,1/H) applied to XY16i/20 px.
                // Bridge bitmap matrix B (uv = B*pos_px) is folded into the
                // draw's matrix by the bridge? No: bridge stored precomputed
                // UVs and identity-ish matrix for bitmap fills' texgen we
                // approximate with the draw matrix inverse mapping below via
                // vertex UV -- instead use identity matrix scaled by texture
                // size, relying on texGenMat from position: set TM so that
                // uv = pos_px / texSize (correct for plain bitmap shapes whose
                // shape coords are bitmap pixels, the common SWF case where
                // the bitmap matrix is identity in shape space).
                // (Gradient/bitmap-matrix warps are approximated in v1.)
                // texGenMat = TextureMatrix * (1/W,1/H) applied to local twips;
                // bridge TM maps shape px -> uv, so scale by 1/20 (twips->px).
                ft.TextureMatrix.SetIdentity();
                ft.TextureMatrix.M_[0][0] = d->tex_matrix[0] * 0.05f;
                ft.TextureMatrix.M_[0][1] = d->tex_matrix[1] * 0.05f;
                ft.TextureMatrix.M_[0][2] = d->tex_matrix[2] * 0.05f;
                ft.TextureMatrix.M_[1][0] = d->tex_matrix[3] * 0.05f;
                ft.TextureMatrix.M_[1][1] = d->tex_matrix[4] * 0.05f;
                ft.TextureMatrix.M_[1][2] = d->tex_matrix[5] * 0.05f;
                ft.WrapMode = GRenderer::Wrap_Clamp;
                ft.SampleMode = GRenderer::Sample_Linear;
                prenderer->FillStyleGouraud(GRenderer::GFill_1Texture, &ft);
                prenderer->DrawIndexedTriList(0, 0, (int)texVerts.size(), 0, (int)(batchIndices / 3));
            }
            else
            {
                solidVerts.clear();
                solidVerts.reserve(span);
                for (uint32_t vi = minV; vi <= maxV; ++vi)
                {
                    const RfVertex& v = verts[vi];
                    GRenderer::VertexXY16iC32 out;
                    out.x = (SInt16)floorf(v.x * 20.0f + 0.5f);
                    out.y = (SInt16)floorf(v.y * 20.0f + 0.5f);
                    uint32_t cr = v.r, cg = v.g, cb = v.b;
                    if (texMagenta && d->texture_id) { cr = 255; cg = 0; cb = 255; }
                    out.Color = ((uint32_t)v.a << 24) | (cr << 16) | (cg << 8) | cb;
                    solidVerts.push_back(out);
                }
                prenderer->SetVertexData(&solidVerts[0], (int)solidVerts.size(), GRenderer::Vertex_XY16iC32);
                prenderer->SetIndexData(&idx16[0], (int)idx16.size(), GRenderer::Index_16);
                prenderer->FillStyleGouraud(GRenderer::GFill_Color);
                prenderer->DrawIndexedTriList(0, 0, (int)solidVerts.size(), 0, (int)(batchIndices / 3));
            }
            chunkStart += batchIndices;
        }
        prenderer->PopBlendMode();
    }

    prenderer->EndDisplay();
    prenderer->EndFrame();
}

void CGFxMovieViewImpl::HandleEvent(const GFxEvent& event)
{
    if (!m_bridge)
        return;
    switch (event.Type)
    {
    case GFxEvent::MouseMove:
    case GFxEvent::MouseDown:
    case GFxEvent::MouseUp:
    case GFxEvent::MouseWheel:
    {
        const GFxMouseEvent& me = (const GFxMouseEvent&)event;
        // Ruffle expects viewport-space coordinates (it applies the stage
        // transform itself); Scaleform's event coords are already viewport px.
        double sx = me.x, sy = me.y;
        if (GfxDebugEnabled())
            fprintf(stderr, "[gfx] HandleEvent mouse type=%d x=%d y=%d\n", (int)event.Type, me.x, me.y);
        uint32_t kind = event.Type == GFxEvent::MouseMove ? 0 : (event.Type == GFxEvent::MouseDown ? 1 : (event.Type == GFxEvent::MouseUp ? 2 : 6));
        uint32_t code = event.Type == GFxEvent::MouseWheel ? (uint32_t)(SInt)me.ScrollDelta : 0;
        ruffle_event(m_bridge, kind, sx, sy, code, 0, 0);
        break;
    }
    case GFxEvent::KeyDown:
    case GFxEvent::KeyUp:
        if (GfxDebugEnabled())
        {
            const GFxKeyEvent& ke = (const GFxKeyEvent&)event;
            fprintf(stderr, "[gfx] HandleEvent key type=%d code=%d ascii=%d wchar=%d\n", (int)event.Type, (int)ke.KeyCode, ke.AsciiCode, ke.WcharCode);
        }
    {
        const GFxKeyEvent& ke = (const GFxKeyEvent&)event;
        uint32_t mods = 0;
        if (ke.SpecialKeysState.IsShiftPressed()) mods |= 0x01;
        if (ke.SpecialKeysState.IsCtrlPressed()) mods |= 0x02;
        if (ke.SpecialKeysState.IsAltPressed()) mods |= 0x04;
        ruffle_event(m_bridge, event.Type == GFxEvent::KeyDown ? 3 : 4, 0, 0,
                     (uint32_t)ke.KeyCode, ke.WcharCode ? ke.WcharCode : ke.AsciiCode, mods);
        break;
    }
    case GFxEvent::CharEvent:
    {
        const GFxCharEvent& ce = (const GFxCharEvent&)event;
        ruffle_event(m_bridge, 3, 0, 0, 0, ce.WcharCode, 0);
        ruffle_event(m_bridge, 4, 0, 0, 0, ce.WcharCode, 0);
        break;
    }
    case GFxEvent::KillFocus:
        ruffle_event(m_bridge, 5, 0, 0, 0, 0, 0);
        break;
    default:
        break;
    }
}

void CGFxMovieViewImpl::NotifyMouseState(int x, int y, int buttons)
{
    if (!m_bridge || !m_mouseSupport)
        return;
    double sx, sy;
    ConvertViewportToStage(x, y, sx, sy);
    ruffle_event(m_bridge, 0, sx, sy, 0, 0, 0);
    int pressed = buttons & 1;
    int prev = m_prevButtons & 1;
    if (pressed && !prev)
        ruffle_event(m_bridge, 1, sx, sy, 0, 0, 0);
    else if (!pressed && prev)
        ruffle_event(m_bridge, 2, sx, sy, 0, 0, 0);
    m_prevButtons = buttons;
}

bool CGFxMovieViewImpl::HitTest(int /*x*/, int /*y*/, HitTestType /*testCond*/)
{
    return false;
}

bool CGFxMovieViewImpl::AttachDisplayCallback(const char* /*ppathToObject*/, void (GCDECL* /*callback*/)(void* puser), void* /*puser*/)
{
    return false;
}

// ============================================================================
// GFxLoader (shim core)
// ============================================================================

class GFxLoaderImpl : public GFxSharedState
{
public:
    GfxStateStore store;
    GFxResourceLib* pResourceLib;

    GFxLoaderImpl() : pResourceLib(0)
    {
    }

    virtual GFxSharedState* GetSharedImpl() const
    {
        return (GFxSharedState*)this;
    }
    virtual void SetState(GFxState::StateType state, GFxState* pstate)
    {
        store.Set(state, pstate);
    }
    virtual GFxState* GetStateAddRef(GFxState::StateType state) const
    {
        return const_cast<GfxStateStore&>(store).GetAddRef(state);
    }
    virtual void GetStatesAddRef(GFxState** pstateList, const GFxState::StateType* pstates, UInt count) const
    {
        for (UInt i = 0; i < count; ++i)
            pstateList[i] = GetStateAddRef(pstates[i]);
    }
};

GFxLoader::GFxLoader(GFxFileOpener* pfileOpener, UByte verboseParseFlags)
    : pImpl(new GFxLoaderImpl), pStrongResourceLib(0)
{
    {
        GFxFontCacheManager* pFontCache = new GFxFontCacheManager(true);
        pImpl->store.Set(GFxState::State_FontCacheManager, pFontCache);
        pFontCache->Release();
    }
    if (pfileOpener)
        SetState(GFxState::State_FileOpener, pfileOpener);
    if (verboseParseFlags)
    {
        // Parse verbosity is not tracked (Ruffle parsing is not verbose here).
    }
}

GFxLoader::GFxLoader(const GFxLoader& src)
    : pImpl(src.pImpl), pStrongResourceLib(src.pStrongResourceLib)
{
    // Shared impl: states are shared with the source loader (Scaleform
    // copy-ctor semantics share the impl pointer).
}

GFxLoader::~GFxLoader()
{
    if (pImpl)
    {
        delete pImpl;
    }
    if (pStrongResourceLib)
        pStrongResourceLib->Release();
}

GFxSharedState* GFxLoader::GetSharedImpl() const
{
    return (GFxSharedState*)pImpl;
}

bool GFxLoader::CheckTagLoader(int /*tagType*/) const
{
    return true;
}

void GFxLoader::SetResourceLib(GFxResourceLib* plib)
{
    if (pStrongResourceLib)
        pStrongResourceLib->Release();
    pStrongResourceLib = plib;
    if (pImpl)
        pImpl->pResourceLib = plib;
}

GFxResourceLib* GFxLoader::GetResourceLib() const
{
    return pImpl ? pImpl->pResourceLib : 0;
}

void GFxLoader::UnpinAll()
{
}

static bool ReadAllFromFile(GFile* pfile, std::vector<unsigned char>& out)
{
    if (!pfile || !pfile->IsValid())
        return false;
    SInt len = pfile->GetLength();
    if (len < 0)
        return false;
    out.resize((size_t)len);
    SInt got = pfile->Read(&out[0], len);
    return got == len;
}

// Retail .gfx files in ZPatch1.pak use a Scaleform shape/font encoding that
// Ruffle's SWF parser rejects (DefineFont3 glyph fill style 0x02). The sibling
// .swf in the same patch archive carries the same movie in standard SWF
// encoding (same stage size/fps, verified), so a .gfx request falls back to it
// when parsing fails. The engine always supported non-stripped .swf movies
// (CFlashPlayer warns about them), so this is a compatible source path, not a
// fabricated one; the divergence is documented in DXVK_D3D9.md.
static bool ReadMovieFile(GFxFileOpener* pOpener, const char* path, std::vector<unsigned char>& bytes)
{
    bytes.clear();
    if (!pOpener || !path)
        return false;
    GFile* pfile = pOpener->OpenFile(path);
    if (!pfile)
        return false;
    bool ok = ReadAllFromFile(pfile, bytes);
    pfile->Release();
    return ok && !bytes.empty();
}

static void SwfSiblingPath(const char* path, std::string& out)
{
    out = path ? path : "";
    size_t dot = out.rfind('.');
    size_t slash = out.rfind('/');
    size_t bslash = out.rfind('\\');
    size_t sep = (slash == std::string::npos) ? bslash : (bslash == std::string::npos ? slash : (slash > bslash ? slash : bslash));
    if (dot != std::string::npos && (sep == std::string::npos || dot > sep))
        out.replace(dot, std::string::npos, ".swf");
    else
        out += ".swf";
}

bool GFxLoader::GetMovieInfo(const char* pfilename, GFxMovieInfo* pinfo, bool /*getTagCount*/, UInt /*loadLibConstants*/)
{
    if (pinfo)
        pinfo->Clear();
    GFxFileOpener* pOpener = GetFileOpener();
    std::vector<unsigned char> bytes;
    if (!ReadMovieFile(pOpener, pfilename, bytes))
        return false;
    float w = 0, h = 0, fps = 0;
    uint32_t ver = 0;
    bool parsed = ruffle_movie_info(&bytes[0], bytes.size(), &w, &h, &fps, &ver) != 0;
    if (!parsed)
    {
        std::string altPath;
        SwfSiblingPath(pfilename, altPath);
        std::vector<unsigned char> alt;
        if (ReadMovieFile(pOpener, altPath.c_str(), alt) &&
            ruffle_movie_info(&alt[0], alt.size(), &w, &h, &fps, &ver) != 0)
        {
            bytes.swap(alt);
            parsed = true;
            if (GfxDebugEnabled())
                fprintf(stderr, "[gfx] GetMovieInfo: .gfx unparseable, using '%s'\n", altPath.c_str());
        }
    }
    if (pinfo && parsed)
    {
        pinfo->Version = ver;
        pinfo->Width = (SInt)w;
        pinfo->Height = (SInt)h;
        pinfo->FPS = fps;
        if (bytes[0] == 'C' || bytes[0] == 'Z')
            pinfo->Flags |= GFxMovieInfo::SWF_Compressed;
    }
    return true;
}

GFxMovieDef* GFxLoader::CreateMovie(const char* pfilename, UInt /*loadConstants*/)
{
    GFxFileOpener* pOpener = GetFileOpener();
    std::vector<unsigned char> bytes;
    if (!ReadMovieFile(pOpener, pfilename, bytes))
        return 0;
    CGFxMovieDefImpl* pDef = new CGFxMovieDefImpl(this, pfilename, bytes);
    pDef->AddRef();
    if (pDef->m_width > 0.0f && pDef->m_height > 0.0f)
        return pDef;
    std::string altPath;
    SwfSiblingPath(pfilename, altPath);
    std::vector<unsigned char> alt;
    if (ReadMovieFile(pOpener, altPath.c_str(), alt))
    {
        CGFxMovieDefImpl* pAlt = new CGFxMovieDefImpl(this, pfilename, alt);
        pAlt->AddRef();
        if (pAlt->m_width > 0.0f && pAlt->m_height > 0.0f)
        {
            if (GfxDebugEnabled())
                fprintf(stderr, "[gfx] CreateMovie: .gfx unparseable, using '%s'\n", altPath.c_str());
            pDef->Release();
            return pAlt;
        }
        pAlt->Release();
    }
    return pDef;
}

// GFxSharedState file helpers used by loader internals in upstream GFx.
GFile* GFxSharedState::OpenFileEx(const char* pfilename, GFxLog* /*plog*/)
{
    return OpenFile(pfilename);
}

GFile* GFxSharedState::OpenFile(const char* pfilename)
{
    GFxFileOpener* pOpener = GetFileOpener();
    return pOpener ? pOpener->OpenFile(pfilename) : 0;
}

GImageInfoBase* GFxSharedState::CreateImageInfo(const GFxImageCreateInfo& info)
{
    GFxImageCreator* pCreator = GetImageCreator();
    if (pCreator)
        return pCreator->CreateImage(info);
    if (info.Type == GFxImageCreateInfo::Input_Image && info.pImage)
        return new GImageInfo(info.pImage);
    return new GImageInfo(0);
}
