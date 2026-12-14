// ==== 381c9680 FUN_381c9680 size=134 ====

undefined8 FUN_381c9680(undefined4 param_1)

{
  switch(param_1) {
  default:
    return 0;
  case 0x14:
  case 0x15:
  case 0x16:
  case 0x1a:
  case 0x1b:
  case 0x1d:
  case 0x1e:
    return 0x1c;
  case 0x17:
    return 0x55;
  case 0x18:
  case 0x19:
    return 0x56;
  case 0x1c:
    return 0x41;
  case 0x1f:
  case 0x23:
    return 0x18;
  case 0x20:
  case 0x21:
    return 0x57;
  case 0x22:
    return 0x23;
  case 0x24:
    return 0xb;
  case 0x47:
  case 0x4d:
    return 0x28;
  case 0x4b:
    return 0x2d;
  case 0x6f:
    return 0x36;
  case 0x70:
    return 0x22;
  case 0x71:
    return 10;
  case 0x72:
    return 0x29;
  case 0x73:
    return 0x10;
  case 0x74:
    return 2;
  }
}


// ==== 381c4480 FUN_381c4480 size=1877 ====

undefined8 FUN_381c4480(longlong *param_1)

{
  longlong *plVar1;
  code *pcVar2;
  longlong *plVar3;
  int iVar4;
  int iVar5;
  void *pvVar6;
  longlong lVar7;
  undefined8 uVar8;
  longlong lVar9;
  undefined8 uVar10;
  uint uVar11;
  longlong lVar12;
  uint uVar13;
  longlong *local_res8;
  longlong *local_res10;
  longlong *local_res18;
  undefined8 local_res20;
  
  iVar5 = 0;
  local_res10 = (longlong *)0x0;
  local_res20 = 0;
  if (DAT_3865a9f8 == (void *)0x0) {
    pvVar6 = (void *)FUN_380db340(0xd80);
    if (pvVar6 == (void *)0x0) {
      DAT_3865a9f8 = (void *)0x0;
    }
    else {
      *(undefined1 *)((longlong)pvVar6 + 0xd78) = 0;
      memset(pvVar6,0,0xd78);
      *(undefined4 *)((longlong)pvVar6 + 0x2ac) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x2b0) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x298) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x29c) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x2a4) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x2c4) = 0xffffffff;
      *(undefined1 *)((longlong)pvVar6 + 0x275) = 1;
      *(undefined1 *)((longlong)pvVar6 + 0x285) = 1;
      DAT_3865a9f8 = pvVar6;
    }
  }
  lVar9 = *(longlong *)((longlong)DAT_3865a9f8 + 0x10);
  FUN_381bf9e0();
  if (DAT_3865a9f8 == (void *)0x0) {
    pvVar6 = (void *)FUN_380db340(0xd80);
    if (pvVar6 == (void *)0x0) {
      DAT_3865a9f8 = (void *)0x0;
    }
    else {
      *(undefined1 *)((longlong)pvVar6 + 0xd78) = 0;
      memset(pvVar6,0,0xd78);
      *(undefined4 *)((longlong)pvVar6 + 0x2ac) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x2b0) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x298) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x29c) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x2a4) = 0xffffffff;
      *(undefined4 *)((longlong)pvVar6 + 0x2c4) = 0xffffffff;
      *(undefined1 *)((longlong)pvVar6 + 0x275) = 1;
      *(undefined1 *)((longlong)pvVar6 + 0x285) = 1;
      DAT_3865a9f8 = pvVar6;
    }
  }
  plVar1 = *(longlong **)((longlong)DAT_3865a9f8 + 0x170);
  (**(code **)(*plVar1 + 0x40))(plVar1,*(undefined8 *)((longlong)DAT_3865a9f8 + 0x1e0),0);
  if (param_1 != (longlong *)0x0) {
    (**(code **)(*param_1 + 8))(param_1);
    local_res10 = param_1;
    goto LAB_381c4849;
  }
  local_res8 = (longlong *)0x0;
  iVar4 = (**(code **)(*plVar1 + 0x38))(plVar1,*(undefined4 *)(lVar9 + 8),&local_res8);
  if (iVar4 < 0) {
    return 0x80040905;
  }
  iVar4 = FUN_381c9cf0(local_res8,*(undefined4 *)(lVar9 + 0xc),*(undefined4 *)(lVar9 + 0x60),0,0x1d,
                       &local_res10);
  if (iVar4 < 0) {
    return 0x80040905;
  }
  if (*(int *)(lVar9 + 0xc) != 0) {
    local_res18 = (longlong *)0x0;
    iVar4 = (**(code **)*local_res10)(local_res10,&DAT_382710e8,&local_res18);
    if (-1 < iVar4) {
      if (local_res18 == (longlong *)0x0) goto LAB_381c4691;
      (**(code **)(*local_res18 + 0x38))(local_res18,&local_res8);
    }
    if (local_res18 != (longlong *)0x0) {
      (**(code **)(*local_res18 + 0x10))();
    }
  }
