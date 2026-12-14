// ==== 38001000 FUN_38001000 size=71 ====

void FUN_38001000(longlong param_1,longlong param_2,int param_3,code *param_4)

{
  while (param_3 = param_3 + -1, -1 < param_3) {
    (*param_4)(param_1);
    param_1 = param_1 + param_2;
  }
  return;
}


// ==== 38001050 FUN_38001050 size=82 ====

void FUN_38001050(longlong param_1,longlong param_2,int param_3,code *param_4)

{
  param_1 = param_3 * param_2 + param_1;
  while (param_3 = param_3 + -1, -1 < param_3) {
    param_1 = param_1 - param_2;
    (*param_4)(param_1);
  }
  return;
}


// ==== 380010b0 FUN_380010b0 size=326 ====

longlong * FUN_380010b0(ulonglong param_1,int *param_2)

{
  undefined8 *puVar1;
  undefined4 uVar2;
  int iVar3;
  longlong *plVar4;
  int *piVar5;
  ulonglong uVar6;
  ulonglong uVar7;
  longlong *plVar8;
  longlong *plVar9;
  
  plVar4 = DAT_382d2478;
  uVar6 = (longlong)*param_2 * param_1;
  piVar5 = param_2;
  if (DAT_382d2478 == (longlong *)0x0) goto LAB_3800114d;
  uVar2 = (undefined4)DAT_382d2478[2];
  uVar7 = *DAT_382d2478 - (longlong)DAT_382d2478;
  DAT_382d2478._0_4_ = uVar2;
  if (uVar7 < uVar6) {
    if (param_1 <= uVar7) {
      piVar5 = (int *)(uVar7 % param_1);
      iVar3 = (int)(uVar7 / param_1);
      *param_2 = iVar3;
      uVar6 = (longlong)iVar3 * param_1;
    }
    plVar8 = (longlong *)0x0;
    plVar9 = plVar4;
    if (uVar6 <= uVar7) goto LAB_38001108;
  }
  else {
LAB_38001108:
    uVar7 = uVar7 - uVar6;
    plVar9 = (longlong *)((longlong)plVar4 + uVar6);
    plVar8 = plVar4;
  }
  if (uVar7 != 0) {
    if (plVar8 == (longlong *)0x0) goto LAB_3800114d;
    if (0x18 < uVar7) {
      *plVar9 = *plVar4;
      plVar9[2] = CONCAT44(DAT_382d2478._4_4_,DAT_382d2478._0_4_);
      DAT_382d2478._0_4_ = SUB84(plVar9,0);
    }
  }
  if (plVar8 != (longlong *)0x0) {
    return plVar8;
  }
LAB_3800114d:
  plVar4 = (longlong *)FUN_380db340(0x80000,piVar5);
  DAT_382d2470 = DAT_382d2470 + 1;
  DAT_382d246c = DAT_382d246c + 0x80000;
  puVar1 = (undefined8 *)(uVar6 + 0x18 + (longlong)plVar4);
  DAT_382d2468 = DAT_382d2468 + 0x80000;
  *plVar4 = (longlong)(plVar4 + 0xfffd);
  *(undefined4 *)(plVar4 + 1) = 0;
  plVar4[2] = CONCAT44(DAT_382d2460._4_4_,(undefined4)DAT_382d2460);
  DAT_382d2458._0_4_ = SUB84(plVar4,0);
  DAT_382d2460._0_4_ = (undefined4)DAT_382d2458;
  *puVar1 = plVar4 + 0x10000;
  puVar1[2] = CONCAT44(DAT_382d2478._4_4_,DAT_382d2478._0_4_);
  DAT_382d2478._0_4_ = (int)puVar1;
  return plVar4 + 3;
}


// ==== 38001210 FUN_38001210 size=188 ====

void FUN_38001210(longlong *param_1)

