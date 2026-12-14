// ==== 37001000 FUN_37001000 size=1624 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

undefined8 FUN_37001000(char *param_1)

{
  char cVar1;
  char cVar2;
  DWORD DVar3;
  int iVar4;
  HANDLE hObject;
  HWND hWnd;
  HMODULE hModule;
  FARPROC pFVar5;
  longlong *plVar6;
  longlong *plVar7;
  LPCSTR lpApplicationName;
  longlong lVar8;
  char *pcVar9;
  ulonglong uVar10;
  int iVar11;
  int iVar12;
  size_t sVar13;
  char *pcVar14;
  char *local_res10;
  _PROCESS_INFORMATION local_d58;
  _STARTUPINFOA local_d38;
  char acStack_ccf [7];
  char local_cc8 [8];
  char local_cc0 [8];
  char local_cb8 [4];
  char local_cb4;
  char local_bc8 [256];
  char local_ac8 [256];
  HMODULE local_9c8 [5];
  char *local_9a0;
  char local_990 [2312];
  longlong *local_88;
  
  hObject = CreateMutexA((LPSECURITY_ATTRIBUTES)0x0,1,"CrytekApplication");
  DVar3 = GetLastError();
  if (DVar3 == 0xb7) {
    lVar8 = -1;
    pcVar9 = param_1;
    do {
      if (lVar8 == 0) break;
      lVar8 = lVar8 + -1;
      cVar1 = *pcVar9;
      pcVar9 = pcVar9 + 1;
    } while (cVar1 != '\0');
    iVar12 = 0;
    iVar11 = ~(uint)lVar8 - 9;
    if (-1 < iVar11) {
      do {
        iVar4 = _strnicmp(param_1 + iVar12,"-devmode",8);
        if (iVar4 == 0) {
          if (param_1 + iVar12 != (char *)0x0) goto LAB_3700110c;
          break;
        }
        iVar12 = iVar12 + 1;
      } while (iVar12 <= iVar11);
    }
    lVar8 = -1;
    pcVar9 = param_1;
    do {
      if (lVar8 == 0) break;
      lVar8 = lVar8 + -1;
      cVar1 = *pcVar9;
      pcVar9 = pcVar9 + 1;
    } while (cVar1 != '\0');
    iVar12 = 0;
    iVar11 = ~(uint)lVar8 - 0xc;
    if (-1 < iVar11) {
      do {
        iVar4 = _strnicmp(param_1 + iVar12,"-modrestart",0xb);
        if (iVar4 == 0) {
          if (param_1 + iVar12 != (char *)0x0) goto LAB_3700110c;
          break;
        }
        iVar12 = iVar12 + 1;
      } while (iVar12 <= iVar11);
    }
    MessageBoxA((HWND)0x0,"There is already a Crytek application running. Cannot start another one!"
                ,"Error",0x20000);
    return 1;
  }
LAB_37001148:
  local_bc8[0] = '\0';
  hModule = LoadLibraryA("CryGame.dll");
  if (hModule == (HMODULE)0x0) {
    MessageBoxA((HWND)0x0,"Failed to load the Game DLL!","Error",0x20000);
  }
  else {
    pFVar5 = GetProcAddress(hModule,"CreateGameStartup");
    if (pFVar5 == (FARPROC)0x0) {
      FreeLibrary(hModule);
      MessageBoxA((HWND)0x0,"Specified Game DLL is not valid!","Error",0x20000);
    }
    else {
      memset(local_9c8,0,0x9a0);
      local_9c8[0] = GetModuleHandleA((LPCSTR)0x0);
      local_9a0 = "Game.log";
      pcVar9 = param_1;
      do {
        cVar1 = *pcVar9;
        pcVar9 = pcVar9 + 1;
        pcVar9[(longlong)(local_990 + (-1 - (longlong)param_1))] = cVar1;
      } while (cVar1 != '\0');
      plVar6 = (longlong *)(*pFVar5)();
      if (plVar6 == (longlong *)0x0) {
        FreeLibrary(hModule);
        MessageBoxA((HWND)0x0,"Failed to create the GameStartup Interface!","Error",0x20000);
      }
      else {
        plVar7 = (longlong *)(**(code **)*plVar6)(plVar6,&local_res10,local_9c8);
        if (((longlong *)*plVar7 != (longlong *)0x0) && (*(longlong *)*plVar7 != 0)) {
          _DAT_37004a40 = (**(code **)(*local_88 + 8))();
          cVar1 = (**(code **)(**(longlong **)(_DAT_37004a40 + 0x80) + 0x160))
                            (*(longlong **)(_DAT_37004a40 + 0x80),"config/config.dat");
          if (cVar1 == '\0') {
            return 0xffffffff;
          }
          local_res10 = local_bc8;
          if (local_bc8[0] == '\0') {
            local_res10 = (char *)0x0;
          }
          pcVar9 = strstr(param_1,"restart");
          if (pcVar9 == (char *)0x0) {
            pcVar9 = strstr(param_1,"load");
            if (pcVar9 == (char *)0x0) {
              (**(code **)(*plVar6 + 0x30))(plVar6,0);
            }
            else {
              sVar13 = (size_t)((int)pcVar9 - (int)param_1);
              strncpy(local_cc8,param_1,sVar13);
              pcVar9 = param_1 + sVar13 + 4;
              do {
                cVar1 = *pcVar9;
                pcVar9 = pcVar9 + 1;
                pcVar9[(longlong)(acStack_ccf + (2 - (longlong)param_1))] = cVar1;
              } while (cVar1 != '\0');
              (**(code **)(*plVar6 + 0x30))(plVar6,local_cc8);
            }
          }
          else {
            sVar13 = (size_t)((int)pcVar9 - (int)param_1);
            strncpy(local_cc8,param_1,sVar13);
            pcVar9 = param_1 + sVar13 + 7;
            do {
              cVar1 = *pcVar9;
              pcVar9 = pcVar9 + 1;
              pcVar9[(longlong)(acStack_ccf + (-1 - (longlong)param_1))] = cVar1;
            } while (cVar1 != '\0');
            (**(code **)(*plVar6 + 0x30))(plVar6,local_cc8);
          }
          cVar1 = (**(code **)(*plVar6 + 0x18))(plVar6,&local_res10);
          if (local_res10 != (char *)0x0) {
            uVar10 = 0xffffffffffffffff;
            pcVar9 = local_res10;
            do {
              if (uVar10 == 0) break;
              uVar10 = uVar10 - 1;
              cVar2 = *pcVar9;
              pcVar9 = pcVar9 + 1;
            } while (cVar2 != '\0');
            if (~uVar10 - 1 < 0x100) {
              pcVar9 = local_res10;
              do {
                cVar2 = *pcVar9;
                pcVar9 = pcVar9 + 1;
                pcVar9[(longlong)(local_bc8 + (-1 - (longlong)local_res10))] = cVar2;
              } while (cVar2 != '\0');
            }
          }
          cVar2 = (**(code **)(*plVar6 + 0x28))(plVar6,local_ac8,0xff);
          if ((cVar1 == '\0') && (cVar2 == '\0')) {
            lpApplicationName = (LPCSTR)(**(code **)(*plVar6 + 0x20))(plVar6);
            if (lpApplicationName != (LPCSTR)0x0) {
              memset(&local_d38,0,0x68);
              local_d38.cb = 0x68;
              CreateProcessA(lpApplicationName,(LPSTR)0x0,(LPSECURITY_ATTRIBUTES)0x0,
                             (LPSECURITY_ATTRIBUTES)0x0,0,0,(LPVOID)0x0,(LPCSTR)0x0,&local_d38,
                             &local_d58);
            }
          }
          else {
            memset(&local_d38,0,0x68);
            local_d38.cb = 0x68;
            if (cVar1 != '\0') {
              local_cc8[0] = s_restarting__restart_370032a0[0];
              local_cc8[1] = s_restarting__restart_370032a0[1];
              local_cc8[2] = s_restarting__restart_370032a0[2];
              local_cc8[3] = s_restarting__restart_370032a0[3];
              local_cc8[4] = s_restarting__restart_370032a0[4];
              local_cc8[5] = s_restarting__restart_370032a0[5];
              local_cc8[6] = s_restarting__restart_370032a0[6];
              local_cc8[7] = s_restarting__restart_370032a0[7];
              local_cc0[0] = s_restarting__restart_370032a0[8];
              local_cc0[1] = s_restarting__restart_370032a0[9];
              local_cc0[2] = s_restarting__restart_370032a0[10];
              local_cc0[3] = s_restarting__restart_370032a0[0xb];
              local_cc0[4] = s_restarting__restart_370032a0[0xc];
              local_cc0[5] = s_restarting__restart_370032a0[0xd];
              local_cc0[6] = s_restarting__restart_370032a0[0xe];
              local_cc0[7] = s_restarting__restart_370032a0[0xf];
              local_cb8[0] = s_restarting__restart_370032a0[0x10];
              local_cb8[1] = s_restarting__restart_370032a0[0x11];
              local_cb8[2] = s_restarting__restart_370032a0[0x12];
              local_cb8[3] = s_restarting__restart_370032a0[0x13];
              local_cb4 = s_restarting__restart_370032a0[0x14];
              lVar8 = -1;
              pcVar9 = local_cc8;
              do {
                pcVar14 = pcVar9;
                if (lVar8 == 0) break;
                lVar8 = lVar8 + -1;
                pcVar14 = pcVar9 + 1;
                cVar1 = *pcVar9;
                pcVar9 = pcVar14;
              } while (cVar1 != '\0');
              lVar8 = 0;
              do {
                cVar1 = local_bc8[lVar8];
                pcVar14[lVar8 + -1] = cVar1;
                lVar8 = lVar8 + 1;
              } while (cVar1 != '\0');
            }
            if (cVar2 != '\0') {
              lVar8 = -1;
              pcVar9 = local_cc8;
              do {
                pcVar14 = pcVar9;
                if (lVar8 == 0) break;
                lVar8 = lVar8 + -1;
                pcVar14 = pcVar9 + 1;
                cVar1 = *pcVar9;
                pcVar9 = pcVar14;
              } while (cVar1 != '\0');
              lVar8 = -1;
              *(undefined8 *)(pcVar14 + -1) = s_restarting___mod_37003288._0_8_;
              *(undefined8 *)(pcVar14 + 7) = s_restarting___mod_37003288._8_8_;
              *(undefined2 *)(pcVar14 + 0xf) = s_restarting___mod_37003288._16_2_;
              pcVar14[0x11] = s_restarting___mod_37003288[0x12];
              pcVar9 = local_cc8;
              do {
                pcVar14 = pcVar9;
                if (lVar8 == 0) break;
                lVar8 = lVar8 + -1;
                pcVar14 = pcVar9 + 1;
                cVar1 = *pcVar9;
                pcVar9 = pcVar14;
              } while (cVar1 != '\0');
              lVar8 = 0;
              do {
                cVar1 = local_ac8[lVar8];
                pcVar14[lVar8 + -1] = cVar1;
                lVar8 = lVar8 + 1;
              } while (cVar1 != '\0');
            }
            CreateProcessA("bin32/crysis.exe",local_cc8,(LPSECURITY_ATTRIBUTES)0x0,
                           (LPSECURITY_ATTRIBUTES)0x0,0,0,(LPVOID)0x0,(LPCSTR)0x0,&local_d38,
                           &local_d58);
          }
          (**(code **)(*plVar6 + 8))(plVar6);
          FreeLibrary(hModule);
          CloseHandle(hObject);
          return 0;
        }
        MessageBoxA((HWND)0x0,"Failed to initialize the GameStartup Interface!","Error",0x20000);
        (**(code **)(*plVar6 + 8))(plVar6);
        FreeLibrary(hModule);
      }
    }
    CloseHandle(hObject);
  }
  return 0;
LAB_3700110c:
  hWnd = GetDesktopWindow();
  iVar11 = MessageBoxA(hWnd,
                       "There is already a Crytek application running\nDo you want to start another one?"
                       ,"Too many apps",4);
  if (iVar11 != 6) {
    return 1;
  }
  goto LAB_37001148;
}


