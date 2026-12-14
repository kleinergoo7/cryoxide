// ==== 36501000 FUN_36501000 size=281 ====

/* WARNING: Function: __chkstk replaced with injection: alloca_probe */

undefined8 FUN_36501000(void)

{
  void *pvVar1;
  undefined8 uVar2;
  uint uVar3;
  uint uVar4;
  ushort *puVar5;
  longlong lVar6;
  longlong lVar7;
  undefined1 local_5008 [4096];
  ushort local_4008 [2048];
  undefined1 local_3008 [4096];
  ushort local_2008 [2048];
  undefined1 local_1008 [4088];
  undefined8 uStack_10;
  
  uStack_10 = 0x36501010;
  pvVar1 = (void *)FUN_36501270(local_5008,5);
  memcpy(local_4008,pvVar1,0x1000);
  uVar4 = 0;
  lVar6 = 0x400;
  uVar3 = 0;
  lVar7 = 0x400;
  puVar5 = local_4008 + 1;
  do {
    uVar3 = uVar3 + (uint)puVar5[-1] * 4;
    puVar5[-1] = (ushort)uVar3;
    uVar3 = (uVar3 >> 0x10) + (uint)*puVar5 * 4;
    *puVar5 = (ushort)uVar3;
    uVar3 = uVar3 >> 0x10;
    lVar7 = lVar7 + -1;
    puVar5 = puVar5 + 2;
  } while (lVar7 != 0);
  memcpy(local_2008,local_4008,0x1000);
  uVar2 = FUN_36501270(local_3008,0xef);
  pvVar1 = (void *)FUN_36501120(local_2008,local_1008,uVar2);
  memcpy(local_2008,pvVar1,0x1000);
  puVar5 = local_2008 + 1;
  do {
    uVar4 = uVar4 + (uint)puVar5[-1] * 4;
    puVar5[-1] = (ushort)uVar4;
    uVar4 = (uVar4 >> 0x10) + (uint)*puVar5 * 4;
    *puVar5 = (ushort)uVar4;
    uVar4 = uVar4 >> 0x10;
    lVar6 = lVar6 + -1;
    puVar5 = puVar5 + 2;
  } while (lVar6 != 0);
  return 0;
}


// ==== 36501120 FUN_36501120 size=332 ====

/* WARNING: Function: __chkstk replaced with injection: alloca_probe */

void * FUN_36501120(void *param_1,void *param_2,void *param_3)

{
  ushort uVar1;
  ushort uVar2;
  bool bVar3;
  longlong lVar4;
  int *piVar5;
  uint uVar6;
  longlong lVar7;
  uint *puVar8;
  ushort local_2018 [2050];
  undefined4 local_1014;
  ushort auStack_1010 [2042];
  uint local_1c [5];
  
  local_1c[3] = 0x36501130;
  local_1c[4] = 0;
  memcpy(local_2018,param_1,0x1000);
  memcpy(&local_1014,param_3,0x1000);
  lVar4 = 0x200;
  puVar8 = local_1c;
  do {
    lVar4 = lVar4 + -1;
    puVar8[1] = ~puVar8[1];
    *puVar8 = ~*puVar8;
    puVar8 = puVar8 + -2;
  } while (lVar4 != 0);
  bVar3 = true;
  lVar4 = 0x3ff;
  piVar5 = &local_1014;
  uVar6 = 0;
  do {
    if (!bVar3) break;
    *piVar5 = *piVar5 + 1;
    if (*piVar5 != 0) {
      bVar3 = false;
    }
    piVar5 = piVar5 + 1;
    lVar4 = lVar4 + -1;
  } while (-1 < lVar4);
  lVar4 = 0;
  do {
    lVar7 = lVar4 + 8;
    uVar6 = *(ushort *)((longlong)local_2018 + lVar4) + uVar6 +
            (uint)*(ushort *)((longlong)local_2018 + lVar4 + 0x1004);
    uVar1 = *(ushort *)((longlong)auStack_1010 + lVar4 + -2);
    *(short *)((longlong)local_2018 + lVar4) = (short)uVar6;
    uVar2 = *(ushort *)((longlong)auStack_1010 + lVar4);
    uVar6 = (uint)uVar1 + (uVar6 >> 0x10) + (uint)*(ushort *)((longlong)local_2018 + lVar4 + 2);
    *(short *)((longlong)local_2018 + lVar4 + 2) = (short)uVar6;
    uVar1 = *(ushort *)((longlong)auStack_1010 + lVar4 + 2);
    uVar6 = (uint)uVar2 + (uVar6 >> 0x10) + (uint)*(ushort *)((longlong)local_2018 + lVar4 + 4);
    *(short *)((longlong)local_2018 + lVar4 + 4) = (short)uVar6;
    uVar6 = (uint)uVar1 + (uVar6 >> 0x10) + (uint)*(ushort *)((longlong)local_2018 + lVar4 + 6);
    *(short *)((longlong)local_2018 + lVar4 + 6) = (short)uVar6;
    uVar6 = uVar6 >> 0x10;
    lVar4 = lVar7;
  } while (lVar7 < 0xfff);
  memcpy(param_2,local_2018,0x1000);
  return param_2;
}


// ==== 36501270 FUN_36501270 size=1125 ====

/* WARNING: Function: __chkstk replaced with injection: alloca_probe */

ushort * FUN_36501270(ushort *param_1,uint param_2)

