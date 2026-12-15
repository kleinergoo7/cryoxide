// Phase A ABI verification: Windows type sizes/offsets under each header set.
//   -DABI_MODE_WINE : Wine headers (what DXVK and the D3D9 renderer compile with)
//   -DABI_MODE_SDK  : SDK shim headers (winbase.h + platform.h, no d3d9.h)
// Both modes must report identical scalar type sizes; D3D struct sizes are
// reported by the Wine mode for the record. Any mismatch is an ABI blocker
// for mixing SDK objects with DXVK's D3D9 implementation.
#include <cstdio>
#include <cstddef>

#if defined(ABI_MODE_WINE)
#include <windows.h>
#include <d3d9.h>
#include <d3dx9math.h>
#define HAVE_D3D_STRUCTS 1
#elif defined(ABI_MODE_SDK)
#include "winbase.h"
#include <platform.h>
#define HAVE_D3D_STRUCTS 0
#else
#error "define ABI_MODE_WINE or ABI_MODE_SDK"
#endif

static void line(const char *name, size_t sz)
{
    printf("%-28s %zu\n", name, sz);
}

int main()
{
    line("DWORD", sizeof(DWORD));
    line("LONG", sizeof(LONG));
    line("ULONG", sizeof(ULONG));
    line("HRESULT", sizeof(HRESULT));
    line("BOOL", sizeof(BOOL));
    line("HANDLE", sizeof(HANDLE));
    line("DWORD_PTR", sizeof(DWORD_PTR));
    line("UINT_PTR", sizeof(UINT_PTR));
    line("INT_PTR", sizeof(INT_PTR));
    line("LONG_PTR", sizeof(LONG_PTR));
    line("void*", sizeof(void *));
#if HAVE_D3D_STRUCTS
    line("D3DMATRIX", sizeof(D3DMATRIX));
    line("D3DCAPS9", sizeof(D3DCAPS9));
    line("D3DPRESENT_PARAMETERS", sizeof(D3DPRESENT_PARAMETERS));
    line("off:hDeviceWindow", offsetof(D3DPRESENT_PARAMETERS, hDeviceWindow));
    line("off:BackBufferWidth", offsetof(D3DPRESENT_PARAMETERS, BackBufferWidth));
    line("off:Windowed", offsetof(D3DPRESENT_PARAMETERS, Windowed));
    line("D3DXMATRIX", sizeof(D3DXMATRIX));
    line("D3DXVECTOR3", sizeof(D3DXVECTOR3));
    line("D3DXQUATERNION", sizeof(D3DXQUATERNION));
#endif
    return 0;
}
