// ==== 381c91d0 FUN_381c91d0 size=424 ====

int FUN_381c91d0(void *param_1,int *param_2,int *param_3)

{
  bool bVar1;
  char cVar2;
  char cVar3;
  int iVar4;
  undefined1 local_1d8 [112];
  undefined4 local_168 [2];
  undefined1 local_160 [120];
  int local_e8 [20];
  undefined4 local_98;
  undefined1 local_90 [120];
  
  iVar4 = 0;
  if (param_1 == (void *)0x0) {
    iVar4 = -0x7ff8ffa9;
  }
  else {
    if (param_3 == (int *)0x0) {
      memset(local_e8,0,0x44);
      param_3 = local_e8;
    }
    cVar2 = FUN_381c01f0();
    cVar3 = FUN_381c02e0();
    if ((cVar2 == '\0') && (cVar3 == '\0')) {
      cVar3 = '\x01';
    }
    bVar1 = false;
    if ((*param_3 != 0) && (param_2 != (int *)0x0)) {
      if (*param_2 == 0) {
        bVar1 = true;
      }
    }
    memset(local_168,0,0x78);
    if ((cVar3 != '\0') && (!bVar1)) {
      cVar2 = FUN_381c1370();
      if (cVar2 == '\0') {
        iVar4 = -0x7ffbf6ff;
      }
      else {
        FUN_381c83f0(0);
        memset(local_1d8,0,0x70);
        if (param_2 != (int *)0x0) {
          if (*param_2 == 0) {
            FUN_381c9870(param_2 + 2,local_1d8);
          }
          else {
            memcpy(local_1d8,param_2 + 2,0x70);
          }
        }
        local_98 = 1;
        FUN_381c86c0(local_90,local_1d8,param_3);
        local_168[0] = 1;
        iVar4 = FUN_381c8f80(local_160,local_1d8,param_3,local_90);
        if (-1 < iVar4) {
          memcpy(param_1,local_168,0x78);
          iVar4 = 0;
        }
      }
    }
  }
  return iVar4;
}


// ==== 381c4be0 FUN_381c4be0 size=2931 ====

int FUN_381c4be0(void *param_1,longlong param_2,longlong param_3,char param_4,char param_5)

