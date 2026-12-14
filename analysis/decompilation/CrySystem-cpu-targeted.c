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


// ==== 3650a7e0 FUN_3650a7e0 size=1316 ====

void FUN_3650a7e0(DWORD *param_1)

{
  double dVar1;
  uint uVar2;
  HANDLE pvVar3;
  HMODULE pHVar4;
  FARPROC pFVar5;
  FARPROC pFVar6;
  FARPROC pFVar7;
  INT_PTR IVar8;
  ulonglong *puVar9;
  ulonglong *puVar10;
  longlong lVar11;
  DWORD *pDVar12;
  ulonglong uVar13;
  DWORD DVar14;
  ulonglong uVar15;
  int iVar16;
  DWORD DVar17;
  undefined8 uVar18;
  byte bVar19;
  int iVar20;
  uint local_res8 [2];
  DWORD local_res10 [2];
  DWORD local_res18 [2];
  ULONG_PTR local_res20;
  longlong local_138;
  ulonglong local_130;
  ULONG_PTR local_128;
  ULONG_PTR local_120;
  undefined4 local_118;
  undefined4 local_114;
  undefined4 local_110;
  undefined2 local_84;
  undefined2 local_82;
  _SYSTEM_INFO local_78;
  
  *param_1 = 1;
  iVar20 = 0;
  param_1[1] = 0;
  FUN_36501770("\n--- CPU detection ---\n");
  local_res20 = 1;
  GetSystemInfo(&local_78);
  param_1[1] = 0;
  *param_1 = local_78.dwNumberOfProcessors;
  pvVar3 = GetCurrentProcess();
  GetProcessAffinityMask(pvVar3,&local_res20,&local_128);
  uVar13 = 0;
  if (0 < (int)*param_1) {
    uVar2 = 0;
    do {
      uVar15 = 1L << ((byte)uVar13 & 0x3f);
      if ((local_res20 & uVar15) != 0) {
        param_1[1] = param_1[1] + 1;
        pvVar3 = GetCurrentProcess();
        SetProcessAffinityMask(pvVar3,(longlong)(1 << ((byte)uVar2 & 0x1f)));
        FUN_3650a090(param_1 + uVar13 * 0x44 + 4);
        *(ulonglong *)(param_1 + uVar13 * 0x44 + 0x44) = uVar15;
      }
      bVar19 = (byte)uVar13 + 1;
      uVar13 = (ulonglong)bVar19;
      uVar2 = (uint)bVar19;
    } while ((int)uVar2 < (int)*param_1);
  }
  pvVar3 = GetCurrentProcess();
  SetProcessAffinityMask(pvVar3,local_res20);
  *(undefined1 *)(param_1 + 3) = 0;
  *(undefined1 *)((longlong)param_1 + 0xd) = 0;
  FUN_36501770("Total number of logical processors: %d\n",*param_1);
  FUN_36501770("Number of available logical processors: %d\n\n",param_1[1]);
  if (0x20 < (int)param_1[1]) {
    param_1[1] = 0x20;
  }
  dVar1 = DAT_3677a5d8;
  iVar16 = 0;
  if (0 < (int)param_1[1]) {
    pDVar12 = param_1 + 0x22;
    do {
      FUN_36501770("Processor %d:\n",iVar16);
      FUN_36501770("CPU: %s %s\n",pDVar12 + -0x10,pDVar12);
      FUN_36501770("Family: %d, Model: %d, Stepping: %d\n",pDVar12[-0x13],pDVar12[-0x12],
                   pDVar12[-0x11]);
      FUN_36501770("FPU: %s\n",pDVar12 + 0x10);
      FUN_36501770("CPU Speed (estimated): %f MHz\n",dVar1 / *(double *)(pDVar12 + 0x24));
      if ((pDVar12[-0x1c] & 2) == 0) {
        FUN_36501770("MMX: not present\n");
      }
      else {
        FUN_36501770("MMX: present\n");
      }
      if ((pDVar12[-0x1c] & 8) == 0) {
        FUN_36501770("SSE: not present\n");
      }
      else {
        FUN_36501770("SSE: present\n");
      }
      if ((pDVar12[-0x1c] & 4) == 0) {
        FUN_36501770("3DNow!: not present\n");
      }
      else {
        FUN_36501770("3DNow!: present\n");
      }
      if ((char)pDVar12[-0x1b] == '\0') {
        FUN_36501770("Serial number not present or disabled\n\n");
      }
      else {
        FUN_36501770("Serial number: %s\n\n",(longlong)pDVar12 + -0x6b);
      }
      iVar16 = iVar16 + 1;
      pDVar12 = pDVar12 + 0x44;
    } while (iVar16 < (int)param_1[1]);
  }
  DVar17 = 0;
  local_res10[0] = 0;
  DVar14 = 0;
  local_res18[0] = 0;
  pHVar4 = GetModuleHandleA("kernel32");
  pFVar5 = GetProcAddress(pHVar4,"GetLogicalProcessorInformation");
  if (pFVar5 != (FARPROC)0x0) {
    pHVar4 = GetModuleHandleA("kernel32");
    pFVar6 = GetProcAddress(pHVar4,"VerifyVersionInfoA");
    if (pFVar6 != (FARPROC)0x0) {
      pHVar4 = GetModuleHandleA("kernel32");
      pFVar7 = GetProcAddress(pHVar4,"VerSetConditionMask");
      uVar18 = 0;
      memset(&local_118,0,0x9c);
      uVar18 = CONCAT71((int7)((ulonglong)uVar18 >> 8),3);
      local_118 = 0x9c;
      local_114 = 6;
      local_110 = 0;
      local_84 = 0;
      local_82 = 0;
      IVar8 = (*pFVar7)(0,2,uVar18);
      uVar18 = CONCAT71((int7)((ulonglong)uVar18 >> 8),3);
      IVar8 = (*pFVar7)(IVar8,1,uVar18);
      uVar18 = CONCAT71((int7)((ulonglong)uVar18 >> 8),3);
      IVar8 = (*pFVar7)(IVar8,0x20,uVar18);
      IVar8 = (*pFVar7)(IVar8,0x10,CONCAT71((int7)((ulonglong)uVar18 >> 8),3));
      IVar8 = (*pFVar6)(&local_118,0x33,IVar8);
      if ((int)IVar8 != 0) {
        local_res8[0] = 0;
        (*pFVar5)(0,local_res8);
        uVar13 = (ulonglong)local_res8[0];
        if (DAT_367b66f4 == 0) {
          FUN_36522420();
        }
        puVar9 = (ulonglong *)(*DAT_367b66f8)(uVar13,&local_138);
        DAT_367b66e8 = DAT_367b66e8 + uVar13;
        DAT_367b66d8 = DAT_367b66d8 + local_138;
        DAT_367b66f0 = DAT_367b66f0 + 1;
        if ((puVar9 != (ulonglong *)0x0) && (IVar8 = (*pFVar5)(puVar9,local_res8), (int)IVar8 != 0))
        {
          pvVar3 = GetCurrentProcess();
          GetProcessAffinityMask(pvVar3,&local_130,&local_120);
          if (local_res8[0] >> 5 != 0) {
            uVar13 = (ulonglong)(local_res8[0] >> 5);
            puVar10 = puVar9;
            do {
              if (((int)puVar10[1] == 0) && (DVar17 = DVar17 + 1, (*puVar10 & local_130) != 0)) {
                DVar14 = DVar14 + 1;
              }
              puVar10 = puVar10 + 4;
              uVar13 = uVar13 - 1;
            } while (uVar13 != 0);
            local_res10[0] = DVar17;
            local_res18[0] = DVar14;
          }
        }
        if (DAT_367b66f4 == 0) {
          FUN_36522420();
        }
        if (puVar9 != (ulonglong *)0x0) {
          lVar11 = (*DAT_367b6710)(puVar9);
          DAT_367b66e0 = DAT_367b66e0 + lVar11;
        }
        if (DVar17 != 0) goto LAB_3650ac73;
      }
    }
  }
  FUN_36501ac0(local_res10,local_res18);
  DVar17 = local_res10[0];
  DVar14 = local_res18[0];
LAB_3650ac73:
  *param_1 = DVar17;
  param_1[1] = DVar14;
  FUN_36501770("Total number of system cores: %d\n",DVar17);
  FUN_36501770("Number of cores available to process: %d\n",param_1[1]);
  FUN_36501770("---------------------");
  param_1[2] = 0;
  if (0 < (int)param_1[1]) {
    pDVar12 = param_1 + 0x43;
    do {
      if ((char)*pDVar12 != '\0') {
        param_1[2] = param_1[2] + 1;
      }
      iVar20 = iVar20 + 1;
      pDVar12 = pDVar12 + 0x44;
    } while (iVar20 < (int)param_1[1]);
  }
  return;
}


