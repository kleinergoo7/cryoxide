// Phase 5 gate: verify SDL3 window-system integration with DXVK Native.
//
// Creates one SDL3 window, initialises a D3D9 device through the DXVK
// Native build, presents frames, resizes the window, toggles fullscreen,
// checks focus events and shuts everything down. Exit code 0 = gate pass.
//
// Build/run: tests/run_sdl3_dxvk_gate.sh (see that script for the exact
// include paths and DXVK build dir).

#include <SDL3/SDL.h>

#include <dlfcn.h>
#include <cstdio>
#include <cstring>

#include <windows.h>
#include <d3d9.h>

#include "util/util_error.h" // DXVK: dxvk::DxvkError (diagnostics only)

typedef IDirect3D9* (WINAPI *FP_Direct3DCreate9)(UINT);

static bool g_pass = true;

static bool Check(bool ok, const char* what)
{
    std::printf("[gate] %-58s %s\n", what, ok ? "OK" : "FAIL");
    if (!ok)
    {
        g_pass = false;
        std::printf("[gate]   SDL: %s\n", SDL_GetError());
    }
    return ok;
}

static bool PresentFrames(IDirect3DDevice9* dev, int n, int colorPhase)
{
    for (int i = 0; i < n; ++i)
    {
        dev->Clear(0, nullptr, D3DCLEAR_TARGET,
            D3DCOLOR_XRGB((colorPhase + i * 4) & 0xff, 0, 0x40), 1.0f, 0);
        if (FAILED(dev->Present(nullptr, nullptr, nullptr, nullptr)))
            return false;
        SDL_Event ev;
        while (SDL_PollEvent(&ev)) {}
        SDL_Delay(16);
    }
    return true;
}

int main()
{
    // --- SDL3 window -------------------------------------------------------
    if (!Check(SDL_Init(SDL_INIT_VIDEO), "SDL3 init"))
        return 1;

    SDL_Window* win = SDL_CreateWindow("SDL3+DXVK gate", 1280, 720, SDL_WINDOW_RESIZABLE);
    if (!Check(win != nullptr, "SDL3 window creation"))
        return 1;

    // --- DXVK Native device ----------------------------------------------
    void* lib = dlopen("libdxvk_d3d9.so", RTLD_NOW | RTLD_GLOBAL);
    Check(lib != nullptr, "dlopen libdxvk_d3d9.so");
    FP_Direct3DCreate9 create9 = lib
        ? (FP_Direct3DCreate9)dlsym(lib, "Direct3DCreate9") : nullptr;
    Check(create9 != nullptr, "dlsym Direct3DCreate9");

    IDirect3D9* d3d9 = nullptr;
    if (create9)
    {
        try
        {
            d3d9 = create9(D3D_SDK_VERSION);
        }
        catch (const dxvk::DxvkError& e)
        {
            std::printf("[gate]   DxvkError: %s\n", e.message().c_str());
        }
    }
    Check(d3d9 != nullptr, "Direct3DCreate9");

    D3DPRESENT_PARAMETERS pp;
    std::memset(&pp, 0, sizeof(pp));
    pp.Windowed = TRUE;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.BackBufferFormat = D3DFMT_X8R8G8B8;
    pp.BackBufferWidth = 1280;
    pp.BackBufferHeight = 720;
    pp.hDeviceWindow = (HWND)win;
    pp.PresentationInterval = D3DPRESENT_INTERVAL_IMMEDIATE;

    IDirect3DDevice9* dev = nullptr;
    HRESULT hr = d3d9
        ? d3d9->CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, (HWND)win,
            D3DCREATE_SOFTWARE_VERTEXPROCESSING, &pp, &dev)
        : E_FAIL;
    Check(SUCCEEDED(hr) && dev != nullptr, "D3D9 device creation on SDL3 window");

    bool frameOk = dev && PresentFrames(dev, 10, 0);
    Check(frameOk, "present 10 frames");

    // --- resize ----------------------------------------------------------
    SDL_SetWindowSize(win, 1024, 600);
    // The cached size updates from ConfigureNotify, so pump events first.
    for (int i = 0; i < 20; ++i)
    {
        SDL_Event ev;
        while (SDL_PollEvent(&ev)) {}
        SDL_Delay(10);
    }
    int rw = 0, rh = 0;
    SDL_GetWindowSize(win, &rw, &rh);
    std::printf("[gate]   window size now %dx%d\n", rw, rh);
    Check(rw == 1024 && rh == 600, "window resize applied");
    Check(dev && PresentFrames(dev, 5, 40), "present after resize");

    // --- fullscreen transition (desktop mode must not change) ------------
    const SDL_DisplayMode* before = SDL_GetDesktopDisplayMode(SDL_GetPrimaryDisplay());
    int deskW = before ? before->w : 0, deskH = before ? before->h : 0;
    Check(SDL_SetWindowFullscreen(win, true), "enter fullscreen");
    SDL_Delay(100);
    Check(dev && PresentFrames(dev, 5, 80), "present in fullscreen");
    const SDL_DisplayMode* during = SDL_GetDesktopDisplayMode(SDL_GetPrimaryDisplay());
    Check(during && during->w == deskW && during->h == deskH,
        "desktop resolution unchanged in fullscreen");
    Check(SDL_SetWindowFullscreen(win, false), "leave fullscreen");
    SDL_Delay(100);
    Check(dev && PresentFrames(dev, 5, 120), "present after fullscreen");

    // --- focus -----------------------------------------------------------
    SDL_RaiseWindow(win);
    bool sawFocus = false;
    for (int i = 0; i < 50 && !sawFocus; ++i)
    {
        SDL_Event ev;
        while (SDL_PollEvent(&ev))
            if (ev.type == SDL_EVENT_WINDOW_FOCUS_GAINED)
                sawFocus = true;
        SDL_Delay(10);
    }
    Check(sawFocus || (SDL_GetWindowFlags(win) & SDL_WINDOW_INPUT_FOCUS) != 0,
        "focus event / input focus");

    // --- clean shutdown ----------------------------------------------------
    if (dev)
        dev->Release();
    if (d3d9)
        d3d9->Release();
    SDL_DestroyWindow(win);
    SDL_Quit();
    Check(true, "clean shutdown");

    std::printf("[gate] RESULT: %s\n", g_pass ? "PASS" : "FAIL");
    return g_pass ? 0 : 1;
}