{
  ushort uVar1;
  bool bVar2;
  uint uVar3;
  uint uVar4;
  int *piVar5;
  longlong lVar6;
  ulonglong uVar7;
  ushort *puVar8;
  ulonglong uVar9;
  ushort *puVar10;
  undefined8 *puVar11;
  uint *puVar12;
  undefined1 local_5018 [4088];
  int local_4020;
  undefined4 local_401c;
  undefined1 local_4018 [4092];
  ushort local_301c [2];
  undefined4 local_3018;
  ushort local_3014 [2042];
  uint local_2020 [3];
  undefined1 local_2014 [4092];
  ushort local_1018 [8];
  undefined1 local_1008 [4088];
  undefined8 local_10;
  
  local_10 = 0x3650128a;
  local_401c = 1;
  lVar6 = 0x3ff;
  piVar5 = &local_4020;
  do {
    *piVar5 = 0;
    piVar5 = piVar5 + -1;
    lVar6 = lVar6 + -1;
  } while (lVar6 != 0);
  memcpy(local_4018,local_5018,0x1000);
  uVar9 = 0;
  lVar6 = 0x400;
  puVar8 = local_301c;
  do {
    uVar3 = (int)uVar9 << 0x10 | (uint)puVar8[1];
    puVar8[1] = (ushort)(uVar3 / param_2);
    uVar3 = uVar3 % param_2 << 0x10 | (uint)*puVar8;
    uVar9 = (ulonglong)uVar3 % (ulonglong)param_2;
    lVar6 = lVar6 + -1;
    *puVar8 = (ushort)(uVar3 / param_2);
    puVar8 = puVar8 + -2;
  } while (lVar6 != 0);
  memcpy(param_1,local_4018,0x1000);
  param_2 = param_2 * param_2;
  uVar9 = 1;
  memcpy(local_5018,param_1,0x1000);
  puVar11 = &local_10;
  lVar6 = 0x3ff;
  do {
    *(undefined4 *)puVar11 = 0;
    puVar11 = (undefined8 *)((longlong)puVar11 + -4);
    lVar6 = lVar6 + -1;
  } while (lVar6 != 0);
  do {
    if (local_401c == 0) {
      lVar6 = 1;
      piVar5 = &local_4020;
      while (*piVar5 == 0) {
        lVar6 = lVar6 + 1;
        piVar5 = piVar5 + -1;
        if (0x3ff < lVar6) {
          return param_1;
        }
      }
    }
    uVar3 = (int)uVar9 + 2;
    lVar6 = 0x400;
    uVar7 = 0;
    puVar8 = (ushort *)&local_401c;
    do {
      uVar4 = (int)uVar7 << 0x10 | (uint)puVar8[1];
      puVar8[1] = (ushort)(uVar4 / param_2);
      uVar4 = uVar4 % param_2 << 0x10 | (uint)*puVar8;
      uVar7 = (ulonglong)uVar4 % (ulonglong)param_2;
      lVar6 = lVar6 + -1;
      *puVar8 = (ushort)(uVar4 / param_2);
      puVar8 = puVar8 + -2;
    } while (lVar6 != 0);
    memcpy(local_4018,local_5018,0x1000);
    uVar7 = 0;
    lVar6 = 0x400;
    puVar8 = local_301c;
    do {
      uVar4 = (int)uVar7 << 0x10 | (uint)puVar8[1];
      puVar8[1] = (ushort)(uVar4 / uVar3);
      uVar4 = uVar4 % uVar3 << 0x10 | (uint)*puVar8;
      uVar7 = (ulonglong)uVar4 % (ulonglong)uVar3;
      lVar6 = lVar6 + -1;
      *puVar8 = (ushort)(uVar4 / uVar3);
      puVar8 = puVar8 + -2;
    } while (lVar6 != 0);
    memcpy(local_1008,local_4018,0x1000);
    memcpy(&local_3018,local_1008,0x1000);
    lVar6 = 0x200;
    puVar12 = local_2020;
    do {
      lVar6 = lVar6 + -1;
      puVar12[1] = ~puVar12[1];
      *puVar12 = ~*puVar12;
      puVar12 = puVar12 + -2;
    } while (lVar6 != 0);
    bVar2 = true;
    lVar6 = 0x3ff;
    piVar5 = &local_3018;
    do {
      if (!bVar2) break;
      *piVar5 = *piVar5 + 1;
      if (*piVar5 != 0) {
        bVar2 = false;
      }
      piVar5 = piVar5 + 1;
      lVar6 = lVar6 + -1;
    } while (-1 < lVar6);
    uVar3 = 0;
    lVar6 = 0x200;
    puVar8 = param_1;
    puVar10 = (ushort *)((longlong)&local_3018 + 2);
    do {
      uVar1 = *puVar10;
      uVar3 = uVar3 + *puVar8 + (uint)puVar10[-1];
      *puVar8 = (ushort)uVar3;
      uVar3 = (uVar3 >> 0x10) + (uint)uVar1 + (uint)puVar8[1];
      uVar1 = puVar10[1];
      puVar8[1] = (ushort)uVar3;
      uVar3 = (uVar3 >> 0x10) + (uint)uVar1 + (uint)puVar8[2];
      uVar1 = puVar10[2];
      puVar8[2] = (ushort)uVar3;
      uVar3 = (uVar3 >> 0x10) + (uint)uVar1 + (uint)puVar8[3];
      puVar8[3] = (ushort)uVar3;
      uVar3 = uVar3 >> 0x10;
      lVar6 = lVar6 + -1;
      puVar8 = puVar8 + 4;
      puVar10 = puVar10 + 4;
    } while (lVar6 != 0);
    uVar3 = (int)uVar9 + 4;
    uVar9 = (ulonglong)uVar3;
    lVar6 = 0x400;
    uVar7 = 0;
    puVar8 = (ushort *)&local_401c;
    do {
      uVar4 = (int)uVar7 << 0x10 | (uint)puVar8[1];
      puVar8[1] = (ushort)(uVar4 / param_2);
      uVar4 = uVar4 % param_2 << 0x10 | (uint)*puVar8;
      uVar7 = (ulonglong)uVar4 % (ulonglong)param_2;
      lVar6 = lVar6 + -1;
      *puVar8 = (ushort)(uVar4 / param_2);
      puVar8 = puVar8 + -2;
    } while (lVar6 != 0);
    memcpy(local_2014,local_5018,0x1000);
    uVar7 = 0;
    lVar6 = 0x400;
    puVar8 = local_1018;
    do {
      uVar4 = (int)uVar7 << 0x10 | (uint)puVar8[1];
      puVar8[1] = (ushort)(uVar4 / uVar3);
      uVar4 = uVar4 % uVar3 << 0x10 | (uint)*puVar8;
      uVar7 = (ulonglong)uVar4 % uVar9;
      lVar6 = lVar6 + -1;
      *puVar8 = (ushort)(uVar4 / uVar3);
      puVar8 = puVar8 + -2;
    } while (lVar6 != 0);
    memcpy(&local_3018,local_2014,0x1000);
    uVar3 = 0;
    lVar6 = 0x200;
    puVar8 = param_1;
    puVar10 = (ushort *)((longlong)&local_3018 + 2);
    do {
      uVar1 = *puVar10;
      uVar3 = uVar3 + *puVar8 + (uint)puVar10[-1];
      *puVar8 = (ushort)uVar3;
      uVar3 = (uVar3 >> 0x10) + (uint)uVar1 + (uint)puVar8[1];
      uVar1 = puVar10[1];
      puVar8[1] = (ushort)uVar3;
      uVar3 = (uVar3 >> 0x10) + (uint)uVar1 + (uint)puVar8[2];
      uVar1 = puVar10[2];
      puVar8[2] = (ushort)uVar3;
      uVar3 = (uVar3 >> 0x10) + (uint)uVar1 + (uint)puVar8[3];
      puVar8[3] = (ushort)uVar3;
      uVar3 = uVar3 >> 0x10;
      lVar6 = lVar6 + -1;
      puVar8 = puVar8 + 4;
      puVar10 = puVar10 + 4;
    } while (lVar6 != 0);
  } while( true );
}


// ==== 365016e0 FUN_365016e0 size=132 ====

/* WARNING: Function: __chkstk replaced with injection: alloca_probe */

void FUN_365016e0(undefined4 param_1,undefined4 param_2,char *param_3,undefined8 param_4)

{
  undefined8 local_res20;
  char local_1018 [4096];
  undefined8 uStack_18;
  
  uStack_18 = 0x365016f6;
  if (((DAT_367b66d0 != (longlong *)0x0) && (*DAT_367b66d0 != 0)) && (param_3 != (char *)0x0)) {
    local_res20 = param_4;
    vsprintf_s(local_1018,0x1000,param_3,(va_list)&local_res20);
    (**(code **)(*(longlong *)*DAT_367b66d0 + 0xa8))
              ((longlong *)*DAT_367b66d0,param_1,param_2,0,0,local_1018);
  }
  return;
}


// ==== 36501770 FUN_36501770 size=72 ====

void FUN_36501770(undefined8 param_1,undefined8 param_2,undefined8 param_3,undefined8 param_4)

{
  undefined8 local_res10;
  undefined8 local_res18;
  undefined8 local_res20;
  
  if ((DAT_367b66d0 != (longlong *)0x0) && (*DAT_367b66d0 != 0)) {
    local_res10 = param_2;
    local_res18 = param_3;
    local_res20 = param_4;
    (*(code *)**(undefined8 **)DAT_367b66d0[0x11])
              ((undefined8 *)DAT_367b66d0[0x11],3,param_1,&local_res10);
  }
  return;
}


// ==== 365017c0 FUN_365017c0 size=502 ====

/* WARNING: Restarted to delay deadcode elimination for space: register */

void FUN_365017c0(int *param_1,undefined1 *param_2,char *param_3,size_t param_4)

{
  BOOL BVar1;
  DWORD DVar2;
  int iVar3;
  HMODULE hModule;
  FARPROC pFVar4;
  INT_PTR IVar5;
  char *pcVar6;
  char local_1d8 [32];
  _OSVERSIONINFOA local_1b8;
  ushort local_124;
  char local_11e;
  undefined1 local_118 [272];
  
  *param_1 = 0;
  *param_2 = 0;
  if (param_3 != (char *)0x0) {
    *param_3 = '\0';
  }
  local_1b8.dwOSVersionInfoSize = 0x9c;
  BVar1 = GetVersionExA(&local_1b8);
  if (BVar1 != 0) {
    if (local_1b8.dwPlatformId == 2) {
      if (local_1b8.dwMajorVersion == 5) {
        if (local_1b8.dwMinorVersion == 0) {
          *param_1 = 1;
        }
        else if (local_1b8.dwMinorVersion == 1) {
          *param_1 = 2;
        }
        else if (local_1b8.dwMinorVersion == 2) {
          if (local_11e == '\x01') {
            *param_1 = 2;
          }
          else if ((local_11e == '\x03') || (local_11e == '\x02')) {
            *param_1 = 3;
          }
        }
      }
      else if ((local_1b8.dwMajorVersion == 6) && (local_1b8.dwMinorVersion == 0)) {
        *param_1 = 4;
      }
    }
    hModule = GetModuleHandleA("kernel32");
    pFVar4 = GetProcAddress(hModule,"GetSystemWow64DirectoryA");
    if (pFVar4 != (FARPROC)0x0) {
      IVar5 = (*pFVar4)(local_118,0x104);
      if ((int)IVar5 == 0) {
        DVar2 = GetLastError();
        *param_2 = DVar2 != 0x78;
      }
      else {
        *param_2 = 1;
      }
    }
    if (param_3 != (char *)0x0) {
      iVar3 = *param_1;
      if (iVar3 == 1) {
        pcVar6 = "Windows 2000";
      }
      else if (iVar3 == 2) {
        pcVar6 = "Windows XP";
      }
      else if (iVar3 == 3) {
        pcVar6 = "Windows Server 2003";
      }
      else if (iVar3 == 4) {
        pcVar6 = "Windows Vista";
      }
      else {
        pcVar6 = "Windows";
      }
      local_1d8[0] = '\0';
      if (local_124 != 0) {
        _snprintf(local_1d8,0x20,"SP %d ",(ulonglong)local_124);
      }
      iVar3 = _snprintf(param_3,param_4,"%s %s %s(build %d.%d.%d)",pcVar6);
      if (((longlong)iVar3 == param_4) || (iVar3 < 0)) {
        param_3[param_4 - 1] = '\0';
      }
    }
  }
  return;
}


