// ==== 300cd550 FUN_300cd550 size=324 ====

undefined8 * FUN_300cd550(undefined8 *param_1)

{
  longlong *plVar1;
  
  *param_1 = CWaterWaveRenderNode::vftable;
  *(undefined4 *)((longlong)param_1 + 0xc) = 0;
  *(undefined1 *)(param_1 + 3) = 100;
  *(undefined1 *)((longlong)param_1 + 0x19) = 100;
  param_1[2] = 0;
  *(undefined4 *)(param_1 + 1) = 0;
  *(undefined1 *)((longlong)param_1 + 0x1a) = 0;
  *(undefined1 *)((longlong)param_1 + 0x1b) = 0;
  param_1[4] = 0;
  param_1[5] = 0;
  param_1[6] = 0;
  param_1[7] = 0xffffffffffffffff;
  *(undefined4 *)(param_1 + 8) = 0xbf800000;
  param_1[9] = 0;
  param_1[10] = 0;
  param_1[0xb] = 0;
  *(undefined4 *)((longlong)param_1 + 0xac) = 0x40a00000;
  *(undefined4 *)(param_1 + 0x16) = 0x40000000;
  *(undefined4 *)((longlong)param_1 + 0xb4) = 0x41000000;
  *(undefined4 *)(param_1 + 0x17) = 0x40000000;
  *(undefined4 *)((longlong)param_1 + 0xbc) = 0x3f400000;
  *(undefined4 *)(param_1 + 0x18) = 0x3ecccccd;
  *(undefined4 *)((longlong)param_1 + 0xc4) = 0x40a00000;
  *(undefined4 *)(param_1 + 0x19) = 0xbf800000;
  *(undefined4 *)((longlong)param_1 + 0xcc) = 0xbf800000;
  *(undefined4 *)(param_1 + 0x1a) = 0;
  *(undefined4 *)((longlong)param_1 + 0xd4) = 0x3f800000;
  *(undefined4 *)((longlong)param_1 + 0xdc) = 0;
  *(undefined4 *)(param_1 + 0x1c) = 0;
  *(undefined4 *)((longlong)param_1 + 0xe4) = 0;
  *(undefined4 *)(param_1 + 0x23) = 0;
  *(undefined4 *)((longlong)param_1 + 0x11c) = 0;
  *(undefined4 *)(param_1 + 0x24) = 0;
  *(undefined4 *)((longlong)param_1 + 0x124) = 0;
  *(undefined4 *)(param_1 + 0x25) = 0;
  *(undefined4 *)((longlong)param_1 + 300) = 0;
  plVar1 = (longlong *)
           (**(code **)(*DAT_3022b928 + 0x18))(DAT_3022b928,"Materials/Ocean/water_wave",0,0);
  if (plVar1 != (longlong *)0x0) {
    (**(code **)(*plVar1 + 8))(plVar1);
  }
  if ((longlong *)param_1[10] != (longlong *)0x0) {
    (**(code **)(*(longlong *)param_1[10] + 0x10))();
  }
  param_1[10] = plVar1;
  return param_1;
}


