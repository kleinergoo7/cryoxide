#pragma once
// GameSpy SDK platform selection (SDKs/GameSpy/common/gsPlatform.h:143):
// the _UNIX branch is selected by _LINUX/_MACOSX, which the Win32-oriented
// build never defined. Define _LINUX for the CryNetwork module build.
#ifndef _LINUX
#define _LINUX 1
#endif
