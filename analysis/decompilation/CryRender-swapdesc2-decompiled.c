// ==== 381bf9e0 FUN_381bf9e0 size=383 ====

/* WARNING: Removing unreachable block (ram,0x381bfb4b) */

undefined8 FUN_381bf9e0(void)

{
  void *pvVar1;
  longlong lVar2;
  
  if (DAT_3865a9f8 == (void *)0x0) {
    pvVar1 = (void *)FUN_380db340(0xd80);
    if (pvVar1 == (void *)0x0) {
      pvVar1 = (void *)0x0;
    }
    else {
      *(undefined1 *)((longlong)pvVar1 + 0xd78) = 0;
      memset(pvVar1,0,0xd78);
      *(undefined4 *)((longlong)pvVar1 + 0x2ac) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x2b0) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x298) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x29c) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x2a4) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x2c4) = 0xffffffff;
      *(undefined1 *)((longlong)pvVar1 + 0x275) = 1;
      *(undefined1 *)((longlong)pvVar1 + 0x285) = 1;
    }
    DAT_3865a9f8 = pvVar1;
  }
  if (*(longlong *)((longlong)DAT_3865a9f8 + 0x170) != 0) {
    return 0;
  }
  FUN_381c9ca0(&DAT_38270b60);
  if (DAT_3865a9f8 == (void *)0x0) {
    pvVar1 = (void *)FUN_380db340(0xd80);
    if (pvVar1 == (void *)0x0) {
      pvVar1 = (void *)0x0;
    }
    else {
      *(undefined1 *)((longlong)pvVar1 + 0xd78) = 0;
      memset(pvVar1,0,0xd78);
      *(undefined4 *)((longlong)pvVar1 + 0x2ac) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x2b0) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x298) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x29c) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x2a4) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar1 + 0x2c4) = 0xffffffff;
      *(undefined1 *)((longlong)pvVar1 + 0x275) = 1;
      *(undefined1 *)((longlong)pvVar1 + 0x285) = 1;
    }
    DAT_3865a9f8 = pvVar1;
  }
  *(undefined8 *)((longlong)DAT_3865a9f8 + 0x170) = 0;
  lVar2 = FUN_381be320();
  *(undefined1 *)(lVar2 + 0x168) = 0;
  return 0x80040901;
}


// ==== 381c03d0 FUN_381c03d0 size=731 ====

ulonglong FUN_381c03d0(longlong *param_1,longlong param_2)