{
  int iVar1;
  void *_Src;
  undefined4 *puVar2;
  longlong lVar3;
  
  _Src = (void *)*param_1;
  iVar1 = *(int *)((longlong)_Src + -0xc);
  if (1 < iVar1) {
    if (-1 < iVar1) {
      if ((-1 < iVar1) && (*(int *)((longlong)_Src + -0xc) = iVar1 + -1, iVar1 + -1 < 1)) {
        DAT_382d244c = DAT_382d244c + (-0xd - *(int *)((longlong)_Src + -4));
        FUN_380db2e0((longlong)_Src + -0xc);
      }
      *param_1 = (longlong)&DAT_382af00c;
    }
    iVar1 = *(int *)((longlong)_Src + -8);
    lVar3 = (longlong)iVar1;
    if (lVar3 == 0) {
      *param_1 = (longlong)&DAT_382af00c;
    }
    else {
      puVar2 = (undefined4 *)FUN_380db340(lVar3 + 0xd);
      DAT_382d244c = DAT_382d244c + (int)(lVar3 + 0xd);
      *puVar2 = 1;
      *param_1 = (longlong)(puVar2 + 3);
      puVar2[1] = iVar1;
      puVar2[2] = iVar1;
      *(undefined1 *)(*param_1 + lVar3) = 0;
    }
    memcpy((void *)*param_1,_Src,(longlong)(*(int *)((longlong)_Src + -8) + 1));
  }
  return;
}


// ==== 380012d0 FUN_380012d0 size=214 ====

void FUN_380012d0(longlong *param_1,void *param_2,size_t param_3,void *param_4,size_t param_5)

{
  undefined4 *puVar1;
  ulonglong uVar2;
  
  uVar2 = param_3 + param_5;
  if (param_3 + param_5 < param_3 * 2) {
    uVar2 = param_3 * 2;
  }
  if (uVar2 != 0) {
    if (uVar2 < 8) {
      uVar2 = 8;
    }
    puVar1 = (undefined4 *)FUN_380db340(uVar2 + 0xd);
    DAT_382d244c = DAT_382d244c + (int)(uVar2 + 0xd);
    *puVar1 = 1;
    *param_1 = (longlong)(puVar1 + 3);
    puVar1[1] = (int)uVar2;
    puVar1[2] = (int)uVar2;
    *(undefined1 *)(uVar2 + *param_1) = 0;
    memcpy((void *)*param_1,param_2,param_3);
    memcpy((void *)(param_3 + *param_1),param_4,param_5);
    *(int *)(*param_1 + -8) = (int)param_3 + (int)param_5;
    *(undefined1 *)(param_3 + *param_1 + param_5) = 0;
  }
  return;
}


// ==== 380013b0 FUN_380013b0 size=206 ====

longlong FUN_380013b0(longlong param_1)

{
  undefined8 *puVar1;
  longlong lVar2;
  ulonglong uVar3;
  ulonglong uVar4;
  int local_res8 [8];
  
  local_res8[0] = 0x14;
  uVar3 = param_1 + 0xfU & 0xfffffffffffffff0;
  lVar2 = FUN_380010b0(uVar3,local_res8);
  if (local_res8[0] == 1) {
    (&DAT_382d2480)[uVar3 - 1 >> 4] = (&DAT_382d2480)[uVar3 - 1 >> 4] + 1;
    *(int *)(DAT_382d2458 + 8) = *(int *)(DAT_382d2458 + 8) + 1;
    return lVar2;
  }
  uVar4 = uVar3 - 1 >> 4;
  (&DAT_382d2480)[uVar4] = (&DAT_382d2480)[uVar4] + local_res8[0];
  *(int *)(DAT_382d2458 + 8) = *(int *)(DAT_382d2458 + 8) + local_res8[0];
  puVar1 = (undefined8 *)(lVar2 + uVar3);
  for (local_res8[0] = local_res8[0] + -2; local_res8[0] != 0; local_res8[0] = local_res8[0] + -1) {
    *puVar1 = (undefined8 *)((longlong)puVar1 + uVar3);
    puVar1 = (undefined8 *)((longlong)puVar1 + uVar3);
  }
  *puVar1 = *(undefined8 *)(&DAT_382d2510 + uVar4 * 2);
  (&DAT_382d2510)[uVar4 * 2] = (int)(undefined8 *)(lVar2 + uVar3);
  return lVar2;
}


// ==== 380014b0 FUN_380014b0 size=167 ====

ulonglong FUN_380014b0(undefined8 *param_1,ulonglong param_2)