// ==== 365019c0 FUN_365019c0 size=252 ====

undefined8 FUN_365019c0(void)

{
  HMODULE pHVar1;
  FARPROC pFVar2;
  FARPROC pFVar3;
  INT_PTR IVar4;
  undefined8 uVar5;
  undefined4 local_a8;
  undefined4 local_a4;
  undefined4 local_a0;
  undefined2 local_14;
  undefined2 local_12;
  
  pHVar1 = GetModuleHandleA("kernel32");
  pFVar2 = GetProcAddress(pHVar1,"VerifyVersionInfoA");
  if (pFVar2 != (FARPROC)0x0) {
    pHVar1 = GetModuleHandleA("kernel32");
    pFVar3 = GetProcAddress(pHVar1,"VerSetConditionMask");
    uVar5 = 0;
    memset(&local_a8,0,0x9c);
    uVar5 = CONCAT71((int7)((ulonglong)uVar5 >> 8),3);
    local_a8 = 0x9c;
    local_a4 = 6;
    local_a0 = 0;
    local_14 = 0;
    local_12 = 0;
    IVar4 = (*pFVar3)(0,2,uVar5);
    uVar5 = CONCAT71((int7)((ulonglong)uVar5 >> 8),3);
    IVar4 = (*pFVar3)(IVar4,1,uVar5);
    uVar5 = CONCAT71((int7)((ulonglong)uVar5 >> 8),3);
    IVar4 = (*pFVar3)(IVar4,0x20,uVar5);
    IVar4 = (*pFVar3)(IVar4,0x10,CONCAT71((int7)((ulonglong)uVar5 >> 8),3));
    IVar4 = (*pFVar2)(&local_a8,0x33,IVar4);
    if ((int)IVar4 != 0) {
      return 1;
    }
  }
  return 0;
}


// ==== 36501ac0 FUN_36501ac0 size=1195 ====

/* WARNING: Removing unreachable block (ram,0x36501d3b) */
/* WARNING: Removing unreachable block (ram,0x36501c0e) */
/* WARNING: Removing unreachable block (ram,0x36501bf0) */
/* WARNING: Removing unreachable block (ram,0x36501bcb) */
/* WARNING: Removing unreachable block (ram,0x36501b64) */
/* WARNING: Removing unreachable block (ram,0x36501b42) */
/* WARNING: Removing unreachable block (ram,0x36501aec) */

void FUN_36501ac0(uint *param_1,uint *param_2)