{
  undefined8 uVar1;
  uint uVar2;
  void *_Dst;
  ulonglong uVar3;
  longlong lVar4;
  ulonglong uVar5;
  longlong *local_res18;
  undefined8 local_res20;
  undefined8 local_b8;
  undefined8 local_b0;
  undefined4 local_a8;
  undefined4 local_a4;
  undefined4 local_a0;
  undefined4 local_9c;
  undefined4 local_98;
  uint local_94;
  undefined4 local_90;
  undefined4 local_8c;
  undefined4 local_88;
  undefined4 local_84;
  undefined4 local_80;
  undefined4 local_78;
  undefined4 local_74;
  undefined4 local_70;
  undefined4 local_6c;
  undefined4 local_68;
  undefined4 local_64;
  undefined4 local_60;
  undefined4 local_5c;
  undefined4 local_58;
  undefined4 local_48;
  undefined4 local_44;
  
  if (DAT_3865a9f8 == (void *)0x0) {
    _Dst = (void *)FUN_380db340(0xd80);
    if (_Dst == (void *)0x0) {
      DAT_3865a9f8 = (void *)0x0;
    }
    else {
      *(undefined1 *)((longlong)_Dst + 0xd78) = 0;
      memset(_Dst,0,0xd78);
      *(undefined4 *)((longlong)_Dst + 0x2ac) = 0xffffffff;
      *(undefined4 *)((longlong)_Dst + 0x2b0) = 0xffffffff;
      *(undefined4 *)((longlong)_Dst + 0x298) = 0xffffffff;
      *(undefined4 *)((longlong)_Dst + 0x29c) = 0xffffffff;
      *(undefined4 *)((longlong)_Dst + 0x2a4) = 0xffffffff;
      *(undefined4 *)((longlong)_Dst + 0x2c4) = 0xffffffff;
      *(undefined1 *)((longlong)_Dst + 0x275) = 1;
      *(undefined1 *)((longlong)_Dst + 0x285) = 1;
      DAT_3865a9f8 = _Dst;
    }
  }
  local_b0 = 0;
  local_b8 = 0;
  uVar3 = (**(code **)(**(longlong **)((longlong)DAT_3865a9f8 + 0x1a0) + 0x48))
                    (*(longlong **)((longlong)DAT_3865a9f8 + 0x1a0),0,&DAT_38256638,&local_res18);
  if (-1 < (int)uVar3) {
    (**(code **)(*local_res18 + 0x60))(local_res18,&local_48);
    local_68 = 0;
    local_64 = DAT_3824cca0;
    local_6c = local_44;
    local_70 = local_48;
    local_78 = 0;
    local_74 = 0;
    (**(code **)(*param_1 + 0xf0))(param_1,1,&local_78);
    uVar2 = (**(code **)(*param_1 + 0x260))(param_1,local_res18,0,&local_b8);
    uVar3 = (ulonglong)uVar2;
    if (local_res18 != (longlong *)0x0) {
      (**(code **)(*local_res18 + 0x10))();
      local_res18 = (longlong *)0x0;
    }
    uVar1 = local_b8;
    if (-1 < (int)uVar2) {
      lVar4 = FUN_381be320();
      *(undefined8 *)(lVar4 + 0x1b8) = uVar1;
      if (*(int *)(param_2 + 0x6c) != 0) {
        local_a8 = local_48;
        local_a4 = local_44;
        local_98 = *(undefined4 *)(param_2 + 0x70);
        local_94 = *(uint *)(param_2 + 0x34);
        local_res20 = 0;
        local_90 = *(undefined4 *)(param_2 + 0x38);
        local_a0 = 1;
        local_9c = 1;
        local_8c = 0;
        local_88 = 0x40;
        local_84 = 0;
        local_80 = 0;
        uVar3 = (**(code **)(*param_1 + 0x248))(param_1,&local_a8,0,&local_res20);
        uVar1 = local_res20;
        if ((int)uVar3 < 0) {
          return uVar3;
        }
        lVar4 = FUN_381be320();
        *(undefined8 *)(lVar4 + 0x1a8) = uVar1;
        local_60 = local_98;
        local_5c = 3;
        if (1 < local_94) {
          local_5c = 5;
        }
        local_58 = 0;
        uVar5 = (**(code **)(*param_1 + 0x268))(param_1,local_res20,&local_60,&local_b0);
        uVar1 = local_b0;
        uVar3 = uVar5 & 0xffffffff;
        if ((int)uVar5 < 0) {
          return uVar5;
        }
        lVar4 = FUN_381be320();
        *(undefined8 *)(lVar4 + 0x1b0) = uVar1;
      }
      lVar4 = FUN_381be320();
      local_b0 = *(undefined8 *)(lVar4 + 0x1b0);
      (**(code **)(*param_1 + 0xc0))(param_1,1,&local_b8);
    }
  }
  return uVar3;
}


// ==== 381c5b90 FUN_381c5b90 size=2108 ====

int FUN_381c5b90(byte param_1,int param_2,int param_3,int param_4,int param_5)