{
  ulonglong uVar1;
  int iVar2;
  bool bVar3;
  
  if (0x200 < param_2) {
    uVar1 = FUN_380db2e0();
    return uVar1;
  }
  do {
    LOCK();
    bVar3 = DAT_382d2448 == 0;
    if (bVar3) {
      DAT_382d2448 = 0x10000;
    }
    UNLOCK();
  } while (!bVar3);
  uVar1 = param_2 - 1 >> 4;
  iVar2 = (int)uVar1;
  *param_1 = *(undefined8 *)(&DAT_382d2510 + (longlong)iVar2 * 2);
  (&DAT_382d2510)[(longlong)iVar2 * 2] = (int)param_1;
  DAT_382d2500 = (int)param_2 + iVar2 * -0x10 + -0x10 + DAT_382d2500;
  DAT_382d246c = (iVar2 + 1) * 0x10 + DAT_382d246c;
  (&DAT_382d2480)[uVar1] = (&DAT_382d2480)[uVar1] + 1;
  LOCK();
  uVar1 = (ulonglong)DAT_382d2448;
  DAT_382d2448 = DAT_382d2448 - 0x10000;
  UNLOCK();
  return uVar1;
}


// ==== 38001560 FUN_38001560 size=288 ====

longlong * FUN_38001560(longlong *param_1,size_t param_2,char param_3)

{
  int *piVar1;
  ulonglong uVar2;
  void *_Src;
  int iVar3;
  undefined4 *puVar4;
  
  if (param_2 == 0) {
    return param_1;
  }
  _Src = (void *)*param_1;
  iVar3 = *(int *)((longlong)_Src + -8);
  uVar2 = (longlong)iVar3 + param_2;
  if (uVar2 < (ulonglong)(longlong)*(int *)((longlong)_Src + -4)) {
    memset((void *)((longlong)_Src + (longlong)iVar3),(int)param_3,param_2);
    *(int *)(*param_1 + -8) = (int)param_2 + iVar3;
    *(undefined1 *)((longlong)*(int *)(*param_1 + -8) + *param_1) = 0;
  }
  else {
    piVar1 = (int *)((longlong)_Src + -0xc);
    if (uVar2 == 0) {
      *param_1 = (longlong)&DAT_382af00c;
    }
    else {
      puVar4 = (undefined4 *)FUN_380db340(uVar2 + 0xd);
      DAT_382d244c = DAT_382d244c + (int)(uVar2 + 0xd);
      *puVar4 = 1;
      *param_1 = (longlong)(puVar4 + 3);
      puVar4[1] = (int)uVar2;
      puVar4[2] = (int)uVar2;
      *(undefined1 *)(*param_1 + uVar2) = 0;
    }
    memcpy((void *)*param_1,_Src,(longlong)*(int *)((longlong)_Src + -8));
    memset((void *)((longlong)*(int *)((longlong)_Src + -8) + *param_1),(int)param_3,param_2);
    if ((-1 < *piVar1) && (iVar3 = *piVar1 + -1, *piVar1 = iVar3, iVar3 < 1)) {
      DAT_382d244c = DAT_382d244c + (-0xd - *(int *)((longlong)_Src + -4));
      FUN_380db2e0(piVar1);
    }
  }
  return param_1;
}


// ==== 38001680 FUN_38001680 size=263 ====

void FUN_38001680(longlong *param_1,ulonglong param_2,undefined1 param_3)

{
  int iVar1;
  void *_Src;
  undefined4 *puVar2;
  ulonglong uVar3;
  longlong lVar4;
  
  _Src = (void *)*param_1;
  iVar1 = *(int *)((longlong)_Src + -0xc);
  if (1 < iVar1) {
    if (-1 < iVar1) {
      if ((-1 < iVar1) && (*(int *)((longlong)_Src + -0xc) = iVar1 + -1, iVar1 + -1 < 1)) {
        DAT_382d244c = DAT_382d244c + (-0xd - *(int *)((longlong)_Src + -4));
        FUN_380db2e0((longlong)_Src + -0xc);
      }
      *param_1 = (longlong)&DAT_382af00c;
    }
    iVar1 = *(int *)((longlong)_Src + -8);
    lVar4 = (longlong)iVar1;
    if (lVar4 == 0) {
      *param_1 = (longlong)&DAT_382af00c;
    }
    else {
      puVar2 = (undefined4 *)FUN_380db340(lVar4 + 0xd);
      DAT_382d244c = DAT_382d244c + (int)(lVar4 + 0xd);
      *puVar2 = 1;
      *param_1 = (longlong)(puVar2 + 3);
      puVar2[1] = iVar1;
      puVar2[2] = iVar1;
      *(undefined1 *)(lVar4 + *param_1) = 0;
    }
    memcpy((void *)*param_1,_Src,(longlong)(*(int *)((longlong)_Src + -8) + 1));
  }
  uVar3 = (ulonglong)*(int *)(*param_1 + -8);
  if (uVar3 < param_2) {
    FUN_38001560(param_1,param_2 - uVar3,param_3);
    return;
  }
  if (param_2 < uVar3) {
    *(int *)(*param_1 + -8) = (int)param_2;
    *(undefined1 *)((longlong)*(int *)(*param_1 + -8) + *param_1) = 0;
  }
  return;
}