LAB_381c4691:
  plVar3 = local_res8;
  lVar7 = FUN_381be320();
  *(longlong **)(lVar7 + 0x178) = plVar3;
  if (-1 < iVar4) {
    uVar13 = 0;
    iVar4 = (**(code **)(*local_res8 + 0x38))(local_res8,0,&local_res18);
    while (-1 < iVar4) {
      if (local_res18 != (longlong *)0x0) {
        (**(code **)(*local_res18 + 0x10))();
        local_res18 = (longlong *)0x0;
      }
      uVar13 = uVar13 + 1;
      iVar4 = (**(code **)(*local_res8 + 0x38))(local_res8,uVar13,&local_res18);
    }
    uVar8 = SUB168(ZEXT816(8) * ZEXT416(uVar13),0);
    if (SUB168(ZEXT816(8) * ZEXT416(uVar13),8) != 0) {
      uVar8 = 0xffffffffffffffff;
    }
    lVar7 = FUN_380db340(uVar8);
    if (lVar7 == 0) {
      return 0x8007000e;
    }
    uVar11 = 0;
    if (uVar13 != 0) {
      lVar12 = lVar7;
      do {
        (**(code **)(*local_res8 + 0x38))(local_res8,uVar11,lVar12);
        uVar11 = uVar11 + 1;
        lVar12 = lVar12 + 8;
      } while (uVar11 < uVar13);
    }
    if (DAT_3865a9f8 == (void *)0x0) {
      pvVar6 = (void *)FUN_380db340(0xd80);
      if (pvVar6 == (void *)0x0) {
        DAT_3865a9f8 = (void *)0x0;
      }
      else {
        *(undefined1 *)((longlong)pvVar6 + 0xd78) = 0;
        memset(pvVar6,0,0xd78);
        *(undefined4 *)((longlong)pvVar6 + 0x2ac) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar6 + 0x2b0) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar6 + 0x298) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar6 + 0x29c) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar6 + 0x2a4) = 0xffffffff;
        *(undefined4 *)((longlong)pvVar6 + 0x2c4) = 0xffffffff;
        *(undefined1 *)((longlong)pvVar6 + 0x275) = 1;
        *(undefined1 *)((longlong)pvVar6 + 0x285) = 1;
        DAT_3865a9f8 = pvVar6;
      }
    }
    pvVar6 = DAT_3865a9f8;
    *(longlong *)((longlong)DAT_3865a9f8 + 0x180) = lVar7;
    *(uint *)((longlong)pvVar6 + 400) = uVar13;
    if (*(int *)(lVar9 + 0x50) == 0) {
      *(uint *)(lVar9 + 0x58) = *(uint *)(lVar9 + 0x58) | 2;
    }
    iVar4 = (**(code **)(*plVar1 + 0x50))(plVar1,local_res10,lVar9 + 0x18,&local_res20);
    if (-1 < iVar4) {
      if (iVar4 == 0x87a0001) {
        *(undefined1 *)(DAT_382e7530 + 0x2c305) = 1;
      }
LAB_381c4849:
      if (DAT_3865a9f8 == (void *)0x0) {
        pvVar6 = (void *)FUN_380db340(0xd80);
        if (pvVar6 == (void *)0x0) {
          DAT_3865a9f8 = (void *)0x0;
        }
        else {
          *(undefined1 *)((longlong)pvVar6 + 0xd78) = 0;
          memset(pvVar6,0,0xd78);
          *(undefined4 *)((longlong)pvVar6 + 0x2ac) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2b0) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x298) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x29c) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2a4) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2c4) = 0xffffffff;
          *(undefined1 *)((longlong)pvVar6 + 0x275) = 1;
          *(undefined1 *)((longlong)pvVar6 + 0x285) = 1;
          DAT_3865a9f8 = pvVar6;
        }
      }
      pvVar6 = DAT_3865a9f8;
      *(longlong **)((longlong)DAT_3865a9f8 + 0x198) = local_res10;
      *(undefined8 *)((longlong)pvVar6 + 0x1a0) = local_res20;
      if ((*(int *)(lVar9 + 0xc) == 1) && (*(int *)((longlong)pvVar6 + 0x278) == 0)) {
        *(undefined4 *)((longlong)pvVar6 + 0x278) = 10;
      }
      else if ((*(int *)(lVar9 + 0xc) == 0) && (*(int *)((longlong)pvVar6 + 0x278) == 10)) {
        *(undefined4 *)((longlong)pvVar6 + 0x278) = 0;
      }
      FUN_381c0e10();
      uVar8 = FUN_381c83f0(0);
      FUN_381c6570(uVar8,*(undefined4 *)(lVar9 + 8));
      FUN_381c3b20(*(undefined4 *)(lVar9 + 0xc));
      if (DAT_3865a9f8 == (void *)0x0) {
        pvVar6 = (void *)FUN_380db340(0xd80);
        if (pvVar6 == (void *)0x0) {
          DAT_3865a9f8 = (void *)0x0;
        }
        else {
          *(undefined1 *)((longlong)pvVar6 + 0xd78) = 0;
          memset(pvVar6,0,0xd78);
          *(undefined4 *)((longlong)pvVar6 + 0x2ac) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2b0) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x298) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x29c) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2a4) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2c4) = 0xffffffff;
          *(undefined1 *)((longlong)pvVar6 + 0x275) = 1;
          *(undefined1 *)((longlong)pvVar6 + 0x285) = 1;
          DAT_3865a9f8 = pvVar6;
        }
      }
      lVar7 = (longlong)DAT_3865a9f8 + 0x1c0;
      if (DAT_3865a9f8 == (void *)0x0) {
        pvVar6 = (void *)FUN_380db340(0xd80);
        if (pvVar6 == (void *)0x0) {
          DAT_3865a9f8 = (void *)0x0;
        }
        else {
          *(undefined1 *)((longlong)pvVar6 + 0xd78) = 0;
          memset(pvVar6,0,0xd78);
          *(undefined4 *)((longlong)pvVar6 + 0x2ac) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2b0) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x298) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x29c) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2a4) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2c4) = 0xffffffff;
          *(undefined1 *)((longlong)pvVar6 + 0x275) = 1;
          *(undefined1 *)((longlong)pvVar6 + 0x285) = 1;
          DAT_3865a9f8 = pvVar6;
        }
      }
      pvVar6 = DAT_3865a9f8;
      *(undefined1 *)((longlong)DAT_3865a9f8 + 0x284) = 1;
      iVar4 = 0;
      if (*(code **)((longlong)pvVar6 + 0x330) != (code *)0x0) {
        iVar4 = (**(code **)((longlong)pvVar6 + 0x330))
                          (*(undefined8 *)((longlong)pvVar6 + 0x198),lVar7,
                           *(undefined8 *)((longlong)pvVar6 + 0x3c0));
        pvVar6 = DAT_3865a9f8;
      }
      if (pvVar6 == (void *)0x0) {
        pvVar6 = (void *)FUN_380db340(0xd80);
        if (pvVar6 == (void *)0x0) {
          pvVar6 = (void *)0x0;
          DAT_3865a9f8 = (void *)0x0;
        }
        else {
          *(undefined1 *)((longlong)pvVar6 + 0xd78) = 0;
          memset(pvVar6,0,0xd78);
          *(undefined4 *)((longlong)pvVar6 + 0x2ac) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2b0) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x298) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x29c) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2a4) = 0xffffffff;
          *(undefined4 *)((longlong)pvVar6 + 0x2c4) = 0xffffffff;
          *(undefined1 *)((longlong)pvVar6 + 0x275) = 1;
          *(undefined1 *)((longlong)pvVar6 + 0x285) = 1;
          DAT_3865a9f8 = pvVar6;
        }
      }
      *(undefined1 *)((longlong)pvVar6 + 0x284) = 0;
      if (*(longlong *)((longlong)pvVar6 + 0x198) != 0) {
        if (iVar4 < 0) {
          if (iVar4 == -0x7ffbf6fd) {
            return 0x80040903;
          }
          return 0x80040907;
        }
        *(undefined1 *)((longlong)pvVar6 + 0x282) = 1;
        iVar4 = FUN_381c03d0(local_res10,lVar9);
        if (iVar4 < 0) {
          return 0x80040907;
        }
        lVar9 = FUN_381be320();
        *(undefined1 *)(lVar9 + 0x284) = 1;
        lVar9 = FUN_381be320();
        pcVar2 = *(code **)(lVar9 + 0x338);
        if (pcVar2 != (code *)0x0) {
          lVar9 = FUN_381be320();
          uVar8 = *(undefined8 *)(lVar9 + 0x3c8);
          uVar10 = FUN_381be8e0();
          iVar5 = (*pcVar2)(uVar10,local_res20,lVar7,uVar8);
        }
        lVar9 = FUN_381be320();
        *(undefined1 *)(lVar9 + 0x284) = 0;
        lVar9 = FUN_381be8e0();
        if (lVar9 != 0) {
          if (-1 < iVar5) {
            lVar9 = FUN_381be320();
            *(undefined1 *)(lVar9 + 0x283) = 1;
            return 0;
          }
          if (iVar5 == -0x7ffbf6fd) {
            return 0x80040903;
          }
          return 0x80040908;
        }
      }
      return 0x80004005;
    }
  }
  return 0x80040905;
}