{
  int iVar1;
  int iVar2;
  void *pvVar3;
  longlong lVar4;
  undefined4 local_158;
  undefined4 local_154;
  undefined4 local_14c;
  undefined4 local_148;
  undefined4 local_144;
  undefined4 local_140;
  undefined4 local_13c;
  undefined4 local_138;
  undefined4 local_134;
  undefined4 local_130;
  undefined4 local_12c;
  undefined4 local_128;
  uint local_124;
  undefined4 local_120;
  undefined4 local_11c;
  undefined4 local_118;
  undefined4 local_108 [2];
  undefined4 local_100;
  undefined4 local_fc;
  undefined4 local_f8;
  uint local_f4;
  int local_f0;
  int local_ec;
  int local_e8;
  int local_e4;
  undefined4 local_d8;
  uint local_c8;
  undefined4 local_c0;
  undefined4 local_b4;
  undefined1 local_88 [112];
  
  if (DAT_3865a9f8 == (void *)0x0) {
    pvVar3 = (void *)FUN_380db340();
    if (pvVar3 == (void *)0x0) {
      DAT_3865a9f8 = (void *)0x0;
    }
    else {
      *(undefined1 *)((longlong)pvVar3 + 0xd78) = 0;
      memset(pvVar3,0,0xd78);
      *(undefined4 *)((longlong)pvVar3 + 0x2ac) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar3 + 0x2b0) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar3 + 0x298) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar3 + 0x29c) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar3 + 0x2a4) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar3 + 0x2c4) = 0xffffffff;
      *(undefined1 *)((longlong)pvVar3 + 0x275) = 1;
      *(undefined1 *)((longlong)pvVar3 + 0x285) = 1;
      DAT_3865a9f8 = pvVar3;
    }
  }
  pvVar3 = DAT_3865a9f8;
  if (*(char *)((longlong)DAT_3865a9f8 + 0x284) == '\0') {
    *(undefined1 *)((longlong)DAT_3865a9f8 + 0x281) = 1;
    local_158 = 0;
    local_154 = 0;
    local_14c = 2;
    local_144 = 2;
    local_140 = 0;
    local_148 = 1;
    if ((param_1 == 0) && ((param_2 == 0 || (param_3 == 0)))) {
      local_13c = 0;
    }
    else {
      local_13c = 2;
    }
    local_138 = 2;
    local_134 = 2;
    local_130 = 0;
    local_12c = 2;
    local_128 = 2;
    local_124 = -(uint)(param_4 != 0) & 2;
    local_120 = 0;
    local_11c = 0;
    local_118 = 2;
    memset(local_108,0,0x78);
    local_108[0] = 0;
    local_c8 = (uint)param_1;
    local_d8 = 1;
    local_c0 = 0x4d;
    if (param_4 != 0) {
      local_c0 = 0x4b;
    }
    local_e8 = (param_5 != 0x20) + 0x15;
    local_e4 = (DAT_382e6ad0 != 0) + 1;
    local_f8 = 0x16;
    local_fc = 1;
    local_b4 = 0x80000000;
    if (*(int *)(DAT_382e7530 + 0x28788) != 0) {
      local_b4 = 0;
    }
    local_f4 = 2;
    *(undefined1 *)((longlong)pvVar3 + 0x2bf) = 1;
    local_f0 = param_2;
    local_ec = param_3;
    if (*(int *)((longlong)pvVar3 + 0x2b4) != 0) {
      lVar4 = FUN_381be320();
      local_f0 = *(int *)(lVar4 + 0x2b4);
      local_13c = 1;
      pvVar3 = DAT_3865a9f8;
    }
    if (pvVar3 == (void *)0x0) {
      pvVar3 = (void *)FUN_380db340(0xd80);
      if (pvVar3 == (void *)0x0) {
        pvVar3 = (void *)0x0;
        DAT_3865a9f8 = (void *)0x0;
      }
      else {
        *(undefined1 *)((longlong)pvVar3 + 0xd78) = 0;
        memset(pvVar3,0,0xd78);
        *(undefined4 *)((longlong)pvVar3 + 0x2ac) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2b0) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x298) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x29c) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2a4) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2c4) = 0xffffffff;
        *(undefined1 *)((longlong)pvVar3 + 0x275) = 1;
        *(undefined1 *)((longlong)pvVar3 + 0x285) = 1;
        DAT_3865a9f8 = pvVar3;
      }
    }
    if (*(int *)((longlong)pvVar3 + 0x2b8) != 0) {
      lVar4 = FUN_381be320();
      local_ec = *(int *)(lVar4 + 0x2b8);
      local_13c = 1;
      pvVar3 = DAT_3865a9f8;
    }
    if (pvVar3 == (void *)0x0) {
      pvVar3 = (void *)FUN_380db340(0xd80);
      if (pvVar3 == (void *)0x0) {
        pvVar3 = (void *)0x0;
        DAT_3865a9f8 = (void *)0x0;
      }
      else {
        *(undefined1 *)((longlong)pvVar3 + 0xd78) = 0;
        memset(pvVar3,0,0xd78);
        *(undefined4 *)((longlong)pvVar3 + 0x2ac) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2b0) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x298) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x29c) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2a4) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2c4) = 0xffffffff;
        *(undefined1 *)((longlong)pvVar3 + 0x275) = 1;
        *(undefined1 *)((longlong)pvVar3 + 0x285) = 1;
        DAT_3865a9f8 = pvVar3;
      }
    }
    if (*(int *)((longlong)pvVar3 + 0x29c) != -1) {
      lVar4 = FUN_381be320();
      local_100 = *(undefined4 *)(lVar4 + 0x29c);
      local_14c = 1;
      pvVar3 = DAT_3865a9f8;
    }
    if (pvVar3 == (void *)0x0) {
      pvVar3 = (void *)FUN_380db340(0xd80);
      if (pvVar3 == (void *)0x0) {
        pvVar3 = (void *)0x0;
        DAT_3865a9f8 = (void *)0x0;
      }
      else {
        *(undefined1 *)((longlong)pvVar3 + 0xd78) = 0;
        memset(pvVar3,0,0xd78);
        *(undefined4 *)((longlong)pvVar3 + 0x2ac) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2b0) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x298) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x29c) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2a4) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2c4) = 0xffffffff;
        *(undefined1 *)((longlong)pvVar3 + 0x275) = 1;
        *(undefined1 *)((longlong)pvVar3 + 0x285) = 1;
        DAT_3865a9f8 = pvVar3;
      }
    }
    if (*(char *)((longlong)pvVar3 + 0x2a8) != '\0') {
      local_c8 = 0;
      lVar4 = FUN_381be320();
      if (*(int *)(lVar4 + 0x2b4) == 0) {
        lVar4 = FUN_381be320();
        if (*(int *)(lVar4 + 0x2b8) == 0) {
          local_13c = 0;
        }
        pvVar3 = DAT_3865a9f8;
      }
      else {
        pvVar3 = DAT_3865a9f8;
      }
    }
    if (pvVar3 == (void *)0x0) {
      pvVar3 = (void *)FUN_380db340(0xd80);
      if (pvVar3 == (void *)0x0) {
        pvVar3 = (void *)0x0;
        DAT_3865a9f8 = (void *)0x0;
      }
      else {
        *(undefined1 *)((longlong)pvVar3 + 0xd78) = 0;
        memset(pvVar3,0,0xd78);
        *(undefined4 *)((longlong)pvVar3 + 0x2ac) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2b0) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x298) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x29c) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2a4) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2c4) = 0xffffffff;
        *(undefined1 *)((longlong)pvVar3 + 0x275) = 1;
        *(undefined1 *)((longlong)pvVar3 + 0x285) = 1;
        DAT_3865a9f8 = pvVar3;
      }
    }
    if (*(char *)((longlong)pvVar3 + 0x2a0) != '\0') {
      local_c8 = 1;
    }
    if (*(char *)((longlong)pvVar3 + 700) != '\0') {
      local_fc = 1;
      local_14c = 1;
    }
    if (*(char *)((longlong)pvVar3 + 0x2bd) != '\0') {
      local_fc = 2;
      local_14c = 1;
    }
    if (*(char *)((longlong)pvVar3 + 0x2be) != '\0') {
      local_fc = 4;
      local_14c = 1;
    }
    if (*(char *)((longlong)pvVar3 + 0x2bf) == '\0') {
      lVar4 = FUN_381be320();
      if (*(char *)(lVar4 + 0x2c0) == '\0') {
        lVar4 = FUN_381be320();
        pvVar3 = DAT_3865a9f8;
        if (*(char *)(lVar4 + 0x2c1) != '\0') {
          local_f4 = local_f4 | 0x20;
          local_140 = 1;
        }
      }
      else {
        local_f4 = local_f4 | 0x40;
        local_140 = 1;
        pvVar3 = DAT_3865a9f8;
      }
    }
    else {
      local_f4 = local_f4 | 0x50;
      local_140 = 1;
    }
    if (pvVar3 == (void *)0x0) {
      pvVar3 = (void *)FUN_380db340(0xd80);
      if (pvVar3 == (void *)0x0) {
        pvVar3 = (void *)0x0;
        DAT_3865a9f8 = (void *)0x0;
      }
      else {
        *(undefined1 *)((longlong)pvVar3 + 0xd78) = 0;
        memset(pvVar3,0,0xd78);
        *(undefined4 *)((longlong)pvVar3 + 0x2ac) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2b0) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x298) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x29c) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2a4) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2c4) = 0xffffffff;
        *(undefined1 *)((longlong)pvVar3 + 0x275) = 1;
        *(undefined1 *)((longlong)pvVar3 + 0x285) = 1;
        DAT_3865a9f8 = pvVar3;
      }
    }
    if (*(int *)((longlong)pvVar3 + 0x2c4) == 0) {
      local_b4 = 0x80000000;
      local_118 = 1;
    }
    else {
      lVar4 = FUN_381be320();
      pvVar3 = DAT_3865a9f8;
      if (*(int *)(lVar4 + 0x2c4) == 1) {
        local_b4 = 0;
        local_118 = 1;
      }
    }
    if (pvVar3 == (void *)0x0) {
      pvVar3 = (void *)FUN_380db340(0xd80);
      if (pvVar3 == (void *)0x0) {
        pvVar3 = (void *)0x0;
        DAT_3865a9f8 = (void *)0x0;
      }
      else {
        *(undefined1 *)((longlong)pvVar3 + 0xd78) = 0;
        memset(pvVar3,0,0xd78);
        *(undefined4 *)((longlong)pvVar3 + 0x2ac) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2b0) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x298) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x29c) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2a4) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar3 + 0x2c4) = 0xffffffff;
        *(undefined1 *)((longlong)pvVar3 + 0x275) = 1;
        *(undefined1 *)((longlong)pvVar3 + 0x285) = 1;
        DAT_3865a9f8 = pvVar3;
      }
    }
    if (*(int *)((longlong)pvVar3 + 0x298) != -1) {
      lVar4 = FUN_381be320();
      if (*(int *)(lVar4 + 0x298) == 9) {
        local_108[0] = 0;
        local_158 = 1;
      }
      else {
        lVar4 = FUN_381be320();
        if (*(int *)(lVar4 + 0x298) == 10) {
          local_108[0] = 1;
          local_158 = 1;
          memset(local_88,0,0x70);
          FUN_381c9870(&local_100,local_88);
          memcpy(&local_100,local_88,0x70);
        }
      }
    }
    iVar1 = FUN_381c91d0(local_108,local_108,&local_158);
    if ((iVar1 < 0) && (DAT_382e6ab4 == 0)) {
      FUN_381c0870(iVar1);
    }
    else {
      iVar2 = FUN_381c4be0(local_108,0,0,0,0);
      iVar1 = 0;
      if (iVar2 < 0) {
        iVar1 = iVar2;
      }
    }
  }
  else {
    iVar1 = -0x7fffbffb;
  }
  return iVar1;
}


