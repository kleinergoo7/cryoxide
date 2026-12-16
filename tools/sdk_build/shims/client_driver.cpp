// Linux client launcher driver: owns the SDL3 window and event-loop
// entry point. The engine's SDL input device (LinuxInput) is the sole
// SDL event poller during the game loop; this driver only creates the
// window, hands it to the game via startupParams.hWnd (and to the
// renderer/input via CryGetSDLWindow), and runs the game.
#include <SDL3/SDL.h>
#include <stdio.h>
#include <string.h>

extern char *g_dedicatedCmdLine; // defined in crymem.o (shared with engine libs)
int CryClientRunGame(const char *commandLine);

static SDL_Window *g_sdlWindow = 0;

extern "C" SDL_Window *CryGetSDLWindow()
{
    return g_sdlWindow;
}

// Display-mode list for the renderer's Video Mode menu (Phase 7.5
// follow-up). Fills up to maxModes unique modes of the primary display,
// capped at the desktop resolution, sorted ascending. Returns the count.
extern "C" int CryGetSDLDisplayModes(int *widths, int *heights, int maxModes,
                                    int *desktopW, int *desktopH)
{
    const SDL_DisplayMode *dm = SDL_GetDesktopDisplayMode(SDL_GetPrimaryDisplay());
    if (desktopW) *desktopW = dm ? dm->w : 0;
    if (desktopH) *desktopH = dm ? dm->h : 0;
    int n = 0;
    SDL_DisplayMode **modes = SDL_GetFullscreenDisplayModes(SDL_GetPrimaryDisplay(), &n);
    int count = 0;
    for (int i = 0; i < n && count < maxModes; ++i)
    {
        const int w = modes[i]->w, h = modes[i]->h;
        if (dm && (w > dm->w || h > dm->h))
            continue;
        bool dup = false;
        for (int j = 0; j < count; ++j)
            if (widths[j] == w && heights[j] == h) { dup = true; break; }
        if (dup)
            continue;
        widths[count] = w;
        heights[count] = h;
        ++count;
    }
    if (modes)
        SDL_free(modes);
    // insertion sort ascending by width, then height
    for (int i = 1; i < count; ++i)
        for (int j = i; j > 0 && (widths[j-1] > widths[j] ||
             (widths[j-1] == widths[j] && heights[j-1] > heights[j])); --j)
        {
            int tw = widths[j-1]; widths[j-1] = widths[j]; widths[j] = tw;
            int th = heights[j-1]; heights[j-1] = heights[j]; heights[j] = th;
        }
    return count;
}

// Desktop size for the renderer (Stage A: SDL3-direct instead of the
// Win32 GetSystemMetrics emulation).
extern "C" void CryGetSDLDesktopSize(int *w, int *h)
{
    const SDL_DisplayMode *dm = SDL_GetDesktopDisplayMode(SDL_GetPrimaryDisplay());
    if (w) *w = dm ? dm->w : 0;
    if (h) *h = dm ? dm->h : 0;
}

// Clipboard for the in-game console (Stage A: SDL3-direct instead of the
// Win32 OpenClipboard/GetClipboardData emulation).
extern "C" void CrySetSDLClipboardText(const char *text)
{
    SDL_SetClipboardText(text ? text : "");
}

extern "C" int CryGetSDLClipboardText(char *buf, int len)
{
    if (!buf || len <= 0)
        return 0;
    char *text = SDL_GetClipboardText();
    if (!text)
    {
        buf[0] = '\0';
        return 0;
    }
    strncpy(buf, text, len - 1);
    buf[len - 1] = '\0';
    const int n = (int)strlen(buf);
    SDL_free(text);
    return n;
}

int main(int argc, char **argv)
{
    static char buf[8192];
    buf[0] = '\0';
    for (int i = 0; i < argc; ++i)
    {
        if (i) strncat(buf, " ", sizeof(buf) - strlen(buf) - 1);
        // quote args containing spaces (engine cmdline parser is quote-aware)
        if (strchr(argv[i], ' '))
        {
            strncat(buf, "\"", sizeof(buf) - strlen(buf) - 1);
            strncat(buf, argv[i], sizeof(buf) - strlen(buf) - 1);
            strncat(buf, "\"", sizeof(buf) - strlen(buf) - 1);
        }
        else
            strncat(buf, argv[i], sizeof(buf) - strlen(buf) - 1);
    }
    g_dedicatedCmdLine = buf;

    // SDL3 returns true on success (SDL2 returned 0).
    if (!SDL_Init(SDL_INIT_VIDEO | SDL_INIT_EVENTS))
    {
        fprintf(stderr, "SDL_Init failed: %s\n", SDL_GetError());
        return 1;
    }
    // Window size follows the launcher's requested resolution (1080p by
    // default there); without it the engine would render 1080p into a
    // 720p window and let the compositor scale it.
    int winW = 1280, winH = 720;
    if (const char* w = getenv("CRYSIS_WIDTH")) winW = atoi(w);
    if (const char* h = getenv("CRYSIS_HEIGHT")) winH = atoi(h);
    // Borderless desktop-sized window is the default on Linux (Phase 7.5
    // follow-up): the internal render resolution stays r_Width x r_Height
    // and DXVK scales on present, the desktop mode is never changed.
    // CRYSIS_BORDERLESS=0 restores the decorated window.
    const bool borderless = getenv("CRYSIS_BORDERLESS") ? atoi(getenv("CRYSIS_BORDERLESS")) != 0 : true;
    Uint32 winFlags = SDL_WINDOW_RESIZABLE;
    if (borderless)
    {
        const SDL_DisplayMode* dm = SDL_GetDesktopDisplayMode(SDL_GetPrimaryDisplay());
        if (dm)
        {
            winW = dm->w;
            winH = dm->h;
        }
        winFlags |= SDL_WINDOW_BORDERLESS;
    }
    // SDL3: no position arguments (SDL_WINDOWPOS_* removed; the window
    // manager places the window).
    g_sdlWindow = SDL_CreateWindow("Crysis", winW, winH, winFlags);
    if (!g_sdlWindow)
    {
        fprintf(stderr, "SDL_CreateWindow failed: %s\n", SDL_GetError());
        SDL_Quit();
        return 1;
    }

    int rc = CryClientRunGame(buf);

    SDL_DestroyWindow(g_sdlWindow);
    g_sdlWindow = 0;
    SDL_Quit();
    return rc;
}