{
  int *piVar1;
  code *pcVar2;
  bool bVar3;
  char cVar4;
  int iVar5;
  BOOL BVar6;
  int iVar7;
  DWORD DVar8;
  void *pvVar9;
  int *_Dst;
  longlong lVar10;
  longlong *plVar11;
  undefined8 uVar12;
  HWND pHVar13;
  int iVar14;
  uint uVar15;
  int cy;
  tagRECT local_1a8;
  longlong local_198;
  tagRECT local_190;
  undefined4 local_180 [5];
  int local_16c;
  int local_168;
  int local_164;
  int local_160;
  WINDOWPLACEMENT local_158;
  tagRECT local_128;
  int local_118 [6];
  undefined4 local_100;
  undefined4 local_fc;
  undefined1 local_98 [128];
  
  if (DAT_3865a9f8 == (void *)0x0) {
    pvVar9 = (void *)FUN_380db340(0xd80);
    if (pvVar9 == (void *)0x0) {
      DAT_3865a9f8 = (void *)0x0;
    }
    else {
      *(undefined1 *)((longlong)pvVar9 + 0xd78) = 0;
      memset(pvVar9,0,0xd78);
      *(undefined4 *)((longlong)pvVar9 + 0x2ac) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar9 + 0x2b0) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar9 + 0x298) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar9 + 0x29c) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar9 + 0x2a4) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar9 + 0x2c4) = 0xffffffff;
      *(undefined1 *)((longlong)pvVar9 + 0x275) = 1;
      *(undefined1 *)((longlong)pvVar9 + 0x285) = 1;
      DAT_3865a9f8 = pvVar9;
    }
  }
  piVar1 = *(int **)((longlong)DAT_3865a9f8 + 0x10);
  if (param_1 == (void *)0x0) {
    return 1;
  }
  iVar5 = FUN_381bf9e0();
  if (iVar5 < 0) {
    return -0x7ffbf6ff;
  }
  _Dst = (int *)FUN_380db340(0x78);
  if (_Dst == (int *)0x0) {
    return -0x7ff8fff2;
  }
  uVar15 = 0;
  memcpy(_Dst,param_1,0x78);
  lVar10 = FUN_381be320();
  pcVar2 = *(code **)(lVar10 + 0x2c8);
  if (((pcVar2 != (code *)0x0) && (param_2 == 0)) && (param_3 == 0)) {
    lVar10 = FUN_381be320();
    cVar4 = (*pcVar2)(_Dst,*(undefined8 *)(lVar10 + 0x358));
    if (cVar4 == '\0') {
      if (piVar1 == (int *)0x0) {
        FUN_381c0870(0x80040902);
      }
      FUN_380db2e0(_Dst);
      return -0x7fffbffc;
    }
    plVar11 = (longlong *)FUN_381be320();
    if ((*plVar11 == 0) && (lVar10 = FUN_381be320(), *(longlong *)(lVar10 + 0x170) == 0)) {
      FUN_380db2e0(_Dst);
      return 1;
    }
  }
  lVar10 = FUN_381be320();
  *(int **)(lVar10 + 0x10) = _Dst;
  FUN_381c06b0(1);
  if (((param_2 == 0) && (param_3 == 0)) && (piVar1 == (int *)0x0)) {
    FUN_381bfb60(_Dst);
  }
  iVar14 = *_Dst;
  uVar15 = uVar15 & 0xffffff00;
  if (iVar14 == 0) {
    iVar7 = _Dst[6];
  }
  else {
    iVar7 = _Dst[6];
  }
  if (iVar7 == 0) {
    if (iVar14 == 0) {
      iVar7 = _Dst[7];
    }
    else {
      iVar7 = _Dst[7];
    }
    uVar15 = (uint)(iVar7 == 0);
  }
  local_198 = CONCAT44(local_198._4_4_,uVar15);
  if (iVar14 == 0) {
    iVar14 = _Dst[0x10];
  }
  else {
    iVar14 = _Dst[0x14];
  }
  if (iVar14 == 0) {
    if (piVar1 != (int *)0x0) {
      if (*piVar1 == 0) {
        iVar14 = piVar1[0x10];
      }
      else {
        iVar14 = piVar1[0x14];
      }
      if (iVar14 != 0) {
        if (*piVar1 == 0) {
          iVar14 = piVar1[6];
        }
        else {
          iVar14 = piVar1[6];
        }
        lVar10 = FUN_381be320();
        *(int *)(lVar10 + 0x230) = iVar14;
        if (*piVar1 == 0) {
          iVar14 = piVar1[7];
        }
        else {
          iVar14 = piVar1[7];
        }
        lVar10 = FUN_381be320();
        *(int *)(lVar10 + 0x234) = iVar14;
      }
    }
  }
  else if (piVar1 != (int *)0x0) {
    if (*piVar1 == 0) {
      iVar14 = piVar1[0x10];
    }
    else {
      iVar14 = piVar1[0x14];
    }
    if (iVar14 == 0) {
      if (*piVar1 == 0) {
        iVar14 = piVar1[6];
      }
      else {
        iVar14 = piVar1[6];
      }
      lVar10 = FUN_381be320();
      *(int *)(lVar10 + 0x228) = iVar14;
      if (*piVar1 == 0) {
        iVar14 = piVar1[7];
        lVar10 = FUN_381be320();
        *(int *)(lVar10 + 0x22c) = iVar14;
      }
      else {
        iVar14 = piVar1[7];
        lVar10 = FUN_381be320();
        *(int *)(lVar10 + 0x22c) = iVar14;
      }
    }
  }
  if ((param_4 == '\0') && (cVar4 = FUN_381bf930(piVar1,_Dst,param_2), cVar4 != '\0')) {
    iVar5 = FUN_381c21e0();
    if (iVar5 < 0) {
      if (iVar5 != -0x7789f798) {
        if ((iVar5 == -0x7ffbf6f8) || (iVar5 == -0x7ffbf6fd)) {
          if (piVar1 != (int *)0x0) {
            FUN_380db2e0(piVar1);
          }
          FUN_381c0870(iVar5);
          FUN_381c3e70(0);
          return iVar5;
        }
        lVar10 = FUN_381be320();
        *(int **)(lVar10 + 0x10) = piVar1;
        iVar5 = FUN_381c4be0(_Dst,param_2,param_3,1,param_5);
        if (iVar5 != 0) {
          if (piVar1 != (int *)0x0) {
            FUN_380db2e0(piVar1);
          }
          FUN_381c3e70(0);
          return -0x7ffbf6fb;
        }
        if (piVar1 == (int *)0x0) {
          return 0;
        }
        FUN_380db2e0(piVar1);
        return 0;
      }
      lVar10 = FUN_381be320();
      *(undefined1 *)(lVar10 + 0x290) = 1;
    }
  }
  else {
    if (piVar1 == (int *)0x0) {
      iVar5 = FUN_381c4480(param_3);
    }
    else {
      FUN_381c3a60(0);
    }
    if (iVar5 < 0) {
      if (piVar1 != (int *)0x0) {
        FUN_380db2e0(piVar1);
      }
      FUN_381c3a60(1);
      FUN_381c0870(iVar5);
      FUN_381c06b0(0,0);
      return iVar5;
    }
  }
  uVar12 = FUN_381c83f0(0);
  lVar10 = FUN_381c65a0(uVar12,_Dst[2],_Dst[4]);
  if (lVar10 == 0) {
    uVar12 = 0;
  }
  else {
    uVar12 = FUN_381c9600(lVar10 + 0x50);
  }
  lVar10 = FUN_381be320();
  *(undefined8 *)(lVar10 + 0x1f0) = uVar12;
  if (piVar1 != (int *)0x0) {
    if (*piVar1 == 0) {
      iVar5 = piVar1[0x10];
    }
    else {
      iVar5 = piVar1[0x14];
    }
    if (iVar5 == 0) {
      if (*_Dst == 0) {
        iVar5 = _Dst[0x10];
      }
      else {
        iVar5 = _Dst[0x14];
      }
      if (iVar5 != 0) {
        lVar10 = FUN_381be320();
        pHVar13 = (HWND)FUN_381bef60();
        SetWindowPlacement(pHVar13,(WINDOWPLACEMENT *)(lVar10 + 0x1fc));
        pHVar13 = (HWND)FUN_381bef60();
        SetWindowPos(pHVar13,(HWND)&DAT_fffffffffffffffe,0,0,0,0,0xb);
      }
    }
  }
  bVar3 = false;
  if (*_Dst == 0) {
    iVar5 = _Dst[0x10];
  }
  else {
    iVar5 = _Dst[0x14];
  }
  if ((iVar5 == 0) || ((char)local_198 != '\0')) goto LAB_381c56c5;
  pHVar13 = (HWND)FUN_381bef60();
  BVar6 = IsIconic(pHVar13);
  if (BVar6 == 0) {
    pHVar13 = (HWND)FUN_381bef60();
    GetClientRect(pHVar13,&local_1a8);
    iVar5 = local_1a8.right - local_1a8.left;
    iVar14 = local_1a8.bottom - local_1a8.top;
  }
  else {
    memset(&local_158,0,0x2c);
    local_158.length = 0x2c;
    pHVar13 = (HWND)FUN_381bef60();
    GetWindowPlacement(pHVar13,&local_158);
    if ((((byte)local_158.flags & 2) == 0) || (local_158.showCmd != 2)) {
      local_1a8.left = 0;
      local_1a8.top = 0;
      local_1a8.right = 0;
      local_1a8.bottom = 0;
      lVar10 = FUN_381be320();
      AdjustWindowRect(&local_1a8,*(DWORD *)(lVar10 + 0x1f8),0);
      iVar5 = ((local_158.rcNormalPosition.right - local_158.rcNormalPosition.left) -
              local_1a8.right) + local_1a8.left;
      iVar14 = ((local_158.rcNormalPosition.bottom - local_158.rcNormalPosition.top) -
               local_1a8.bottom) + local_1a8.top;
    }
    else {
      pHVar13 = (HWND)FUN_381bef60();
      ShowWindow(pHVar13,9);
      pHVar13 = (HWND)FUN_381bef60();
      GetClientRect(pHVar13,&local_1a8);
      iVar5 = local_1a8.right - local_1a8.left;
      iVar14 = local_1a8.bottom - local_1a8.top;
      pHVar13 = (HWND)FUN_381bef60();
      ShowWindow(pHVar13,6);
    }
  }
  if (*_Dst == 0) {
    iVar7 = _Dst[6];
  }
  else {
    iVar7 = _Dst[6];
  }
  if (iVar5 == iVar7) {
    if (*_Dst == 0) {
      iVar5 = _Dst[7];
    }
    else {
      iVar5 = _Dst[7];
    }
    if (iVar14 != iVar5) goto LAB_381c528a;
  }
  else {
LAB_381c528a:
    bVar3 = true;
  }
  if (param_5 == '\0') {
LAB_381c5366:
    if (!bVar3) goto LAB_381c56c5;
  }
  else {
    pHVar13 = (HWND)FUN_381bef60();
    BVar6 = IsIconic(pHVar13);
    if (BVar6 != 0) goto LAB_381c5366;
    local_180[0] = 0x28;
    local_1a8._0_8_ = FUN_381be2e0(_Dst);
    FUN_381c9410(local_1a8._0_8_,local_180);
    uVar12 = FUN_381c11d0();
    local_198 = FUN_381c9580(uVar12,1);
    pHVar13 = (HWND)FUN_381bef60();
    GetWindowRect(pHVar13,&local_190);
    if ((((local_16c <= local_190.left) && (local_190.right <= local_164)) &&
        (local_168 <= local_190.top)) && (local_190.bottom <= local_160)) goto LAB_381c5366;
    if (local_198 == local_1a8._0_8_) {
      pHVar13 = (HWND)FUN_381bef60();
      BVar6 = IsZoomed(pHVar13);
      if (BVar6 != 0) goto LAB_381c5366;
    }
  }
  if ((*(uint *)(DAT_382e7530 + 0x287b4) >> 0xc & 1) == 0) {
    if (param_5 == '\0') {
      local_1a8.left = 0;
      local_1a8.top = 0;
      if (*_Dst == 0) {
        local_1a8.right = _Dst[6];
        local_1a8.bottom = _Dst[7];
      }
      else {
        local_1a8.right = _Dst[6];
        local_1a8.bottom = _Dst[7];
      }
      pHVar13 = (HWND)FUN_381bef60();
      DVar8 = GetWindowLongA(pHVar13,-0x10);
      AdjustWindowRect(&local_1a8,DVar8,0);
      iVar14 = local_1a8.right - local_1a8.left;
      iVar5 = local_1a8.bottom - local_1a8.top;
      pHVar13 = (HWND)FUN_381bef60();
      SetWindowPos(pHVar13,(HWND)0x0,0,0,iVar14,iVar5,6);
    }
    else {
      local_180[0] = 0x28;
      uVar12 = FUN_381be2e0(_Dst);
      FUN_381c9410(uVar12,local_180);
      local_158.length = 0x28;
      uVar12 = FUN_381c11d0();
      uVar12 = FUN_381c9580(uVar12,1);
      FUN_381c9410(uVar12,&local_158);
      iVar5 = local_164 - local_16c;
      iVar14 = local_160 - local_168;
      if (*_Dst == 0) {
        iVar7 = _Dst[6];
      }
      else {
        iVar7 = _Dst[6];
      }
      if (*_Dst == 0) {
        local_198._0_4_ = _Dst[7];
      }
      else {
        local_198._0_4_ = _Dst[7];
      }
      pHVar13 = (HWND)FUN_381bef60();
      GetWindowRect(pHVar13,&local_128);
      local_1a8.bottom = (int)local_198;
      local_1a8.left = 0;
      local_1a8.top = 0;
      local_1a8.right = iVar7;
      pHVar13 = (HWND)FUN_381bef60();
      DVar8 = GetWindowLongA(pHVar13,-0x10);
      AdjustWindowRect(&local_1a8,DVar8,0);
      iVar7 = local_1a8.right - local_1a8.left;
      if (iVar5 < local_1a8.right - local_1a8.left) {
        iVar7 = iVar5;
      }
      cy = local_1a8.bottom - local_1a8.top;
      if (iVar14 < local_1a8.bottom - local_1a8.top) {
        cy = iVar14;
      }
      local_198 = CONCAT44(local_198._4_4_,iVar7);
      if (((local_1a8.left < local_16c) || (local_1a8.top < local_168)) ||
         ((local_164 < local_1a8.right || (local_160 < local_1a8.bottom)))) {
        iVar5 = (iVar5 - iVar7) / 2;
        iVar14 = (iVar14 - cy) / 2;
        local_1a8.top = iVar14 + local_168;
        local_1a8.left = iVar5 + local_16c;
        local_1a8.right = iVar5 + iVar7 + local_16c;
        local_1a8.bottom = iVar14 + cy + local_168;
      }
      pHVar13 = (HWND)FUN_381bef60();
      SetWindowPos(pHVar13,(HWND)0x0,local_1a8.left,local_1a8.top,(int)local_198,cy,4);
    }
    pHVar13 = (HWND)FUN_381bef60();
    GetClientRect(pHVar13,&local_190);
    if (*_Dst == 0) {
      iVar5 = _Dst[6];
    }
    else {
      iVar5 = _Dst[6];
    }
    if (local_190.right - local_190.left == iVar5) {
      if (*_Dst == 0) {
        iVar5 = _Dst[7];
      }
      else {
        iVar5 = _Dst[7];
      }
      if (local_190.bottom - local_190.top == iVar5) goto LAB_381c56c5;
    }
    pvVar9 = (void *)FUN_381c10f0(local_98);
    memcpy(local_118,pvVar9,0x78);
    local_fc = 0;
    local_100 = 0;
    iVar5 = FUN_381c4be0(local_118,0,0,0,param_5);
    if (iVar5 < 0) {
      if (piVar1 != (int *)0x0) {
        FUN_380db2e0(piVar1);
      }
      FUN_381c3a60(1);
      FUN_381c06b0(0,0);
      return iVar5;
    }
  }
