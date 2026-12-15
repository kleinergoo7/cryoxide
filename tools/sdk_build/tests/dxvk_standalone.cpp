// Phase A standalone verification: SDL2 window + DXVK-native Direct3D9.
// Creates a device through libdxvk_d3d9 (DXVK_WSI_DRIVER=sdl2), clears and
// presents frames, resizes (device Reset with new backbuffer), toggles
// fullscreen, and exits 0 only if every step succeeded. The HWND passed in
// D3DPRESENT_PARAMETERS is the SDL_Window* cast, matching DXVK's native WSI
// (include/native/wsi/native_sdl2.h: fromHwnd is a reinterpret_cast).
#include <cstdio>
#include <cstring>
#include <SDL.h>
#include <d3d9.h>

static bool failed(const char *what, HRESULT hr)
{
    printf("FAIL %s: hr=0x%08lx\n", what, (unsigned long)hr);
    return false;
}

int main(int argc, char **argv)
{
    (void)argc; (void)argv;
    if (SDL_Init(SDL_INIT_VIDEO) != 0)
    {
        printf("FAIL SDL_Init: %s\n", SDL_GetError());
        return 1;
    }
    SDL_Window *window = SDL_CreateWindow("DXVK standalone (Phase A)",
        SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED, 800, 600,
        SDL_WINDOW_RESIZABLE);
    if (!window)
    {
        printf("FAIL SDL_CreateWindow: %s\n", SDL_GetError());
        return 1;
    }
    HWND hwnd = reinterpret_cast<HWND>(window);

    IDirect3D9 *d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!d3d) { printf("FAIL Direct3DCreate9 returned null\n"); return 1; }
    printf("Direct3DCreate9 OK\n");

    D3DDISPLAYMODE mode;
    if (FAILED(d3d->GetAdapterDisplayMode(D3DADAPTER_DEFAULT, &mode)))
    {
        printf("FAIL GetAdapterDisplayMode\n");
        return 1;
    }
    printf("display: %ux%u fmt=%u refresh=%u\n", mode.Width, mode.Height,
           (unsigned)mode.Format, mode.RefreshRate);

    D3DPRESENT_PARAMETERS pp;
    memset(&pp, 0, sizeof(pp));
    pp.Windowed = TRUE;
    pp.hDeviceWindow = hwnd;
    pp.BackBufferWidth = 800;
    pp.BackBufferHeight = 600;
    pp.BackBufferFormat = mode.Format;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.PresentationInterval = D3DPRESENT_INTERVAL_IMMEDIATE;

    IDirect3DDevice9 *dev = nullptr;
    HRESULT hr = d3d->CreateDevice(D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, hwnd,
        D3DCREATE_HARDWARE_VERTEXPROCESSING | D3DCREATE_MULTITHREADED, &pp, &dev);
    if (FAILED(hr) || !dev) { failed("CreateDevice", hr); return 1; }
    printf("CreateDevice OK (HAL, HWVP)\n");

    const DWORD colors[] = { D3DCOLOR_XRGB(16, 32, 48), D3DCOLOR_XRGB(64, 16, 16), D3DCOLOR_XRGB(16, 64, 16) };
    int frames = 0;
    bool resized = false, fullscreened = false, restored = false;

    auto do_reset = [&](bool fs) -> bool {
        IDirect3DSwapChain9 *sc = nullptr;
        dev->GetSwapChain(0, &sc);
        D3DPRESENT_PARAMETERS np = pp;
        int w = 0, h = 0;
        SDL_GetWindowSize(window, &w, &h);
        np.BackBufferWidth = (UINT)w;
        np.BackBufferHeight = (UINT)h;
        np.Windowed = fs ? FALSE : TRUE;
        if (sc) sc->Release();
        for (int attempt = 0; attempt < 50; ++attempt)
        {
            hr = dev->Reset(&np);
            if (hr == D3D_OK) { pp = np; return true; }
            if (hr == D3DERR_DEVICELOST)
            {
                hr = dev->TestCooperativeLevel();
                if (hr == D3DERR_DEVICENOTRESET) continue;
                SDL_Delay(16);
                continue;
            }
            return failed(fs ? "Reset(fullscreen)" : "Reset(windowed)", hr);
        }
        printf("FAIL Reset: device lost persistently\n");
        return false;
    };

    bool ok = true;
    while (ok && frames < 600)
    {
        SDL_Event ev;
        while (SDL_PollEvent(&ev))
        {
            if (ev.type == SDL_QUIT) goto done;
            if (ev.type == SDL_KEYDOWN && (ev.key.keysym.sym == SDLK_ESCAPE || ev.key.keysym.sym == SDLK_q)) goto done;
        }
        hr = dev->Clear(0, nullptr, D3DCLEAR_TARGET, colors[(frames / 20) % 3], 1.0f, 0);
        if (FAILED(hr)) { failed("Clear", hr); ok = false; break; }
        hr = dev->Present(nullptr, nullptr, nullptr, nullptr);
        if (FAILED(hr)) { failed("Present", hr); ok = false; break; }
        ++frames;

        if (frames == 30 && !resized)
        {
            resized = true;
            SDL_SetWindowSize(window, 1024, 768);
            SDL_Delay(100);
            if (!do_reset(false)) { ok = false; break; }
            printf("Resize+Reset OK (%ux%u)\n", pp.BackBufferWidth, pp.BackBufferHeight);
        }
        else if (frames == 60 && !fullscreened)
        {
            fullscreened = true;
            SDL_SetWindowFullscreen(window, SDL_TRUE);
            SDL_Delay(100);
            if (!do_reset(true)) { ok = false; break; }
            printf("Fullscreen on + Reset OK\n");
        }
        else if (frames == 90 && !restored)
        {
            restored = true;
            SDL_SetWindowFullscreen(window, SDL_FALSE);
            SDL_Delay(100);
            if (!do_reset(false)) { ok = false; break; }
            printf("Fullscreen off + Reset OK\n");
        }
    }
done:
    printf("frames presented: %d (resized=%d fullscreen=%d restored=%d)\n",
           frames, (int)resized, (int)fullscreened, (int)restored);
    if (dev) dev->Release();
    if (d3d) d3d->Release();
    SDL_DestroyWindow(window);
    SDL_Quit();
    if (ok && frames >= 10 && resized && fullscreened && restored)
    {
        printf("DXVK_STANDALONE_PASS\n");
        return 0;
    }
    printf("DXVK_STANDALONE_FAIL\n");
    return 1;
}