{
  uint *puVar1;
  undefined4 *puVar2;
  uint uVar3;
  HANDLE hProcess;
  HANDLE hThread;
  DWORD_PTR dwThreadAffinityMask;
  byte bVar4;
  char cVar5;
  longlong lVar6;
  uint uVar7;
  ulonglong uVar8;
  byte bVar9;
  byte *pbVar10;
  ulonglong uVar11;
  byte bVar12;
  byte bVar13;
  byte local_res8;
  DWORD_PTR local_res10;
  DWORD_PTR local_res18;
  HANDLE local_res20;
  uint local_f8;
  uint local_f4;
  uint local_f0;
  uint local_ec;
  undefined4 local_e8 [2];
  char local_e0 [4];
  undefined4 local_dc;
  byte local_d8 [128];
  undefined4 local_58;
  
  uVar7 = 1;
  local_res8 = 1;
  puVar1 = (uint *)cpuid_Version_info(1);
  local_f8 = *puVar1;
  local_f4 = puVar1[1];
  local_ec = puVar1[2];
  local_f0 = puVar1[3];
  if ((local_ec >> 0x1c & 1) == 0) goto LAB_36501c38;
  local_res8 = (byte)(local_f4 >> 0x10);
  local_e8 = (undefined4  [2])s_GenuineIntel_367616e8._0_8_;
  local_e0 = (char  [4])s_GenuineIntel_367616e8._8_4_;
  local_dc = CONCAT31(local_dc._1_3_,s_GenuineIntel_367616e8[0xc]);
  puVar2 = (undefined4 *)cpuid_basic_info(0);
  local_58 = *puVar2;
  if (((s_GenuineIntel_367616e8._0_4_ == puVar2[1]) && (s_GenuineIntel_367616e8._4_4_ == puVar2[2]))
     && (s_GenuineIntel_367616e8._8_4_ == puVar2[3])) {
    puVar1 = (uint *)cpuid_basic_info(0);
    local_f8 = *puVar1;
    local_f4 = puVar1[1];
    local_ec = puVar1[2];
    local_f0 = puVar1[3];
    if ((int)local_f8 < 4) goto LAB_36501c38;
    local_f8 = 4;
    local_f0 = 0;
    FUN_36614230(&local_f8);
    uVar7 = local_f8 >> 0x1a;
  }
  else {
    local_e8 = (undefined4  [2])s_AuthenticAMD_367616d8._0_8_;
    local_e0 = (char  [4])s_AuthenticAMD_367616d8._8_4_;
    local_dc = CONCAT31(local_dc._1_3_,s_AuthenticAMD_367616d8[0xc]);
    puVar2 = (undefined4 *)cpuid_basic_info(0);
    local_58 = *puVar2;
    if (((s_AuthenticAMD_367616d8._0_4_ != puVar2[1]) ||
        (s_AuthenticAMD_367616d8._4_4_ != puVar2[2])) ||
       (s_AuthenticAMD_367616d8._8_4_ != puVar2[3])) goto LAB_36501c38;
    puVar1 = (uint *)cpuid(0x80000000);
    local_f8 = *puVar1;
    local_f4 = puVar1[1];
    local_ec = puVar1[2];
    local_f0 = puVar1[3];
    if (local_f8 < 0x80000008) goto LAB_36501c38;
    puVar1 = (uint *)cpuid(0x80000008);
    local_f8 = *puVar1;
    local_f4 = puVar1[1];
    local_ec = puVar1[2];
    local_f0 = puVar1[3];
    if ((local_f0 & 0xf000) != 0) {
      uVar7 = 1 << ((byte)((int)local_f0 >> 0xc) & 0xf);
      goto LAB_36501c38;
    }
    uVar7 = local_f0 & 0xff;
  }
  uVar7 = uVar7 + 1;
LAB_36501c38:
  hProcess = GetCurrentProcess();
  local_res20 = hProcess;
  hThread = GetCurrentThread();
  local_d8[0x40] = 0;
  local_d8[0x41] = 0;
  local_d8[0x42] = 0;
  local_d8[0x43] = 0;
  local_d8[0x44] = 0;
  local_d8[0x45] = 0;
  local_d8[0x46] = 0;
  local_d8[0x47] = 0;
  local_d8[0x48] = 0;
  local_d8[0x49] = 0;
  local_d8[0x4a] = 0;
  local_d8[0x4b] = 0;
  local_d8[0x4c] = 0;
  local_d8[0x4d] = 0;
  local_d8[0x4e] = 0;
  local_d8[0x4f] = 0;
  local_d8[0x50] = 0;
  local_d8[0x51] = 0;
  local_d8[0x52] = 0;
  local_d8[0x53] = 0;
  local_d8[0x54] = 0;
  local_d8[0x55] = 0;
  local_d8[0x56] = 0;
  local_d8[0x57] = 0;
  local_d8[0x58] = 0;
  local_d8[0x59] = 0;
  local_d8[0x5a] = 0;
  local_d8[0x5b] = 0;
  local_d8[0x5c] = 0;
  local_d8[0x5d] = 0;
  local_d8[0x5e] = 0;
  local_d8[0x5f] = 0;
  local_d8[0x60] = 0;
  local_d8[0x61] = 0;
  local_d8[0x62] = 0;
  local_d8[99] = 0;
  local_d8[100] = 0;
  local_d8[0x65] = 0;
  local_d8[0x66] = 0;
  local_d8[0x67] = 0;
  local_d8[0x68] = 0;
  local_d8[0x69] = 0;
  local_d8[0x6a] = 0;
  local_d8[0x6b] = 0;
  local_d8[0x6c] = 0;
  local_d8[0x6d] = 0;
  local_d8[0x6e] = 0;
  local_d8[0x6f] = 0;
  local_d8[0x70] = 0;
  local_d8[0x71] = 0;
  local_d8[0x72] = 0;
  local_d8[0x73] = 0;
  local_d8[0x74] = 0;
  local_d8[0x75] = 0;
  local_d8[0x76] = 0;
  local_d8[0x77] = 0;
  local_d8[0x78] = 0;
  local_d8[0x79] = 0;
  local_d8[0x7a] = 0;
  local_d8[0x7b] = 0;
  local_d8[0x7c] = 0;
  local_d8[0x7d] = 0;
  local_d8[0x7e] = 0;
  local_d8[0x7f] = 0;
  bVar13 = 0;
  GetProcessAffinityMask(hProcess,&local_res18,&local_res10);
  if (local_res10 == 1) {
    local_d8[0x40] = 0;
    bVar13 = 1;
  }
  else {
    if (local_res18 != local_res10) {
      SetProcessAffinityMask(hProcess,local_res10);
    }
    dwThreadAffinityMask = 0;
    uVar8 = 1;
    uVar11 = local_res10;
    do {
      if (uVar11 < uVar8) break;
      if ((uVar11 & uVar8) != 0) {
        if (dwThreadAffinityMask == 0) {
          dwThreadAffinityMask = SetThreadAffinityMask(hThread,uVar8);
        }
        else {
          SetThreadAffinityMask(hThread,uVar8);
        }
        Sleep(0);
        puVar2 = (undefined4 *)cpuid_Version_info(1);
        local_dc = puVar2[2];
        local_e0 = (char  [4])puVar2[3];
        local_e8[0] = *puVar2;
        local_d8[(ulonglong)bVar13 + 0x40] = (byte)((uint)puVar2[1] >> 0x18);
        bVar13 = bVar13 + 1;
        uVar11 = local_res10;
      }
      uVar8 = uVar8 * 2;
    } while (uVar8 != 0);
    SetProcessAffinityMask(local_res20,local_res18);
    SetThreadAffinityMask(hThread,dwThreadAffinityMask);
    Sleep(0);
  }
  bVar9 = 8;
  bVar4 = 0x80;
  do {
    if (((char)((ulonglong)local_res8 / (ulonglong)(longlong)(int)(uVar7 & 0xff)) - 1U & bVar4) != 0
       ) break;
    bVar9 = bVar9 - 1;
    bVar4 = bVar4 >> 1;
  } while (bVar4 != 0);
  cVar5 = '\b';
  bVar4 = 0x80;
  do {
    if (((char)uVar7 - 1U & bVar4) != 0) break;
    cVar5 = cVar5 + -1;
    bVar4 = bVar4 >> 1;
  } while (bVar4 != 0);
  bVar12 = -1 << (bVar9 + cVar5 & 0x1f);
  *param_1 = 0;
  local_d8[0] = 0;
  local_d8[1] = 0;
  local_d8[2] = 0;
  local_d8[3] = 0;
  local_d8[4] = 0;
  local_d8[5] = 0;
  local_d8[6] = 0;
  local_d8[7] = 0;
  local_d8[8] = 0;
  bVar4 = -1 << (bVar9 & 0x1f) ^ bVar12;
  local_d8[9] = 0;
  local_d8[10] = 0;
  local_d8[0xb] = 0;
  local_d8[0xc] = 0;
  local_d8[0xd] = 0;
  local_d8[0xe] = 0;
  local_d8[0xf] = 0;
  local_d8[0x10] = 0;
  local_d8[0x11] = 0;
  local_d8[0x12] = 0;
  local_d8[0x13] = 0;
  local_d8[0x14] = 0;
  local_d8[0x15] = 0;
  local_d8[0x16] = 0;
  local_d8[0x17] = 0;
  local_d8[0x18] = 0;
  local_d8[0x19] = 0;
  local_d8[0x1a] = 0;
  local_d8[0x1b] = 0;
  local_d8[0x1c] = 0;
  local_d8[0x1d] = 0;
  local_d8[0x1e] = 0;
  local_d8[0x1f] = 0;
  local_d8[0x20] = 0;
  local_d8[0x21] = 0;
  local_d8[0x22] = 0;
  local_d8[0x23] = 0;
  local_d8[0x24] = 0;
  local_d8[0x25] = 0;
  local_d8[0x26] = 0;
  local_d8[0x27] = 0;
  local_d8[0x28] = 0;
  local_d8[0x29] = 0;
  local_d8[0x2a] = 0;
  local_d8[0x2b] = 0;
  local_d8[0x2c] = 0;
  local_d8[0x2d] = 0;
  local_d8[0x2e] = 0;
  local_d8[0x2f] = 0;
  local_d8[0x30] = 0;
  local_d8[0x31] = 0;
  local_d8[0x32] = 0;
  local_d8[0x33] = 0;
  local_d8[0x34] = 0;
  local_d8[0x35] = 0;
  local_d8[0x36] = 0;
  local_d8[0x37] = 0;
  local_d8[0x38] = 0;
  local_d8[0x39] = 0;
  local_d8[0x3a] = 0;
  local_d8[0x3b] = 0;
  local_d8[0x3c] = 0;
  local_d8[0x3d] = 0;
  local_d8[0x3e] = 0;
  local_d8[0x3f] = 0;
  uVar8 = (ulonglong)bVar13;
  if (bVar13 != 0) {
    pbVar10 = local_d8 + 0x40;
    uVar11 = uVar8;
    do {
      uVar7 = *param_1;
      uVar3 = 0;
      lVar6 = 0;
      if (uVar7 != 0) {
        do {
          if (local_d8[lVar6] == (byte)(((bVar4 | bVar12) & *pbVar10) >> (bVar9 & 0x1f))) break;
          uVar3 = uVar3 + 1;
          lVar6 = lVar6 + 1;
        } while (uVar3 < uVar7);
      }
      if (uVar3 == uVar7) {
        local_d8[lVar6] = ((bVar4 | bVar12) & *pbVar10) >> (bVar9 & 0x1f);
        *param_1 = uVar7 + 1;
      }
      pbVar10 = pbVar10 + 1;
      uVar11 = uVar11 - 1;
    } while (uVar11 != 0);
  }
  *param_2 = 0;
  local_d8[1] = 0;
  local_d8[2] = 0;
  local_d8[3] = 0;
  local_d8[4] = 0;
  local_d8[5] = 0;
  local_d8[6] = 0;
  local_d8[7] = 0;
  local_d8[8] = 0;
  local_d8[9] = 0;
  local_d8[10] = 0;
  local_d8[0xb] = 0;
  local_d8[0xc] = 0;
  local_d8[0xd] = 0;
  local_d8[0xe] = 0;
  local_d8[0xf] = 0;
  local_d8[0x10] = 0;
  local_d8[0x11] = 0;
  local_d8[0x12] = 0;
  local_d8[0x13] = 0;
  local_d8[0x14] = 0;
  local_d8[0x15] = 0;
  local_d8[0x16] = 0;
  local_d8[0x17] = 0;
  local_d8[0x18] = 0;
  local_d8[0x19] = 0;
  local_d8[0x1a] = 0;
  local_d8[0x1b] = 0;
  local_d8[0x1c] = 0;
  local_d8[0x1d] = 0;
  local_d8[0x1e] = 0;
  local_d8[0x1f] = 0;
  local_d8[0x20] = 0;
  local_d8[0x21] = 0;
  local_d8[0x22] = 0;
  local_d8[0x23] = 0;
  local_d8[0x24] = 0;
  local_d8[0x25] = 0;
  local_d8[0x26] = 0;
  local_d8[0x27] = 0;
  local_d8[0x28] = 0;
  local_d8[0x29] = 0;
  local_d8[0x2a] = 0;
  local_d8[0x2b] = 0;
  local_d8[0x2c] = 0;
  local_d8[0x2d] = 0;
  local_d8[0x2e] = 0;
  local_d8[0x2f] = 0;
  local_d8[0x30] = 0;
  local_d8[0x31] = 0;
  local_d8[0x32] = 0;
  local_d8[0x33] = 0;
  local_d8[0x34] = 0;
  local_d8[0x35] = 0;
  local_d8[0x36] = 0;
  local_d8[0x37] = 0;
  local_d8[0x38] = 0;
  local_d8[0x39] = 0;
  local_d8[0x3a] = 0;
  local_d8[0x3b] = 0;
  local_d8[0x3c] = 0;
  local_d8[0x3d] = 0;
  local_d8[0x3e] = 0;
  local_d8[0x3f] = 0;
  local_d8[0] = 0;
  if (bVar13 != 0) {
    pbVar10 = local_d8 + 0x40;
    uVar11 = 0;
    do {
      if ((local_res18 >> (uVar11 & 0x3f) & 1) != 0) {
        uVar7 = *param_2;
        uVar3 = 0;
        lVar6 = 0;
        if (uVar7 != 0) {
          do {
            if (local_d8[lVar6] == (byte)(((bVar4 | bVar12) & *pbVar10) >> (bVar9 & 0x1f))) break;
            uVar3 = uVar3 + 1;
            lVar6 = lVar6 + 1;
          } while (uVar3 < uVar7);
        }
        if (uVar3 == uVar7) {
          local_d8[lVar6] = ((bVar4 | bVar12) & *pbVar10) >> (bVar9 & 0x1f);
          *param_2 = uVar7 + 1;
        }
      }
      uVar11 = uVar11 + 1;
      pbVar10 = pbVar10 + 1;
      uVar8 = uVar8 - 1;
    } while (uVar8 != 0);
  }
  return;
}