// ==== 37001660 FUN_37001660 size=252 ====

ulonglong FUN_37001660(undefined8 param_1,undefined8 param_2,char *param_3)

{
  int iVar1;
  DWORD DVar2;
  char *pcVar3;
  ulonglong uVar4;
  LPSTR pCVar5;
  CHAR local_118 [272];
  
  pcVar3 = strstr(param_3,"restart");
  if (pcVar3 != (char *)0x0) {
    Sleep(5000);
    uVar4 = FUN_37001000(param_3);
    return uVar4;
  }
  pcVar3 = strstr(param_3,"load");
  if (pcVar3 != (char *)0x0) {
    FUN_37001000(param_3);
  }
  pCVar5 = GetCommandLineA();
  uVar4 = FUN_37001000(pCVar5);
  pcVar3 = strstr(param_3,"ReLaunchMediaCenter");
  if (pcVar3 != (char *)0x0) {
    iVar1 = GetSystemMetrics(0x57);
    if (iVar1 != 0) {
      DVar2 = ExpandEnvironmentStringsA("%SystemRoot%\\ehome\\ehshell.exe",local_118,0x104);
      if (DVar2 != 0) {
        DVar2 = GetFileAttributesA(local_118);
        if (DVar2 != 0xffffffff) {
          ShellExecuteA((HWND)0x0,"open",local_118,(LPCSTR)0x0,(LPCSTR)0x0,1);
        }
      }
    }
  }
  return uVar4 & 0xffffffff;
}