// ==== 38001790 FUN_38001790 size=202 ====

longlong * FUN_38001790(longlong *param_1,undefined8 *param_2)

{
  int *piVar1;
  void *_Src;
  longlong lVar2;
  int iVar3;
  size_t _Size;
  
  _Src = (void *)*param_2;
  iVar3 = *(int *)((longlong)_Src + -8);
  _Size = (size_t)iVar3;
  if (_Size == 0) {
    return param_1;
  }
  lVar2 = *param_1;
  piVar1 = (int *)(lVar2 + -0xc);
  if ((*(int *)(lVar2 + -0xc) < 2) &&
     ((longlong)*(int *)(lVar2 + -8) + _Size <= (ulonglong)(longlong)*(int *)(lVar2 + -4))) {
    memcpy((void *)(*(int *)(lVar2 + -8) + lVar2),_Src,_Size);
    *(int *)(*param_1 + -8) = *(int *)(*param_1 + -8) + iVar3;
    *(undefined1 *)((longlong)*(int *)(*param_1 + -8) + *param_1) = 0;
    return param_1;
  }
  FUN_380012d0(param_1,lVar2,(longlong)*(int *)(lVar2 + -8),_Src,_Size);
  if ((-1 < *piVar1) && (iVar3 = *piVar1 + -1, *piVar1 = iVar3, iVar3 < 1)) {
    DAT_382d244c = DAT_382d244c + (-0xd - *(int *)(lVar2 + -4));
    FUN_380db2e0(piVar1);
  }
  return param_1;
}


// ==== 38001860 FUN_38001860 size=217 ====

undefined4 * FUN_38001860(ulonglong param_1)

{
  undefined4 *puVar1;
  int iVar2;
  ulonglong uVar3;
  bool bVar4;
  
  if (0x200 < param_1) {
    puVar1 = (undefined4 *)FUN_380db340();
    return puVar1;
  }
  do {
    LOCK();
    bVar4 = DAT_382d2448 == 0;
    if (bVar4) {
      DAT_382d2448 = 0x10000;
    }
    UNLOCK();
  } while (!bVar4);
  uVar3 = param_1 - 1 >> 4;
  iVar2 = (int)uVar3;
  puVar1 = *(undefined4 **)(&DAT_382d2510 + (longlong)iVar2 * 2);
  if (puVar1 == (undefined4 *)0x0) {
    puVar1 = (undefined4 *)FUN_380013b0(param_1);
  }
  else {
    (&DAT_382d2510)[(longlong)iVar2 * 2] = *puVar1;
  }
  DAT_382d2500 = ((iVar2 + 1) * 0x10 - (int)param_1) + DAT_382d2500;
  DAT_382d246c = iVar2 * -0x10 + -0x10 + DAT_382d246c;
  (&DAT_382d2480)[uVar3] = (&DAT_382d2480)[uVar3] + -1;
  LOCK();
  DAT_382d2448 = DAT_382d2448 + -0x10000;
  UNLOCK();
  return puVar1;
}


// ==== 38001940 FUN_38001940 size=100 ====

undefined8 * FUN_38001940(undefined8 *param_1,char *param_2,undefined8 param_3,undefined8 param_4)

{
  int iVar1;
  undefined8 local_res18;
  undefined8 local_res20;
  
  local_res18 = param_3;
  local_res20 = param_4;
  iVar1 = _vscprintf(param_2,(va_list)&local_res18);
  if (iVar1 < 0) {
    iVar1 = 0;
  }
  FUN_38001680(param_1,(longlong)iVar1,0x20);
  _vsnprintf((char *)*param_1,(longlong)iVar1,param_2,(va_list)&local_res18);
  return param_1;
}


