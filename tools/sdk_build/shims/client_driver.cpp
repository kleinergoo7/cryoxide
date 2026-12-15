// Linux client launcher driver: owns the SDL2 window and event-loop
// entry point. The engine's SDL input device (LinuxInput) is the sole
// SDL event poller during the game loop; this driver only creates the
// window, hands it to the game via startupParams.hWnd (and to the
// renderer/input via CryGetSDLWindow), and runs the game.
#include <SDL.h>
#include <stdio.h>
#include <string.h>

extern char *g_dedicatedCmdLine; // defined in crymem.o (shared with engine libs)
int CryClientRunGame(const char *commandLine);

static SDL_Window *g_sdlWindow = 0;

extern "C" SDL_Window *CryGetSDLWindow()
{
    return g_sdlWindow;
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

    if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_EVENTS) != 0)
    {
        fprintf(stderr, "SDL_Init failed: %s\n", SDL_GetError());
        return 1;
    }
    g_sdlWindow = SDL_CreateWindow("Crysis", SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
        1280, 720, SDL_WINDOW_RESIZABLE);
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