// ==== 365c7d10 FUN_365c7d10 size=363 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void FUN_365c7d10(longlong param_1,undefined8 param_2)

{
  bool bVar1;
  double dVar2;
  LSTATUS LVar3;
  longlong *plVar4;
  int local_res8 [2];
  DWORD local_res10 [2];
  HKEY local_res18;
  PHKEY in_stack_ffffffffffffffd8;
  ulonglong uVar5;
  
  dVar2 = DAT_367b6798;
  bVar1 = 1 < *(int *)(param_1 + 0x1c);
  *(undefined8 *)(param_1 + 0x28) = param_2;
  if ((dVar2 == _DAT_3677a558) || ((bool)DAT_367b6774 != bVar1)) {
    DAT_367b6774 = bVar1;
    if (bVar1) {
      QueryPerformanceFrequency((LARGE_INTEGER *)&DAT_367b6790);
    }
    else {
      in_stack_ffffffffffffffd8 = &local_res18;
      local_res8[0] = 0;
      local_res10[0] = 4;
      LVar3 = RegOpenKeyExA((HKEY)&DAT_ffffffff80000002,
                            "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",0,1,
                            in_stack_ffffffffffffffd8);
      if (LVar3 == 0) {
        in_stack_ffffffffffffffd8 = (PHKEY)local_res8;
        LVar3 = RegQueryValueExA(local_res18,"~MHz",(LPDWORD)0x0,(LPDWORD)0x0,
                                 (LPBYTE)in_stack_ffffffffffffffd8,local_res10);
        if (LVar3 == 0) {
          _DAT_367b6790 = (ulonglong)(uint)(local_res8[0] * 1000000);
        }
      }
    }
    DAT_367b6798 = DAT_3677a550 / (double)(longlong)_DAT_367b6790;
  }
  plVar4 = (longlong *)(**(code **)(**(longlong **)(param_1 + 0x28) + 0xd0))();
  uVar5 = (ulonglong)in_stack_ffffffffffffffd8 & 0xffffffff00000000;
  (**(code **)(*plVar4 + 0x20))
            (plVar4,"profile_callstack",&DAT_367b67a0,0,uVar5,
             "Logs all Call Stacks of the selected profiler function for one frame",0);
  plVar4 = (longlong *)(**(code **)(**(longlong **)(param_1 + 0x28) + 0xd0))();
  (**(code **)(*plVar4 + 0x20))
            (plVar4,"profile_log",&DAT_367b67a4,0,uVar5 & 0xffffffff00000000,"Logs profiler output",
             0);
  return;
}


// ==== 365c7500 FUN_365c7500 size=217 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void FUN_365c7500(char param_1)

{
  LSTATUS LVar1;
  int local_res10 [2];
  DWORD local_res18 [2];
  HKEY local_res20;
  
  if ((DAT_367b6798 == _DAT_3677a558) || (DAT_367b6774 != param_1)) {
    DAT_367b6774 = param_1;
    if (param_1 == '\0') {
      local_res10[0] = 0;
      local_res18[0] = 4;
      LVar1 = RegOpenKeyExA((HKEY)&DAT_ffffffff80000002,
                            "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",0,1,&local_res20);
      if (LVar1 == 0) {
        LVar1 = RegQueryValueExA(local_res20,"~MHz",(LPDWORD)0x0,(LPDWORD)0x0,(LPBYTE)local_res10,
                                 local_res18);
        if (LVar1 == 0) {
          _DAT_367b6790 = (ulonglong)(uint)(local_res10[0] * 1000000);
        }
      }
    }
    else {
      QueryPerformanceFrequency((LARGE_INTEGER *)&DAT_367b6790);
    }
    DAT_367b6798 = DAT_3677a550 / (double)(longlong)_DAT_367b6790;
  }
  return;
}