// ==== 36501f70 FUN_36501f70 size=368 ====

char FUN_36501f70(void)

{
  char cVar1;
  int iVar2;
  HMODULE pHVar3;
  FARPROC pFVar4;
  INT_PTR IVar5;
  char cVar6;
  longlong *local_res8;
  longlong *local_res10;
  longlong *local_res18 [2];
  
  cVar1 = FUN_365019c0();
  if (cVar1 == '\0') {
    return '\0';
  }
  pHVar3 = LoadLibraryA("dxgi.dll");
  pFVar4 = GetProcAddress(pHVar3,"CreateDXGIFactory");
  cVar6 = '\0';
  cVar1 = '\0';
  local_res10 = (longlong *)0x0;
  if (pFVar4 != (FARPROC)0x0) {
    IVar5 = (*pFVar4)(&DAT_36761bd0,&local_res10);
    if (-1 < (int)IVar5) {
      pHVar3 = LoadLibraryA("d3d10.dll");
      pFVar4 = GetProcAddress(pHVar3,"D3D10CreateDevice");
      if (pFVar4 != (FARPROC)0x0) {
        local_res8 = (longlong *)0x0;
        iVar2 = (**(code **)(*local_res10 + 0x38))(local_res10,0,&local_res8);
        while (iVar2 != -0x7785fffe) {
          if (local_res8 != (longlong *)0x0) {
            local_res18[0] = (longlong *)0x0;
            IVar5 = (*pFVar4)(local_res8,0,0,0,0x1d,local_res18);
            cVar1 = cVar6;
            if (-1 < (int)IVar5) {
              cVar1 = '\x01';
            }
            if (local_res18[0] != (longlong *)0x0) {
              (**(code **)(*local_res18[0] + 0x10))();
              local_res18[0] = (longlong *)0x0;
            }
            if (local_res8 != (longlong *)0x0) {
              (**(code **)(*local_res8 + 0x10))();
              local_res8 = (longlong *)0x0;
            }
            cVar6 = cVar1;
            if (cVar1 != '\0') break;
          }
          iVar2 = (**(code **)(*local_res10 + 0x38))();
        }
      }
    }
    if (local_res10 != (longlong *)0x0) {
      (**(code **)(*local_res10 + 0x10))();
    }
  }
  return cVar1;
}


// ==== 365020e0 FUN_365020e0 size=585 ====

void FUN_365020e0(char *param_1,size_t param_2,undefined4 *param_3,undefined4 *param_4,
                 undefined4 *param_5,undefined1 *param_6)

{
  int iVar1;
  HMODULE pHVar2;
  FARPROC pFVar3;
  longlong *plVar4;
  undefined1 uVar5;
  undefined4 local_res8 [2];
  longlong *local_5c8;
  longlong *local_5c0;
  undefined4 local_5b8;
  undefined4 local_5b4;
  undefined4 local_5b0;
  undefined4 local_5ac;
  undefined1 local_5a8 [196];
  uint local_4e4;
  uint local_4dc;
  undefined1 local_478 [512];
  undefined1 local_278 [552];
  undefined4 local_50;
  undefined4 local_4c;
  
  if (param_1 != (char *)0x0) {
    *param_1 = '\0';
  }
  *param_3 = 0;
  *param_4 = 0;
  *param_6 = 0;
  pHVar2 = LoadLibraryA("d3d9.dll");
  pFVar3 = GetProcAddress(pHVar2,"Direct3DCreate9");
  if ((pFVar3 != (FARPROC)0x0) && (plVar4 = (longlong *)(*pFVar3)(0x20), plVar4 != (longlong *)0x0))
  {
    iVar1 = (**(code **)(*plVar4 + 0x28))(plVar4,0,0,local_478);
    if (-1 < iVar1) {
      if ((param_1 != (char *)0x0) &&
         ((iVar1 = _snprintf(param_1,param_2,"%s",local_278), (longlong)iVar1 == param_2 ||
          (iVar1 < 0)))) {
        param_1[param_2 - 1] = '\0';
      }
      *param_3 = local_50;
      *param_4 = local_4c;
    }
    uVar5 = 1;
    iVar1 = (**(code **)(*plVar4 + 0x70))(plVar4,0,1,local_5a8);
    if (-1 < iVar1) {
      if (((local_4e4 & 0xff00) < 0x200) || ((local_4dc & 0xff00) < 0x200)) {
        uVar5 = 0;
      }
      *param_6 = uVar5;
    }
    (**(code **)(*plVar4 + 0x10))(plVar4);
  }
  *param_5 = 0;
  pHVar2 = LoadLibraryA("ddraw.dll");
  pFVar3 = GetProcAddress(pHVar2,"DirectDrawCreate");
  local_5c0 = (longlong *)0x0;
  if ((pFVar3 != (FARPROC)0x0) && ((*pFVar3)(0,&local_5c0,0), local_5c0 != (longlong *)0x0)) {
    local_5c8 = (longlong *)0x0;
    iVar1 = (**(code **)*local_5c0)(local_5c0,&DAT_36751c98,&local_5c8);
    if ((-1 < iVar1) && (local_5c8 != (longlong *)0x0)) {
      local_res8[0] = 0;
      local_5b8 = 0x10000000;
      local_5b4 = 0;
      local_5b0 = 0;
      local_5ac = 0;
      (**(code **)(*local_5c8 + 0xb8))(local_5c8,&local_5b8,local_res8,0);
      if (local_5c8 != (longlong *)0x0) {
        (**(code **)(*local_5c8 + 0x10))();
        local_5c8 = (longlong *)0x0;
      }
      *param_5 = local_res8[0];
    }
    if (local_5c0 != (longlong *)0x0) {
      (**(code **)(*local_5c0 + 0x10))();
    }
  }
  return;
}


// ==== 36502330 FUN_36502330 size=962 ====

/* WARNING: Restarted to delay deadcode elimination for space: register */

undefined8 * FUN_36502330(undefined8 *param_1)