LAB_381c56c5:
  pHVar13 = (HWND)FUN_381c11d0();
  BVar6 = IsWindowVisible(pHVar13);
  if ((BVar6 == 0) && ((*(uint *)(DAT_382e9b68 + 0x287b4) >> 0xc & 1) == 0)) {
    pHVar13 = (HWND)FUN_381c11d0();
    ShowWindow(pHVar13,5);
  }
  cVar4 = FUN_381bf030();
  if (cVar4 == '\0') {
    SetThreadExecutionState(0x80000002);
  }
  else {
    SetThreadExecutionState(0x80000000);
  }
  if (piVar1 != (int *)0x0) {
    FUN_380db2e0(piVar1);
  }
  FUN_381c06b0(0,0);
  lVar10 = FUN_381be320();
  *(undefined1 *)(lVar10 + 0x27e) = 1;
  return 0;
}


// ==== 381c9870 FUN_381c9870 size=309 ====

void FUN_381c9870(undefined4 *param_1,undefined4 *param_2)

{
  int iVar1;
  undefined4 uVar2;
  undefined4 uVar3;
  undefined8 uVar4;
  
  uVar4 = 0;
  *param_2 = *param_1;
  iVar1 = param_1[1];
  if (iVar1 == 1) {
    param_2[1] = 0;
  }
  else if (iVar1 == 2) {
    param_2[1] = 1;
  }
  else if (iVar1 == 4) {
    param_2[1] = 2;
  }
  param_2[2] = 0;
  param_2[4] = param_1[4];
  param_2[5] = param_1[5];
  uVar3 = param_1[0x12];
  param_2[7] = 1;
  param_2[6] = uVar3;
  uVar3 = FUN_381c9680(param_1[6]);
  param_2[8] = uVar3;
  if (param_1[0x10] != (int)uVar4) {
    param_2[0x19] = 1;
  }
  uVar3 = FUN_381c9680(param_1[0x10]);
  param_2[0x1a] = uVar3;
  uVar3 = (undefined4)uVar4;
  if (param_1[8] == 1) {
    uVar2 = param_1[9];
    param_2[0xc] = uVar3;
    param_2[0xb] = uVar2;
  }
  else {
    param_2[0xb] = param_1[8];
    param_2[0xc] = param_1[9];
  }
  param_2[0xd] = 0x20;
  param_2[0xe] = param_1[7];
  *(undefined8 *)(param_2 + 0x10) = *(undefined8 *)(param_1 + 0xc);
  uVar2 = param_1[0xe];
  param_2[0x16] = uVar3;
  param_2[0x12] = uVar2;
  iVar1 = param_1[0x13];
  if (iVar1 == 1) {
    param_2[0x17] = 1;
    param_2[0x18] = uVar3;
    return;
  }
  if (iVar1 == 2) {
    param_2[0x17] = 2;
    param_2[0x18] = uVar3;
    return;
  }
  if (iVar1 == 4) {
    param_2[0x17] = 3;
    param_2[0x18] = uVar3;
    return;
  }
  param_2[0x18] = uVar3;
  if (iVar1 == 8) {
    param_2[0x17] = 4;
    return;
  }
  param_2[0x17] = (int)CONCAT71((int7)((ulonglong)uVar4 >> 8),iVar1 != -0x80000000);
  return;
}