// ==== 37001760 CryModuleGetMemoryInfo size=107 ====

void CryModuleGetMemoryInfo(undefined8 *param_1)

{
                    /* 0x1760  1  CryModuleGetMemoryInfo */
  param_1[1] = DAT_37004a50;
  param_1[2] = DAT_37004a58;
  *param_1 = DAT_37004a60;
  *(undefined4 *)(param_1 + 3) = DAT_37004a68;
  param_1[4] = (longlong)(DAT_37004aa8 + DAT_37004aa4);
  param_1[5] = 0;
  param_1[6] = 0;
  param_1[5] = (longlong)DAT_37004aac;
  param_1[6] = (longlong)DAT_37004ab4 + (longlong)DAT_37004ab0;
  return;
}


// ==== 370017e0 _onexit size=176 ====

/* Library Function - Single Match
    _onexit
   
   Libraries: Visual Studio 2008 Release, Visual Studio 2010 Release, Visual Studio 2012 Release */

_onexit_t __cdecl _onexit(_onexit_t _Func)

{
  _onexit_t p_Var1;
  undefined8 uVar2;
  longlong local_res10;
  undefined8 local_res18 [2];
  
  local_res10 = _decode_pointer(DAT_37004b10);
  if (local_res10 == -1) {
    p_Var1 = _onexit(_Func);
  }
  else {
    _lock(8);
    local_res10 = _decode_pointer(DAT_37004b10);
    local_res18[0] = _decode_pointer(DAT_37004b08);
    uVar2 = _encode_pointer(_Func);
    p_Var1 = (_onexit_t)__dllonexit(uVar2,&local_res10,local_res18);
    DAT_37004b10 = _encode_pointer(local_res10);
    DAT_37004b08 = _encode_pointer(local_res18[0]);
    _unlock(8);
  }
  return p_Var1;
}