{
  longlong *plVar1;
  int iVar2;
  longlong lVar3;
  longlong lVar4;
  undefined8 *puVar5;
  undefined8 *puVar6;
  ulonglong uVar7;
  undefined8 *puVar8;
  bool bVar9;
  uint local_res8 [2];
  uint local_res10;
  undefined4 local_res18;
  uint local_res20;
  uint uStackX_24;
  undefined8 local_618;
  undefined4 local_610;
  undefined8 local_608;
  undefined8 local_600;
  undefined8 local_5f8;
  undefined8 local_5f0;
  char local_5e8 [128];
  undefined1 local_568 [36];
  undefined1 local_544 [268];
  char local_438 [1024];
  
  local_608 = 0;
  local_600 = 0;
  local_5f8 = 0;
  local_5f0 = 0;
  *param_1 = 0;
  param_1[4] = 0;
  *(undefined1 *)(param_1 + 5) = (undefined1)local_res8[0];
  lVar3 = DAT_367b66d0;
  *(undefined1 *)param_1 = 0;
  param_1[1] = 0;
  param_1[2] = param_1;
  param_1[3] = param_1;
  plVar1 = *(longlong **)(lVar3 + 0x80);
  lVar3 = (**(code **)(*plVar1 + 0x140))(plVar1,"config/gpu/*.txt",local_568,0);
  if (lVar3 != -1) {
    do {
      _snprintf(local_5e8,0x80,"config/gpu/%s",local_544);
      lVar4 = (**(code **)(*plVar1 + 0x88))(plVar1,local_5e8,&DAT_367618d8,0);
      if (lVar4 != 0) {
        iVar2 = (**(code **)(*plVar1 + 0x110))(plVar1,lVar4);
        while (iVar2 == 0) {
          local_438[0] = '\0';
          iVar2 = (**(code **)(*plVar1 + 0xc0))(plVar1,lVar4);
          uVar7 = 0;
          while ((((iVar2 != -1 && (uVar7 < 0x3ff)) && (iVar2 != 0xd)) && (iVar2 != 10))) {
            local_438[uVar7] = (char)iVar2;
            uVar7 = uVar7 + 1;
            iVar2 = (**(code **)(*plVar1 + 0xc0))(plVar1,lVar4);
          }
          local_438[uVar7] = '\0';
          if (iVar2 == -1) {
LAB_365024de:
            if (iVar2 == 0xd) goto LAB_365024e3;
          }
          else {
            if (iVar2 != 0xd) {
              if (iVar2 != 10) {
                iVar2 = (**(code **)(*plVar1 + 0xc0))(plVar1,lVar4);
                while (iVar2 != -1) {
                  if (iVar2 == 0xd) goto LAB_365024e3;
                  if (iVar2 == 10) break;
                  iVar2 = (**(code **)(*plVar1 + 0xc0))(plVar1,lVar4);
                }
              }
              goto LAB_365024de;
            }
LAB_365024e3:
            iVar2 = (**(code **)(*plVar1 + 0xc0))(plVar1,lVar4);
            if ((iVar2 != -1) && (iVar2 != 10)) {
              (**(code **)(*plVar1 + 0xd0))(plVar1,iVar2,lVar4);
            }
          }
          if (((2 < uVar7) && (local_438[0] != '/')) && (local_438[1] != '/')) {
            local_res8[0] = 0;
            local_res10 = 0;
            local_res18 = 0;
            iVar2 = _snscanf(local_438,0x400,"%x,%x,%d",local_res8);
            if (iVar2 == 3) {
              puVar5 = (undefined8 *)param_1[1];
              puVar8 = param_1;
              if ((undefined8 *)param_1[1] != (undefined8 *)0x0) {
                do {
                  if (*(uint *)(puVar5 + 4) == local_res8[0]) {
                    bVar9 = *(uint *)((longlong)puVar5 + 0x24) < local_res10;
                  }
                  else {
                    bVar9 = *(uint *)(puVar5 + 4) < local_res8[0];
                  }
                  if (bVar9) {
                    puVar6 = (undefined8 *)puVar5[3];
                  }
                  else {
                    puVar6 = (undefined8 *)puVar5[2];
                    puVar8 = puVar5;
                  }
                  puVar5 = puVar6;
                } while (puVar6 != (undefined8 *)0x0);
                if (puVar8 != param_1) {
                  if (local_res8[0] == *(uint *)(puVar8 + 4)) {
                    bVar9 = local_res10 < *(uint *)((longlong)puVar8 + 0x24);
                  }
                  else {
                    bVar9 = local_res8[0] < *(uint *)(puVar8 + 4);
                  }
                  if (!bVar9) {
                    FUN_365016e0(7,1,"%s line %d contains a multiple defined GPU rating!",local_5e8)
                    ;
                    goto LAB_36502674;
                  }
                }
              }
              local_res20 = local_res8[0];
              uStackX_24 = local_res10;
              local_618 = CONCAT44(local_res10,local_res8[0]);
              local_610 = local_res18;
              FUN_365032a0(param_1,&local_608,&local_618);
            }
            else {
              FUN_365016e0(7,1,"%s line %d contains incomplete GPU rating!",local_5e8);
            }
          }
LAB_36502674:
          iVar2 = (**(code **)(*plVar1 + 0x110))(plVar1,lVar4);
        }
        (**(code **)(*plVar1 + 0x108))(plVar1,lVar4);
      }
      iVar2 = (**(code **)(*plVar1 + 0x148))(plVar1,lVar3,local_568);
    } while (iVar2 == 0);
    (**(code **)(*plVar1 + 0x150))(plVar1,lVar3);
  }
  return param_1;
}


// ==== 36502700 FUN_36502700 size=273 ====

undefined4 FUN_36502700(uint param_1,uint param_2)

{
  undefined8 *puVar1;
  undefined8 *puVar2;
  undefined4 uVar3;
  undefined8 *puVar4;
  bool bVar5;
  undefined8 local_38;
  undefined8 *local_30;
  longlong local_18;
  
  FUN_36502330(&local_38);
  puVar4 = &local_38;
  puVar1 = local_30;
  if (local_30 != (undefined8 *)0x0) {
    do {
      bVar5 = *(uint *)(puVar1 + 4) < param_1;
      if (*(uint *)(puVar1 + 4) == param_1) {
        bVar5 = *(uint *)((longlong)puVar1 + 0x24) < param_2;
      }
      if (bVar5) {
        puVar2 = (undefined8 *)puVar1[3];
      }
      else {
        puVar2 = (undefined8 *)puVar1[2];
        puVar4 = puVar1;
      }
      puVar1 = puVar2;
    } while (puVar2 != (undefined8 *)0x0);
    if (puVar4 != &local_38) {
      bVar5 = param_1 < *(uint *)(puVar4 + 4);
      if (param_1 == *(uint *)(puVar4 + 4)) {
        bVar5 = param_2 < *(uint *)((longlong)puVar4 + 0x24);
      }
      if (!bVar5) {
        uVar3 = *(undefined4 *)(puVar4 + 5);
        goto LAB_3650277a;
      }
    }
  }
  uVar3 = 0;
LAB_3650277a:
  puVar4 = local_30;
  if (local_18 != 0) {
    while (puVar4 != (undefined8 *)0x0) {
      FUN_365b53d0(&local_38,puVar4[3]);
      do {
        LOCK();
        bVar5 = DAT_367b4f98 == 0;
        if (bVar5) {
          DAT_367b4f98 = 0x10000;
        }
        UNLOCK();
      } while (!bVar5);
      *puVar4 = CONCAT44(DAT_367b4e20._4_4_,(undefined4)DAT_367b4e20);
      DAT_367b4e20._0_4_ = SUB84(puVar4,0);
      DAT_367b4f94 = DAT_367b4f94 + 0x30;
      DAT_367b4f18 = DAT_367b4f18 + 1;
      LOCK();
      DAT_367b4f98 = DAT_367b4f98 + -0x10000;
      UNLOCK();
      puVar4 = (undefined8 *)puVar4[2];
    }
  }
  return uVar3;
}


// ==== 36502820 FUN_36502820 size=2184 ====

/* WARNING: Removing unreachable block (ram,0x36502982) */
/* WARNING: Removing unreachable block (ram,0x36502965) */
/* WARNING: Removing unreachable block (ram,0x3650294e) */
/* WARNING: Removing unreachable block (ram,0x36502928) */

void FUN_36502820(longlong *param_1)

