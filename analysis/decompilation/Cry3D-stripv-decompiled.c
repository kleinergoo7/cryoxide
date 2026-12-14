// ==== 300d1ac0 FUN_300d1ac0 size=374 ====

void FUN_300d1ac0(longlong param_1,undefined8 param_2,undefined8 param_3,uint param_4,
                 undefined8 param_5,void *param_6)

{
  ulonglong uVar1;
  longlong lVar2;
  longlong lVar3;
  longlong lVar4;
  undefined8 uVar5;
  longlong lVar6;
  undefined8 local_28;
  longlong local_20;
  undefined1 local_18 [16];
  
  if (param_4 < 4) {
    return;
  }
  FUN_300d16e0(param_1,param_2,param_3,param_4,param_5,param_6);
  *(undefined8 *)(param_1 + 0x38) = param_2;
  memcpy((void *)(param_1 + 0xe8),param_6,0x30);
  FUN_300ce9e0(DAT_3022b918,param_1);
  (**(code **)(*DAT_3022b8d8 + 0x98))(DAT_3022b8d8,param_1);
  FUN_300cd720(param_1,param_3,param_4);
  uVar1 = *(ulonglong *)(param_1 + 0x38);
  local_28 = CONCAT44(*(undefined4 *)(param_1 + 0x104),*(undefined4 *)(param_1 + 0xf4));
  local_20 = CONCAT44(local_20._4_4_,*(undefined4 *)(param_1 + 0x114));
  *(undefined4 *)(param_1 + 0xdc) = *(undefined4 *)(param_1 + 0xf4);
  *(undefined4 *)(param_1 + 0xe0) = *(undefined4 *)(param_1 + 0x104);
  *(undefined4 *)(param_1 + 0xe4) = *(undefined4 *)(param_1 + 0x114);
  lVar2 = DAT_3022b918;
  lVar3 = *(longlong *)(DAT_3022b918 + 8);
  lVar6 = DAT_3022b918;
  if (*(longlong *)(DAT_3022b918 + 8) != 0) {
    do {
      if (*(ulonglong *)(lVar3 + 0x20) < uVar1) {
        lVar4 = *(longlong *)(lVar3 + 0x18);
      }
      else {
        lVar4 = *(longlong *)(lVar3 + 0x10);
        lVar6 = lVar3;
      }
      lVar3 = lVar4;
    } while (lVar4 != 0);
    if ((lVar6 != DAT_3022b918) && (*(ulonglong *)(lVar6 + 0x20) <= uVar1)) goto LAB_300d1bf7;
  }
  local_28 = uVar1;
  local_20 = param_1;
  FUN_300efbd0(DAT_3022b918,local_18,&local_28);
LAB_300d1bf7:
  uVar5 = FUN_300cf6a0(lVar2,param_1);
  *(undefined8 *)(param_1 + 0x58) = uVar5;
  (**(code **)(*DAT_3022b8d8 + 0x88))(DAT_3022b8d8,param_1);
  return;
}


// ==== 300cc930 FUN_300cc930 size=18 ====

void FUN_300cc930(longlong param_1,void *param_2)

{
  memcpy((void *)(param_1 + 0xa0),param_2,0x38);
  return;
}