// ==== 370018d0 FUN_370018d0 size=101 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void FUN_370018d0(void)

{
  FUN_370018b0(FUN_37001d50);
  _DAT_37004ad4 = DAT_37004ae8;
  _DAT_37004ad0 =
       __getmainargs(&DAT_37004ab8,&DAT_37004ac8,&DAT_37004ac0,DAT_37004ae4,&DAT_37004ad4);
  if (_DAT_37004ad0 < 0) {
    _amsg_exit(8);
  }
  return;
}


// ==== 37001940 FUN_37001940 size=483 ====

ulonglong FUN_37001940(void)

{
  byte bVar1;
  longlong lVar2;
  bool bVar3;
  bool bVar4;
  BOOL BVar5;
  int iVar6;
  longlong lVar7;
  ulonglong uVar8;
  byte *pbVar9;
  bool bVar10;
  _STARTUPINFOA local_78;
  
  bVar4 = false;
  GetStartupInfoA(&local_78);
  lVar2 = *(longlong *)((longlong)Self + 8);
  bVar3 = false;
  while( true ) {
    lVar7 = 0;
    LOCK();
    bVar10 = DAT_37004af8 == 0;
    if (bVar10) {
      DAT_37004af8 = lVar2;
    }
    else {
      lVar7 = DAT_37004af8;
    }
    UNLOCK();
    if (bVar10) goto LAB_37001996;
    if (lVar7 == lVar2) break;
    Sleep(1000);
  }
  bVar3 = true;
LAB_37001996:
  if (DAT_37004af4 == 1) {
    _amsg_exit(0x1f);
  }
  else if (DAT_37004af4 == 0) {
    DAT_37004af4 = 1;
    iVar6 = _initterm_e(&DAT_370031d0);
    if (iVar6 != 0) {
      return 0xff;
    }
  }
  else {
    DAT_37004adc = 1;
  }
  if (DAT_37004af4 == 1) {
    _initterm(&DAT_370031b0);
    DAT_37004af4 = 2;
  }
  if (!bVar3) {
    LOCK();
    DAT_37004af8 = 0;
    UNLOCK();
  }
  if ((DAT_37004b00 != (code *)0x0) &&
     (BVar5 = _IsNonwritableInCurrentImage((PBYTE)&DAT_37004b00), BVar5 != 0)) {
    (*DAT_37004b00)(0);
  }
  pbVar9 = *(byte **)_acmdln_exref;
  while ((bVar1 = *pbVar9, 0x20 < bVar1 || ((bVar1 != 0 && (bVar4))))) {
    if (bVar1 == 0x22) {
      bVar4 = !bVar4;
    }
    iVar6 = _ismbblead((uint)bVar1);
    if (iVar6 != 0) {
      pbVar9 = pbVar9 + 1;
    }
    pbVar9 = pbVar9 + 1;
  }
  for (; (*pbVar9 != 0 && (*pbVar9 < 0x21)); pbVar9 = pbVar9 + 1) {
  }
  uVar8 = FUN_37001660(&IMAGE_DOS_HEADER_37000000,0,(char *)pbVar9);
  DAT_37004ad8 = (uint)uVar8;
  if (DAT_37004abc == 0) {
                    /* WARNING: Subroutine does not return */
    exit(DAT_37004ad8);
  }
  if (DAT_37004adc == 0) {
    _cexit();
    uVar8 = (ulonglong)DAT_37004ad8;
  }
  return uVar8;
}


