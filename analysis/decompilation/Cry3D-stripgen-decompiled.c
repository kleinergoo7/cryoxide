// ==== 300ccbf0 FUN_300ccbf0 size=1168 ====

void FUN_300ccbf0(longlong param_1)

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
  float local_b8;
  float local_b4;
  float local_b0;
  
  fVar8 = DAT_301cb568;
  *(undefined4 *)(param_1 + 0x13c) = *(undefined4 *)(param_1 + 0x124);
  *(undefined4 *)(param_1 + 0x140) = *(undefined4 *)(param_1 + 0x128);
  *(undefined4 *)(param_1 + 0x144) = *(undefined4 *)(param_1 + 300);
  *(undefined4 *)(param_1 + 0x130) = *(undefined4 *)(param_1 + 0x118);
  *(undefined4 *)(param_1 + 0x134) = *(undefined4 *)(param_1 + 0x11c);
  *(undefined4 *)(param_1 + 0x138) = *(undefined4 *)(param_1 + 0x120);
  fVar4 = DAT_301cb568;
  fVar2 = DAT_301cb564;
  fVar1 = *(float *)(param_1 + 0x130);
  if (fVar1 < *(float *)(param_1 + 0x13c) || fVar1 == *(float *)(param_1 + 0x13c)) {
    fVar2 = (*(float *)(param_1 + 0x13c) - fVar1) * DAT_301cb568;
    fVar8 = (*(float *)(param_1 + 0x140) - *(float *)(param_1 + 0x134)) * DAT_301cb568;
    fVar1 = (*(float *)(param_1 + 0x144) - *(float *)(param_1 + 0x138)) * DAT_301cb568;
    fVar9 = fVar8 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0xec) & DAT_301cb540) +
            fVar2 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0xe8) & DAT_301cb540) +
            fVar1 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0xf0) & DAT_301cb540);
    fVar5 = fVar8 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0xfc) & DAT_301cb540) +
            fVar2 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0xf8) & DAT_301cb540) +
            fVar1 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0x100) & DAT_301cb540);
    fVar6 = fVar8 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0x10c) & DAT_301cb540) +
            fVar2 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0x108) & DAT_301cb540) +
            fVar1 * (float)(double)((ulonglong)(double)*(float *)(param_1 + 0x110) & DAT_301cb540);
    fVar1 = (*(float *)(param_1 + 0x130) + *(float *)(param_1 + 0x13c)) * DAT_301cb568;
    fVar7 = (*(float *)(param_1 + 0x138) + *(float *)(param_1 + 0x144)) * DAT_301cb568;
    fVar2 = (*(float *)(param_1 + 0x134) + *(float *)(param_1 + 0x140)) * DAT_301cb568;
    fVar3 = *(float *)(param_1 + 0xec) * fVar2 + *(float *)(param_1 + 0xe8) * fVar1 +
            *(float *)(param_1 + 0xf0) * fVar7 + *(float *)(param_1 + 0xf4);
    fVar8 = *(float *)(param_1 + 0xfc) * fVar2 + *(float *)(param_1 + 0xf8) * fVar1 +
            *(float *)(param_1 + 0x100) * fVar7 + *(float *)(param_1 + 0x104);
    local_b4 = fVar8 + fVar5;
    local_b0 = *(float *)(param_1 + 0x10c) * fVar2 + *(float *)(param_1 + 0x108) * fVar1 +
               *(float *)(param_1 + 0x110) * fVar7 + *(float *)(param_1 + 0x114);
    local_b8 = fVar3 + fVar9;
    fVar2 = local_b0 - fVar6;
    local_b0 = local_b0 + fVar6;
    *(float *)(param_1 + 0x130) = fVar3 - fVar9;
    *(float *)(param_1 + 0x134) = fVar8 - fVar5;
  }
  else {
    *(float *)(param_1 + 0x130) = DAT_301cb564;
    local_b8 = DAT_301cb560;
    *(float *)(param_1 + 0x134) = fVar2;
    local_b4 = local_b8;
    local_b0 = local_b8;
    fVar4 = fVar8;
  }
  *(float *)(param_1 + 0x138) = fVar2;
  *(float *)(param_1 + 0x13c) = local_b8;
  *(float *)(param_1 + 0x140) = local_b4;
  *(float *)(param_1 + 0x144) = local_b0;
  *(float *)(param_1 + 0xa0) = (*(float *)(param_1 + 0x130) + *(float *)(param_1 + 0x13c)) * fVar4;
  *(float *)(param_1 + 0xa4) = (*(float *)(param_1 + 0x140) + *(float *)(param_1 + 0x134)) * fVar4;
  *(float *)(param_1 + 0xa8) = (*(float *)(param_1 + 0x144) + *(float *)(param_1 + 0x138)) * fVar4;
  return;
}


