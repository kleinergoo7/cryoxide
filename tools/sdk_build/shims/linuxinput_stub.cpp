// CLinuxInput stub for the Linux64 dedicated-server build.
// LinuxInput.cpp targets the SDL 1.2 API; the system SDL is 2.x, whose
// event model differs (separate wheel event, renamed keys) and cannot be
// drop-in substituted. A dedicated server has no local keyboard/mouse, so
// the faithful behaviour is an input object that initialises successfully
// and registers no devices (CBaseInput semantics). The full SDL2 port of
// LinuxInput.cpp belongs with the client (DXVK) build.
#include "CryEngine/CryInput/StdAfx.h" // by path: bare "StdAfx.h" would find CrySystem's
#include "CryInput.h" // defines USE_LINUXINPUT on LINUX (CryInput.h:22)
#include "LinuxInput.h"

CLinuxInput::CLinuxInput(ISystem *pSystem) : CBaseInput(), m_pSystem(pSystem), m_pLog(0)
{
}

bool CLinuxInput::Init()
{
    return true;
}

void CLinuxInput::ShutDown()
{
}