// ==== 37001b80 FUN_37001b80 size=234 ====

undefined8 FUN_37001b80(void)

{
  short sVar1;
  int iVar2;
  longlong lVar3;
  
  if (IMAGE_DOS_HEADER_37000000.e_magic == (char  [2])0x5a4d) {
    lVar3 = (longlong)(int)IMAGE_DOS_HEADER_37000000.e_lfanew;
    if (*(int *)(IMAGE_DOS_HEADER_37000000.e_magic + lVar3) == 0x4550) {
      sVar1 = *(short *)((longlong)IMAGE_DOS_HEADER_37000000.e_res_4_ + lVar3 + -4);
      if (sVar1 == 0x10b) {
        DAT_37004abc = 0;
        if (*(uint *)(IMAGE_DOS_HEADER_37000000.e_program + lVar3 + 0x34) < 0xf) goto LAB_37001bea;
        iVar2 = *(int *)(&UNK_370000e8 + lVar3);
      }
      else {
        if (sVar1 != 0x20b) {
          DAT_37004abc = 0;
          goto LAB_37001bea;
        }
        DAT_37004abc = 0;
        if (*(uint *)(&UNK_37000080.field_0x4 + lVar3) < 0xf) goto LAB_37001bea;
        iVar2 = *(int *)(&UNK_370000f8 + lVar3);
      }
      DAT_37004abc = (uint)(iVar2 != 0);
    }
    else {
      DAT_37004abc = 0;
    }
  }
  else {
    DAT_37004abc = 0;
  }
LAB_37001bea:
  __set_app_type(2);
  DAT_37004b08 = _encode_pointer(0xffffffffffffffff);
  DAT_37004b10 = DAT_37004b08;
  *(undefined4 *)_fmode_exref = DAT_37004af0;
  *(undefined4 *)_commode_exref = DAT_37004aec;
  FUN_37001d10();
  FUN_37001e90();
  if (DAT_37004050 == 0) {
    __setusermatherr(FUN_37001e90);
  }
  if (DAT_3700404c == -1) {
    _configthreadlocale(-1);
  }
  return 0;
}