{
  longlong *plVar1;
  uint *puVar2;
  undefined4 *puVar3;
  double dVar4;
  char *pcVar5;
  char *pcVar6;
  float fVar7;
  uint uVar8;
  char cVar9;
  char cVar10;
  int iVar11;
  BOOL nPriority;
  HMODULE pHVar12;
  FARPROC pFVar13;
  INT_PTR IVar14;
  ulonglong *puVar15;
  HANDLE pvVar16;
  ulonglong *puVar17;
  longlong lVar18;
  double *pdVar19;
  undefined8 *puVar20;
  undefined8 *puVar21;
  int *piVar22;
  int iVar23;
  ulonglong uVar24;
  char *pcVar25;
  char *pcVar26;
  undefined *puVar27;
  undefined8 *puVar28;
  uint uVar29;
  undefined *puVar30;
  int iVar31;
  char *pcVar32;
  ulonglong uVar33;
  uint uVar34;
  bool bVar35;
  float fVar36;
  float fVar37;
  double dVar38;
  undefined4 uVar39;
  undefined4 uVar40;
  char local_res10 [8];
  undefined1 local_res18 [8];
  undefined1 local_res20 [8];
  uint local_3a8;
  int local_3a4;
  uint local_3a0;
  int local_39c;
  uint local_398;
  uint local_394;
  uint local_390;
  int local_38c;
  int local_388 [2];
  uint local_380;
  uint local_37c;
  uint local_378;
  uint local_374;
  uint local_370;
  uint local_36c;
  uint local_368;
  uint local_364;
  undefined4 local_360;
  undefined4 local_35c;
  undefined4 local_358;
  undefined4 local_354;
  uint local_350;
  uint local_34c;
  uint local_348;
  uint local_344;
  undefined1 local_340;
  undefined8 local_338;
  undefined8 *local_330;
  undefined8 *local_328;
  undefined8 *local_320;
  longlong local_318;
  ulonglong local_308;
  longlong local_300;
  ULONG_PTR local_2f8;
  _MEMORYSTATUS local_2f0;
  undefined4 local_2b8 [2];
  ulonglong local_2b0;
  char acStack_279 [512];
  undefined1 local_79;
  
  FUN_36501770("Running machine spec auto detect (%d bit)...",0x40);
  local_39c = 0;
  local_res18[0] = 0;
  FUN_365017c0(&local_39c,local_res18,acStack_279 + 1,0x200);
  FUN_36501770(&DAT_36761988,acStack_279 + 1);
  pHVar12 = GetModuleHandleA("kernel32");
  pFVar13 = GetProcAddress(pHVar12,"GlobalMemoryStatusEx");
  if (pFVar13 == (FARPROC)0x0) {
    local_2f0.dwLength = 0x38;
    GlobalMemoryStatus(&local_2f0);
    uVar33 = local_2f0.dwTotalPhys;
  }
  else {
    local_2b8[0] = 0x40;
    IVar14 = (*pFVar13)(local_2b8);
    uVar33 = 0;
    if ((int)IVar14 != 0) {
      uVar33 = local_2b0;
    }
  }
  FUN_36501770("- System memory");
  FUN_36501770("--- %d MB",uVar33 >> 0x14);
  puVar2 = (uint *)cpuid(0x80000000);
  local_380 = *puVar2;
  local_37c = puVar2[1];
  local_374 = puVar2[2];
  local_378 = puVar2[3];
  if (local_380 < 0x80000004) {
    local_370 = local_370 & 0xffffff00;
  }
  else {
    local_340 = 0;
    puVar2 = (uint *)cpuid_brand_part1_info(0x80000002);
    local_370 = *puVar2;
    local_36c = puVar2[1];
    local_364 = puVar2[2];
    local_368 = puVar2[3];
    puVar3 = (undefined4 *)cpuid_brand_part2_info(0x80000003);
    local_360 = *puVar3;
    local_35c = puVar3[1];
    local_354 = puVar3[2];
    local_358 = puVar3[3];
    puVar2 = (uint *)cpuid_brand_part3_info(0x80000004);
    local_380 = *puVar2;
    local_37c = puVar2[1];
    local_374 = puVar2[2];
    local_378 = puVar2[3];
    local_350 = local_380;
    local_34c = local_37c;
    local_348 = local_378;
    local_344 = local_374;
  }
  iVar11 = _snprintf(acStack_279 + 1,0x200,(char *)&local_370);
  if ((iVar11 == 0x200) || (iVar11 < 0)) {
    local_79 = 0;
  }
  uVar24 = 0xffffffffffffffff;
  pcVar25 = acStack_279;
  do {
    pcVar25 = pcVar25 + 1;
    if (uVar24 == 0) break;
    uVar24 = uVar24 - 1;
  } while (*pcVar25 != '\0');
  pcVar32 = (char *)0x0;
  pcVar25 = (char *)(~uVar24 - 1);
  bVar35 = true;
  if (pcVar25 != (char *)0x0) {
    do {
      if (((acStack_279 + 1)[(longlong)pcVar32] == ' ') && (bVar35)) {
        pcVar5 = pcVar25;
        for (pcVar26 = acStack_279 + 1 + (longlong)pcVar32 + (1 - (longlong)(acStack_279 + 1));
            (pcVar5 = pcVar5 + -1, pcVar26 < pcVar25 &&
            ((acStack_279 + 1)[(longlong)pcVar26] == ' ')); pcVar26 = pcVar26 + 1) {
        }
        pcVar6 = acStack_279 + 1 + (longlong)pcVar32;
        for (; pcVar26 < pcVar25 + 1; pcVar26 = pcVar26 + 1) {
          *pcVar6 = (acStack_279 + 1)[(longlong)pcVar26];
          pcVar6 = pcVar6 + 1;
        }
        bVar35 = false;
        pcVar25 = pcVar5;
      }
      else {
        bVar35 = (acStack_279 + 1)[(longlong)pcVar32] == ' ';
      }
      pcVar32 = pcVar32 + 1;
    } while (pcVar32 < pcVar25);
    if ((pcVar25 != (char *)0x0) && (acStack_279[(longlong)pcVar25] == ' ')) {
      acStack_279[(longlong)pcVar25] = '\0';
    }
  }
  FUN_36501770(&DAT_36761988,acStack_279 + 1);
  uVar29 = 0;
  iVar11 = 0;
  local_3a4 = 0;
  local_3a0 = 0;
  pHVar12 = GetModuleHandleA("kernel32");
  pFVar13 = GetProcAddress(pHVar12,"GetLogicalProcessorInformation");
  if ((pFVar13 == (FARPROC)0x0) || (cVar9 = FUN_365019c0(), cVar9 == '\0')) {
LAB_36502bfa:
    FUN_36501ac0(&local_3a4,&local_3a0);
    uVar29 = local_3a0;
    iVar11 = local_3a4;
  }
  else {
    local_3a8 = 0;
    (*pFVar13)(0,&local_3a8);
    uVar24 = (ulonglong)local_3a8;
    if (DAT_367b66f4 == 0) {
      FUN_36522420();
    }
    puVar15 = (ulonglong *)(*DAT_367b66f8)(uVar24,&local_300);
    DAT_367b66e8 = DAT_367b66e8 + uVar24;
    DAT_367b66d8 = DAT_367b66d8 + local_300;
    DAT_367b66f0 = DAT_367b66f0 + 1;
    if ((puVar15 != (ulonglong *)0x0) && (IVar14 = (*pFVar13)(puVar15,&local_3a8), (int)IVar14 != 0)
       ) {
      pvVar16 = GetCurrentProcess();
      GetProcessAffinityMask(pvVar16,&local_308,&local_2f8);
      if (local_3a8 >> 5 != 0) {
        uVar24 = (ulonglong)(local_3a8 >> 5);
        puVar17 = puVar15;
        do {
          if (((int)puVar17[1] == 0) && (iVar11 = iVar11 + 1, (*puVar17 & local_308) != 0)) {
            uVar29 = uVar29 + 1;
          }
          puVar17 = puVar17 + 4;
          uVar24 = uVar24 - 1;
        } while (uVar24 != 0);
        local_3a4 = iVar11;
        local_3a0 = uVar29;
      }
    }
    if (DAT_367b66f4 == 0) {
      FUN_36522420();
    }
    if (puVar15 != (ulonglong *)0x0) {
      lVar18 = (*DAT_367b6710)(puVar15);
      DAT_367b66e0 = DAT_367b66e0 + lVar18;
    }
    if (iVar11 == 0) goto LAB_36502bfa;
  }
  FUN_36501770("--- Number of available cores: %d (out of %d)",uVar29,iVar11);
  dVar4 = DAT_3677a770;
  pvVar16 = GetCurrentThread();
  nPriority = SetThreadPriority(pvVar16,0xf);
  fVar7 = DAT_3677a5d0;
  lVar18 = 3;
  do {
    fVar36 = (float)(**(code **)(**(longlong **)(DAT_367b66d0 + 0x28) + 0x28))();
    FUN_36501000(local_res20);
    fVar37 = (float)(**(code **)(**(longlong **)(DAT_367b66d0 + 0x28) + 0x28))();
    fVar36 = (fVar37 - fVar36) * fVar7;
    if ((double)fVar36 < dVar4) {
      dVar4 = (double)fVar36;
    }
    lVar18 = lVar18 + -1;
  } while (lVar18 != 0);
  pvVar16 = GetCurrentThread();
  SetThreadPriority(pvVar16,nPriority);
  uVar39 = (undefined4)DAT_3677a550;
  uVar40 = (undefined4)((ulonglong)DAT_3677a550 >> 0x20);
  if (1 < uVar29) {
    uVar39 = (undefined4)DAT_3677a768;
    uVar40 = (undefined4)((ulonglong)DAT_3677a768 >> 0x20);
  }
  dVar38 = (double)CONCAT44(uVar40,uVar39);
  if (2 < uVar29) {
    dVar38 = pow(DAT_3677a760,(double)(uVar29 - 2));
    dVar38 = (double)CONCAT44(uVar40,uVar39) * dVar38;
  }
  uVar29 = 0;
  pdVar19 = (double *)(&DAT_367619e0 + (longlong)(int)(uint)(local_39c == 4) * 0x30);
  do {
    if (dVar38 * dVar4 < *pdVar19) break;
    uVar29 = uVar29 + 1;
    pdVar19 = pdVar19 + 2;
  } while (uVar29 < 2);
  iVar11 = *(int *)(&DAT_367619e8 +
                   ((longlong)(int)(uint)(local_39c == 4) * 3 + (longlong)(int)uVar29) * 0x10);
  FUN_36501770("--- Benchmark");
  FUN_36501770("----- Best time after %d runs: %.2f ms",3,dVar4);
  FUN_36501770("----- Time multiplier: %.2f",dVar38);
  FUN_36501770("----- Final time: %.2f ms",dVar38 * dVar4);
  FUN_36501770("--- Rating: CPU class %d",iVar11);
  local_398 = 0;
  local_390 = 0;
  local_394 = 0;
  local_res10[0] = '\0';
  FUN_365020e0(acStack_279 + 1,0x200,&local_398,&local_390,&local_394,local_res10);
  cVar10 = FUN_36501f70();
  uVar8 = local_390;
  uVar29 = local_398;
  FUN_36501770("- %s (vendor = 0x%.4x, device = 0x%.4x)",acStack_279 + 1,local_398,local_390);
  uVar34 = local_394 >> 0x14;
  FUN_36501770("--- Video memory: %d MB",uVar34);
  cVar9 = local_res10[0];
  puVar30 = &DAT_36761b1c;
  puVar27 = &DAT_36761b1c;
  if (local_res10[0] == '\x01') {
    puVar27 = &DAT_36761b18;
  }
  FUN_36501770("--- Minimum SM 2.0 support: %s",puVar27);
  if (cVar10 == '\x01') {
    puVar30 = &DAT_36761b18;
  }
  FUN_36501770("--- DX10 supported: %s",puVar30);
  FUN_36502330(&local_338);
  puVar28 = &local_338;
  puVar20 = local_330;
  if (local_330 != (undefined8 *)0x0) {
    do {
      bVar35 = *(uint *)(puVar20 + 4) < uVar29;
      if (*(uint *)(puVar20 + 4) == uVar29) {
        bVar35 = *(uint *)((longlong)puVar20 + 0x24) < uVar8;
      }
      if (bVar35) {
        puVar21 = (undefined8 *)puVar20[3];
      }
      else {
        puVar21 = (undefined8 *)puVar20[2];
        puVar28 = puVar20;
      }
      puVar20 = puVar21;
    } while (puVar21 != (undefined8 *)0x0);
    if (puVar28 != &local_338) {
      bVar35 = uVar29 < *(uint *)(puVar28 + 4);
      if (uVar29 == *(uint *)(puVar28 + 4)) {
        bVar35 = uVar8 < *(uint *)((longlong)puVar28 + 0x24);
      }
      if (!bVar35) {
        iVar31 = *(int *)(puVar28 + 5);
        goto LAB_36502ed9;
      }
    }
  }
  iVar31 = 0;
LAB_36502ed9:
  if (local_318 != 0) {
    puVar28 = local_330;
    if (local_330 != (undefined8 *)0x0) {
      do {
        FUN_365b53d0(&local_338,puVar28[3]);
        plVar1 = puVar28 + 2;
        do {
          LOCK();
          bVar35 = DAT_367b4f98 == 0;
          if (bVar35) {
            DAT_367b4f98 = 0x10000;
          }
          UNLOCK();
        } while (!bVar35);
        *puVar28 = CONCAT44(DAT_367b4e20._4_4_,(undefined4)DAT_367b4e20);
        DAT_367b4e20._0_4_ = SUB84(puVar28,0);
        DAT_367b4f94 = DAT_367b4f94 + 0x30;
        DAT_367b4f18 = DAT_367b4f18 + 1;
        LOCK();
        DAT_367b4f98 = DAT_367b4f98 + -0x10000;
        UNLOCK();
        puVar28 = (undefined8 *)*plVar1;
      } while ((undefined8 *)*plVar1 != (undefined8 *)0x0);
      cVar9 = local_res10[0];
    }
    local_328 = &local_338;
    local_330 = (undefined8 *)0x0;
    local_318 = 0;
    local_320 = &local_338;
  }
  if (iVar31 < 1) {
    FUN_36501770("--- Rating: GPU not rated yet!");
    iVar31 = 1;
    if (cVar9 != '\0') {
      iVar31 = 3;
    }
  }
  else {
    FUN_36501770("--- Rating: GPU class %d",iVar31);
  }
  local_388[0] = (**(code **)(*param_1 + 0x318))(param_1);
  iVar23 = 2;
  if (0x665 < (uint)(uVar33 >> 0x14)) {
    iVar23 = 3;
  }
  if (iVar23 < iVar11) {
    iVar11 = iVar23;
  }
  if ((uVar34 < 0x199) && (2 < iVar31)) {
    iVar31 = 2;
  }
  local_38c = 4;
  if ((iVar11 < 3) || (iVar31 < 4)) {
    if (iVar11 < iVar31) {
      iVar31 = iVar11;
    }
    local_38c = iVar31;
  }
  piVar22 = local_388;
  if (local_38c <= local_388[0]) {
    piVar22 = &local_38c;
  }
  iVar11 = *piVar22;
  FUN_36501770("- Final rating: Machine class %d",iVar11);
  (**(code **)(*(longlong *)param_1[0x173] + 0x20))((longlong *)param_1[0x173],iVar11);
  return;
}


