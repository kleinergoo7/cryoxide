// Linux main() driver for Crysis/DedicatedLauncher/Main.cpp (WinMain shell).
// Assembles the Win32-style command line (argv joined) that the original
// WinMain reads via GetCommandLineA(), then calls the renamed WinMain.
#include <stdio.h>
#include <string.h>

char *g_dedicatedCmdLine = 0;

int CryDedicatedWinMain(void *hInstance, void *hPrevInstance, char *lpCmdLine, int nCmdShow);

int main(int argc, char **argv)
{
    static char buf[2048];
    buf[0] = '\0';
    for (int i = 0; i < argc; ++i) {
        if (i) strncat(buf, " ", sizeof(buf) - strlen(buf) - 1);
        strncat(buf, argv[i], sizeof(buf) - strlen(buf) - 1);
    }
    g_dedicatedCmdLine = buf;
    return CryDedicatedWinMain(0, 0, (char *)"", 0);
}