// ==== 37001ca0 FUN_37001ca0 size=64 ====

undefined8 FUN_37001ca0(undefined8 *param_1)

{
  int iVar1;
  int *piVar2;
  
  piVar2 = (int *)*param_1;
  if (((*piVar2 == -0x1f928c9d) && (piVar2[6] == 4)) &&
     ((iVar1 = piVar2[8], iVar1 == 0x19930520 ||
      (((iVar1 == 0x19930521 || (iVar1 == 0x19930522)) || (iVar1 == 0x1994000)))))) {
                    /* WARNING: Subroutine does not return */
    terminate();
  }
  return 0;
}


// ==== 37001d10 FUN_37001d10 size=62 ====

/* WARNING: Removing unreachable block (ram,0x37001d30) */
/* WARNING: Removing unreachable block (ram,0x37001d38) */
/* WARNING: Removing unreachable block (ram,0x37001d3a) */

void FUN_37001d10(void)

{
  return;
}


// ==== 37001d50 FUN_37001d50 size=62 ====

/* WARNING: Removing unreachable block (ram,0x37001d70) */
/* WARNING: Removing unreachable block (ram,0x37001d78) */
/* WARNING: Removing unreachable block (ram,0x37001d7a) */

void FUN_37001d50(void)

{
  return;
}


// ==== 37001dd0 _FindPESection size=71 ====

/* Library Function - Single Match
    _FindPESection
   
   Library: Visual Studio 2005 Release */

PIMAGE_SECTION_HEADER __cdecl _FindPESection(PBYTE pImageBase,DWORD_PTR rva)

{
  int iVar1;
  PIMAGE_SECTION_HEADER p_Var2;
  uint uVar3;
  
  iVar1 = *(int *)(pImageBase + 0x3c);
  uVar3 = 0;
  p_Var2 = (PIMAGE_SECTION_HEADER)
           (pImageBase +
           (ulonglong)*(ushort *)(pImageBase + (longlong)iVar1 + 0x14) + 0x18 + (longlong)iVar1);
  if (*(ushort *)(pImageBase + (longlong)iVar1 + 6) != 0) {
    do {
      if ((p_Var2->VirtualAddress <= rva) &&
         (rva < (p_Var2->Misc).PhysicalAddress + p_Var2->VirtualAddress)) {
        return p_Var2;
      }
      uVar3 = uVar3 + 1;
      p_Var2 = p_Var2 + 1;
    } while (uVar3 < *(ushort *)(pImageBase + (longlong)iVar1 + 6));
  }
  return (PIMAGE_SECTION_HEADER)0x0;
}


// ==== 37001e20 _IsNonwritableInCurrentImage size=57 ====

/* Library Function - Single Match
    _IsNonwritableInCurrentImage
   
   Library: Visual Studio 2005 Release */

BOOL __cdecl _IsNonwritableInCurrentImage(PBYTE pTarget)