// ==== 365030b0 FUN_365030b0 size=220 ====

void FUN_365030b0(undefined8 *param_1,ulonglong param_2)

{
  longlong lVar1;
  int iVar2;
  ulonglong uVar3;
  bool bVar4;
  
  if (param_2 < 0x201) {
    do {
      LOCK();
      bVar4 = DAT_367b4f98 == 0;
      if (bVar4) {
        DAT_367b4f98 = 0x10000;
      }
      UNLOCK();
    } while (!bVar4);
    uVar3 = param_2 - 1 >> 4;
    iVar2 = (int)uVar3;
    *param_1 = (&DAT_367b4e10)[iVar2];
    *(int *)(&DAT_367b4e10 + iVar2) = (int)param_1;
    DAT_367b4f90 = (int)param_2 + iVar2 * -0x10 + -0x10 + DAT_367b4f90;
    DAT_367b4f94 = (iVar2 + 1) * 0x10 + DAT_367b4f94;
    (&DAT_367b4f10)[uVar3] = (&DAT_367b4f10)[uVar3] + 1;
    LOCK();
    DAT_367b4f98 = DAT_367b4f98 + -0x10000;
    UNLOCK();
  }
  else {
    if (DAT_367b66f4 == 0) {
      FUN_36522420();
    }
    if (param_1 != (undefined8 *)0x0) {
      lVar1 = (*DAT_367b6710)(param_1);
      DAT_367b66e0 = DAT_367b66e0 + lVar1;
      return;
    }
  }
  return;
}


// ==== 36503190 FUN_36503190 size=265 ====

undefined4 * FUN_36503190(ulonglong param_1)

{
  undefined4 *puVar1;
  int iVar2;
  ulonglong uVar3;
  bool bVar4;
  longlong local_res8;
  
  if (0x200 < param_1) {
    if (DAT_367b66f4 == 0) {
      FUN_36522420();
    }
    puVar1 = (undefined4 *)(*DAT_367b66f8)(param_1,&local_res8);
    DAT_367b66e8 = DAT_367b66e8 + param_1;
    DAT_367b66d8 = DAT_367b66d8 + local_res8;
    DAT_367b66f0 = DAT_367b66f0 + 1;
    return puVar1;
  }
  do {
    LOCK();
    bVar4 = DAT_367b4f98 == 0;
    if (bVar4) {
      DAT_367b4f98 = 0x10000;
    }
    UNLOCK();
  } while (!bVar4);
  uVar3 = param_1 - 1 >> 4;
  iVar2 = (int)uVar3;
  puVar1 = (undefined4 *)(&DAT_367b4e10)[iVar2];
  if (puVar1 == (undefined4 *)0x0) {
    puVar1 = (undefined4 *)FUN_36503550(param_1);
  }
  else {
    *(undefined4 *)(&DAT_367b4e10 + iVar2) = *puVar1;
  }
  DAT_367b4f90 = ((iVar2 + 1) * 0x10 - (int)param_1) + DAT_367b4f90;
  DAT_367b4f94 = iVar2 * -0x10 + -0x10 + DAT_367b4f94;
  (&DAT_367b4f10)[uVar3] = (&DAT_367b4f10)[uVar3] + -1;
  LOCK();
  DAT_367b4f98 = DAT_367b4f98 + -0x10000;
  UNLOCK();
  return puVar1;
}


// ==== 36614820 entry size=61 ====

void entry(undefined8 param_1,int param_2,undefined8 param_3)

{
  if (param_2 == 1) {
    FUN_36614b40();
  }
  FUN_36614690(param_1,param_2,param_3);
  return;
}


// ==== 3674fa96 RtlLookupFunctionEntry size=6 ====

PRUNTIME_FUNCTION __stdcall
RtlLookupFunctionEntry(DWORD64 ControlPc,PDWORD64 ImageBase,PUNWIND_HISTORY_TABLE HistoryTable)

{
  PRUNTIME_FUNCTION p_Var1;
  
                    /* WARNING: Could not recover jumptable at 0x3674fa96. Too many branches */
                    /* WARNING: Treating indirect jump as call */
  p_Var1 = RtlLookupFunctionEntry(ControlPc,ImageBase,HistoryTable);
  return p_Var1;
}