// ==== 380019b0 FUN_380019b0 size=348 ====

longlong FUN_380019b0(longlong param_1,int param_2,int *param_3,int param_4)

{
  int *piVar1;
  int iVar2;
  longlong *plVar3;
  uint uVar4;
  int iVar5;
  longlong lVar6;
  longlong local_res8;
  
  lVar6 = (longlong)param_4;
  iVar2 = *(int *)(param_1 + 0x2c1ec + lVar6 * 4);
  local_res8 = 0;
  if ((iVar2 < param_2) || (*(longlong *)(lVar6 * 0x20 + 0x2a070 + param_1) == 0)) {
    return 0;
  }
  switch(param_4) {
  case 1:
    iVar5 = 0x14;
    break;
  case 2:
    iVar5 = 0xc;
    break;
  case 3:
    iVar5 = 0x1c;
    break;
  case 4:
    iVar5 = 0x24;
    break;
  case 5:
    iVar5 = 0x18;
    break;
  case 6:
    iVar5 = 0x20;
    break;
  default:
    iVar5 = 0x18;
  }
  if ((DAT_382e74c0 == 2) || (iVar2 < param_2 + *(int *)(param_1 + 0x2c208 + lVar6 * 4))) {
    uVar4 = *(int *)(param_1 + 0x2c1d0 + lVar6 * 4) + 1U & 3;
    *(uint *)(param_1 + 0x2c1d0 + lVar6 * 4) = uVar4;
    plVar3 = *(longlong **)(param_1 + 0x2a070 + ((longlong)(int)uVar4 + lVar6 * 4) * 8);
    *(longlong **)(param_1 + 0x2a150 + lVar6 * 8) = plVar3;
    (**(code **)(*plVar3 + 0x50))(plVar3,4,0,&local_res8);
    *param_3 = 0;
    *(int *)(param_1 + 0x2c208 + lVar6 * 4) = param_2;
  }
  else {
    plVar3 = *(longlong **)(param_1 + 0x2a150 + lVar6 * 8);
    (**(code **)(*plVar3 + 0x50))(plVar3,5,0,&local_res8);
    iVar2 = *(int *)(param_1 + 0x2c208 + lVar6 * 4);
    *param_3 = iVar2;
    local_res8 = local_res8 + iVar2 * iVar5;
    piVar1 = (int *)(param_1 + 0x2c208 + lVar6 * 4);
    *piVar1 = *piVar1 + param_2;
  }
  return local_res8;
}


// ==== 38001b60 FUN_38001b60 size=228 ====

void FUN_38001b60(float *param_1,float param_2,float param_3,float param_4,float param_5,
                 float param_6,float param_7)

{
  float fVar1;
  float fVar2;
  
  fVar1 = DAT_3824ccb0;
  *param_1 = DAT_3824ccb0 / (param_3 - param_2);
  param_1[1] = 0.0;
  param_1[2] = 0.0;
  param_1[3] = 0.0;
  param_1[4] = 0.0;
  fVar2 = DAT_3824cca0 / (param_7 - param_6);
  param_1[5] = fVar1 / (param_5 - param_4);
  param_1[6] = 0.0;
  param_1[7] = 0.0;
  param_1[8] = 0.0;
  param_1[9] = 0.0;
  param_1[10] = fVar2;
  param_1[0xb] = 0.0;
  param_1[0xc] = (param_2 + param_3) / (param_2 - param_3);
  param_1[0xd] = (param_4 + param_5) / (param_4 - param_5);
  param_1[0xe] = param_6 / (param_6 - param_7);
  param_1[0xf] = 1.0;
  return;
}


// ==== 38001c50 FUN_38001c50 size=1534 ====

void FUN_38001c50(float *param_1,float *param_2)

