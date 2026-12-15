// Stub implementations of the four CSystem flash methods for the
// no-Scaleform Linux build. Bodies mirror FlashPlayerInstance.cpp's own
// #ifndef EXCLUDE_SCALEFORM_SDK branches (factory returns 0, info/memory
// hooks are no-ops) - see CrySystem/Scaleform/FlashPlayerInstance.cpp:2189.
#define eCryModule eCryM_System
#include <CryModuleDefs.h>
#include <platform.h>
#include "CryEngine/CrySystem/System.h"

IFlashPlayer *CSystem::CreateFlashPlayerInstance() const
{
    return 0;
}

void CSystem::RenderFlashInfo()
{
}

void CSystem::GetFlashMemoryUsage(ICrySizer *pSizer)
{
    (void)pSizer;
}

void CSystem::SetFlashLoadMovieHandler(IFlashLoadMovieHandler *pHandler) const
{
    (void)pHandler;
}