{
  BOOL BVar1;
  uint uVar2;
  PIMAGE_SECTION_HEADER p_Var3;
  IMAGE_DOS_HEADER *pImageBase;
  
  pImageBase = &IMAGE_DOS_HEADER_37000000;
  BVar1 = _ValidateImageBase((PBYTE)&IMAGE_DOS_HEADER_37000000);
  uVar2 = 0;
  if (BVar1 != 0) {
    p_Var3 = _FindPESection((PBYTE)pImageBase,(longlong)pTarget - (longlong)pImageBase);
    uVar2 = 0;
    if (p_Var3 != (PIMAGE_SECTION_HEADER)0x0) {
      uVar2 = ~(p_Var3->Characteristics >> 0x1f) & 1;
    }
  }
  return uVar2;
}


// ==== 37001ea0 FUN_37001ea0 size=187 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void FUN_37001ea0(void)

{
  _FILETIME _Var1;
  DWORD DVar2;
  DWORD DVar3;
  DWORD DVar4;
  _FILETIME local_res8;
  LARGE_INTEGER local_res10;
  
  local_res8.dwLowDateTime = 0;
  local_res8.dwHighDateTime = 0;
  if (DAT_37004058 != 0x2b992ddfa232) {
    _DAT_37004060 = ~DAT_37004058;
    return;
  }
  GetSystemTimeAsFileTime(&local_res8);
  _Var1 = local_res8;
  DVar2 = GetCurrentProcessId();
  DVar3 = GetCurrentThreadId();
  DVar4 = GetTickCount();
  QueryPerformanceCounter(&local_res10);
  DAT_37004058 = (local_res10.QuadPart ^
                 (ulonglong)_Var1 ^ (ulonglong)DVar2 ^ (ulonglong)DVar3 ^ (ulonglong)DVar4) &
                 0xffffffffffff;
  if (DAT_37004058 == 0x2b992ddfa232) {
    DAT_37004058 = 0x2b992ddfa233;
  }
  _DAT_37004060 = ~DAT_37004058;
  return;
}


// ==== 37001f80 __chkstk size=78 ====

/* WARNING: This is an inlined function */
/* Library Function - Single Match
    __chkstk
   
   Libraries: Visual Studio 2005, Visual Studio 2008, Visual Studio 2010, Visual Studio 2012 */

void __chkstk(void)

{
  undefined1 *in_RAX;
  undefined1 *puVar1;
  undefined1 *puVar2;
  undefined1 local_res8 [32];
  
  puVar1 = local_res8 + -(longlong)in_RAX;
  if (local_res8 < in_RAX) {
    puVar1 = (undefined1 *)0x0;
  }
  if (puVar1 < StackLimit) {
    puVar2 = StackLimit;
    do {
      puVar2 = puVar2 + -0x1000;
      *puVar2 = 0;
    } while ((undefined1 *)((ulonglong)puVar1 & 0xfffffffffffff000) != puVar2);
  }
  return;
}


// ==== 37001fd0 FUN_37001fd0 size=133 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void FUN_37001fd0(void)

{
  uint uVar1;
  int iVar2;
  uint *puVar3;
  
  if (DAT_37004a38 == '\0') {
    puVar3 = &DAT_37004070;
    memset(&DAT_37004070,0,0x9c0);
    DAT_37004070 = 0x1571;
    iVar2 = 1;
    do {
      uVar1 = *puVar3;
      puVar3 = puVar3 + 1;
      uVar1 = (uVar1 >> 0x1e ^ uVar1) * 0x6c078965 + iVar2;
      iVar2 = iVar2 + 1;
      *puVar3 = uVar1;
    } while ((longlong)puVar3 < 0x37004a2c);
    _DAT_37004a34 = 0x270;
  }
  DAT_37004a38 = 1;
  FUN_370018b0((_onexit_t)&DAT_37002060);
  return;
}


// ==== 37001c70 entry size=18 ====

void entry(void)

{
  FUN_37001ea0();
  FUN_37001940();
  return;
}