{
  float fVar1;
  float fVar2;
  float fVar3;
  float fVar4;
  float fVar5;
  float fVar6;
  float fVar7;
  float fVar8;
  float fVar9;
  float fVar10;
  float fVar11;
  
  fVar11 = DAT_3824ccb4;
  fVar8 = param_1[0xd];
  fVar9 = DAT_3824ccb4 - param_1[0x10];
  param_2[1] = param_1[0xf];
  *param_2 = fVar8;
  param_2[2] = fVar9;
  fVar8 = param_1[0xf];
  param_2[3] = param_1[0xc];
  param_2[4] = fVar8;
  param_2[5] = fVar9;
  fVar8 = param_1[0xe];
  param_2[6] = param_1[0xc];
  param_2[8] = fVar9;
  param_2[7] = fVar8;
  fVar8 = param_1[0xe];
  param_2[9] = param_1[0xd];
  param_2[10] = fVar8;
  param_2[0xb] = fVar9;
  fVar11 = fVar11 - param_1[0x11];
  fVar10 = param_1[0x11] / param_1[0x10];
  fVar8 = param_1[0xf];
  fVar9 = param_1[0xd];
  fVar1 = param_1[0xc];
  fVar2 = param_1[0xe];
  param_2[0xd] = fVar10 * fVar8;
  param_2[0xe] = fVar11;
  param_2[0xc] = fVar10 * fVar9;
  param_2[0x10] = fVar10 * fVar8;
  param_2[0x11] = fVar11;
  param_2[0xf] = fVar10 * fVar1;
  param_2[0x14] = fVar11;
  param_2[0x12] = fVar10 * fVar1;
  param_2[0x13] = fVar10 * fVar2;
  param_2[0x17] = fVar11;
  param_2[0x16] = fVar10 * fVar2;
  param_2[0x15] = fVar10 * fVar9;
  fVar8 = param_2[1];
  fVar9 = *param_2;
  fVar1 = param_1[2];
  fVar2 = param_2[2];
  fVar11 = param_1[1];
  fVar10 = param_1[4];
  fVar3 = param_1[5];
  fVar4 = param_1[7];
  fVar5 = param_1[8];
  fVar6 = param_1[10];
  fVar7 = param_1[0xb];
  *param_2 = fVar9 * *param_1 + fVar8 * param_1[3] + fVar2 * param_1[6] + param_1[9];
  param_2[1] = fVar9 * fVar11 + fVar8 * fVar10 + fVar2 * fVar4 + fVar6;
  param_2[2] = fVar9 * fVar1 + fVar8 * fVar3 + fVar2 * fVar5 + fVar7;
  fVar8 = param_2[5];
  fVar9 = param_2[4];
  fVar1 = param_2[3];
  fVar2 = param_1[2];
  fVar11 = param_1[1];
  fVar10 = param_1[8];
  fVar3 = param_1[5];
  fVar4 = param_1[4];
  fVar5 = param_1[7];
  fVar6 = param_1[0xb];
  fVar7 = param_1[10];
  param_2[3] = fVar1 * *param_1 + fVar9 * param_1[3] + fVar8 * param_1[6] + param_1[9];
  param_2[4] = fVar1 * fVar11 + fVar9 * fVar4 + fVar8 * fVar5 + fVar7;
  param_2[5] = fVar1 * fVar2 + fVar9 * fVar3 + fVar8 * fVar10 + fVar6;
  fVar8 = param_2[8];
  fVar9 = param_2[7];
  fVar1 = param_2[6];
  fVar2 = param_1[2];
  fVar11 = param_1[1];
  fVar10 = param_1[8];
  fVar3 = param_1[4];
  fVar4 = param_1[5];
  fVar5 = param_1[7];
  fVar6 = param_1[10];
  fVar7 = param_1[0xb];
  param_2[6] = fVar1 * *param_1 + fVar9 * param_1[3] + fVar8 * param_1[6] + param_1[9];
  param_2[7] = fVar1 * fVar11 + fVar9 * fVar3 + fVar8 * fVar5 + fVar6;
  param_2[8] = fVar1 * fVar2 + fVar9 * fVar4 + fVar8 * fVar10 + fVar7;
  fVar8 = param_2[0xb];
  fVar9 = param_2[10];
  fVar1 = param_2[9];
  fVar2 = param_1[8];
  fVar11 = param_1[7];
  fVar10 = param_1[2];
  fVar3 = param_1[1];
  fVar4 = param_1[5];
  fVar5 = param_1[0xb];
  fVar6 = param_1[4];
  fVar7 = param_1[10];
  param_2[9] = fVar1 * *param_1 + fVar9 * param_1[3] + fVar8 * param_1[6] + param_1[9];
  param_2[10] = fVar1 * fVar3 + fVar9 * fVar6 + fVar8 * fVar11 + fVar7;
  param_2[0xb] = fVar1 * fVar10 + fVar9 * fVar4 + fVar8 * fVar2 + fVar5;
  fVar8 = param_2[0xd];
  fVar9 = param_2[0xe];
  fVar1 = param_2[0xc];
  fVar2 = param_1[2];
  fVar11 = param_1[8];
  fVar10 = param_1[1];
  fVar3 = param_1[5];
  fVar4 = param_1[7];
  fVar5 = param_1[4];
  fVar6 = param_1[0xb];
  fVar7 = param_1[10];
  param_2[0xc] = fVar1 * *param_1 + fVar8 * param_1[3] + fVar9 * param_1[6] + param_1[9];
  param_2[0xd] = fVar1 * fVar10 + fVar8 * fVar5 + fVar9 * fVar4 + fVar7;
  param_2[0xe] = fVar1 * fVar2 + fVar8 * fVar3 + fVar9 * fVar11 + fVar6;
  fVar8 = param_2[0x11];
  fVar9 = param_2[0x10];
  fVar1 = param_1[8];
  fVar2 = param_1[7];
  fVar11 = param_1[5];
  fVar10 = param_2[0xf];
  fVar3 = param_1[4];
  fVar4 = param_1[2];
  fVar5 = param_1[1];
  fVar6 = param_1[0xb];
  fVar7 = param_1[10];
  param_2[0xf] = fVar10 * *param_1 + fVar9 * param_1[3] + fVar8 * param_1[6] + param_1[9];
  param_2[0x10] = fVar10 * fVar5 + fVar9 * fVar3 + fVar8 * fVar2 + fVar7;
  param_2[0x11] = fVar10 * fVar4 + fVar9 * fVar11 + fVar8 * fVar1 + fVar6;
  fVar8 = param_2[0x13];
  fVar9 = param_2[0x12];
  fVar1 = param_2[0x14];
  fVar2 = param_1[2];
  fVar11 = param_1[1];
  fVar10 = param_1[5];
  fVar3 = param_1[8];
  fVar4 = param_1[4];
  fVar5 = param_1[7];
  fVar6 = param_1[0xb];
  fVar7 = param_1[10];
  param_2[0x12] = fVar9 * *param_1 + fVar8 * param_1[3] + fVar1 * param_1[6] + param_1[9];
  param_2[0x13] = fVar9 * fVar11 + fVar8 * fVar4 + fVar1 * fVar5 + fVar7;
  param_2[0x14] = fVar9 * fVar2 + fVar8 * fVar10 + fVar1 * fVar3 + fVar6;
  fVar8 = param_2[0x17];
  fVar9 = param_2[0x16];
  fVar1 = param_2[0x15];
  fVar2 = param_1[8];
  fVar11 = param_1[7];
  fVar10 = param_1[5];
  fVar3 = param_1[4];
  fVar4 = param_1[1];
  fVar5 = param_1[2];
  fVar6 = param_1[10];
  fVar7 = param_1[0xb];
  param_2[0x15] = fVar1 * *param_1 + fVar9 * param_1[3] + fVar8 * param_1[6] + param_1[9];
  param_2[0x16] = fVar1 * fVar4 + fVar9 * fVar3 + fVar8 * fVar11 + fVar6;
  param_2[0x17] = fVar1 * fVar5 + fVar9 * fVar10 + fVar8 * fVar2 + fVar7;
  return;
}


// ==== 381ca3b0 entry size=61 ====

void entry(undefined8 param_1,int param_2,undefined8 param_3)

{
  if (param_2 == 1) {
    FUN_381ca730();
  }
  FUN_381ca220(param_1,param_2,param_3);
  return;
}


// ==== 38230682 RtlLookupFunctionEntry size=6 ====

PRUNTIME_FUNCTION __stdcall
RtlLookupFunctionEntry(DWORD64 ControlPc,PDWORD64 ImageBase,PUNWIND_HISTORY_TABLE HistoryTable)

{
  PRUNTIME_FUNCTION p_Var1;
  
                    /* WARNING: Could not recover jumptable at 0x38230682. Too many branches */
                    /* WARNING: Treating indirect jump as call */
  p_Var1 = RtlLookupFunctionEntry(ControlPc,ImageBase,HistoryTable);
  return p_Var1;
}


