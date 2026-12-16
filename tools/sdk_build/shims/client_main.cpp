// Native Linux client launcher logic, modeled on
// Crysis/DedicatedLauncher/Main.cpp RunGame (which itself mirrors
// Crysis/Launcher/Main.cpp) minus the dedicated-server TEA secret:
// load CryGame.dll via CryLoadLibrary, pass the launcher-owned SDL
// window as startupParams.hWnd, Init -> Run -> Shutdown.
#include "StdAfx.h"
#include <CryModuleDefs.h>
#include <CryLibrary.h>
#include <IGameStartup.h>
#include <IConsole.h>
#include <SDL3/SDL.h>

#define GAMEDLL_FILENAME "CryGame.dll"

extern "C" SDL_Window *CryGetSDLWindow();

int CryClientRunGame(const char *commandLine)
{
    HMODULE gameDll = CryLoadLibrary(GAMEDLL_FILENAME);
    if (!gameDll)
    {
        fprintf(stderr, "Failed to load the Game DLL: %s\n", dlerror());
        return 0;
    }

    IGameStartup::TEntryFunction CreateGameStartup =
        (IGameStartup::TEntryFunction)CryGetProcAddress(gameDll, "CreateGameStartup");
    if (!CreateGameStartup)
    {
        fprintf(stderr, "Specified Game DLL is not valid!\n");
        CryFreeLibrary(gameDll);
        return 0;
    }

    SSystemInitParams startupParams;
    memset(&startupParams, 0, sizeof(SSystemInitParams));
    startupParams.hInstance = 0;
    startupParams.hWnd = CryGetSDLWindow();
    startupParams.sLogFileName = "Game.log";
    strncpy(startupParams.szSystemCmdLine, commandLine, sizeof(startupParams.szSystemCmdLine) - 1);

    IGameStartup *pGameStartup = CreateGameStartup();
    if (!pGameStartup)
    {
        fprintf(stderr, "Failed to create the GameStartup Interface!\n");
        CryFreeLibrary(gameDll);
        return 0;
    }

    if (pGameStartup->Init(startupParams))
    {
        pGameStartup->Run(NULL);
        pGameStartup->Shutdown();
        pGameStartup = 0;
        CryFreeLibrary(gameDll);
    }
    else
    {
        fprintf(stderr, "Failed to initialize the GameStartup Interface!\n");
        pGameStartup->Shutdown();
        pGameStartup = 0;
        CryFreeLibrary(gameDll);
        return 0;
    }
    return 0;
}
