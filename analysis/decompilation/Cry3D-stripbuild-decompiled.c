// ==== 300cd720 FUN_300cd720 size=3749 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

void FUN_300cd720(longlong param_1,longlong param_2,uint param_3)

{
  float fVar1;
  float *pfVar2;
  float *pfVar3;
  float *pfVar4;
  ulonglong uVar5;
  float *pfVar6;
  float fVar7;
  float fVar8;
  float fVar9;
  float fVar10;
  float fVar11;
  float fVar12;
  float fVar13;
  float fVar14;
  float fVar15;
  float fVar16;
  float fVar17;
  float fVar18;
  float fVar19;
  float fVar20;
  float fVar21;
  float fVar22;
  float fVar23;
  float fVar24;
  float fVar25;
  float fVar26;
  float fVar27;
  float fVar28;
  float fVar29;
  float fVar30;
  float fVar31;
  float fVar32;
  float fVar33;
  float fVar34;
  float local_1c8;
  float local_1c4;
  float local_1c0 [2];
  float local_1b8;
  float local_1b4;
  float local_1b0 [2];
  float local_1a8;
  float local_1a4;
  float local_1a0 [2];
  float local_198;
  float local_194;
  float local_190 [2];
  float local_188;
  float local_184;
  float local_180;
  float local_17c;
  float local_178;
  float local_174;
  float local_170;
  float local_16c;
  float local_168;
  float local_164;
  float local_160;
  float local_15c;
  float local_158;
  float local_154;
  float local_150;
  float local_14c;
  float local_148;
  float local_144;
  float local_140;
  float local_13c;
  float local_138;
  float local_134;
  float local_130;
  float local_12c;
  float local_128;
  float local_124;
  float local_120;
  float local_11c;
  float local_118;
  float local_114;
  float local_110;
  float local_10c;
  float local_108;
  float local_104;
  float local_100;
  float local_fc;
  float local_f8;
  float local_f4;
  float local_f0;
  float local_ec;
  float local_e8;
  float local_e4;
  float local_e0;
  float local_dc;
  float local_d8;
  float local_d4;
  float local_d0;
  float local_cc;
  
  *(undefined4 *)(param_1 + 0x40) = 0;
  *(undefined4 *)(param_1 + 0x118) = 0;
  *(undefined4 *)(param_1 + 0x11c) = 0;
  *(undefined4 *)(param_1 + 0x120) = 0;
  *(undefined4 *)(param_1 + 0x124) = 0;
  *(undefined4 *)(param_1 + 0x128) = 0;
  *(undefined4 *)(param_1 + 300) = 0;
  memcpy(&local_f8,(void *)(param_1 + 0xe8),0x30);
  fVar12 = local_e4 * local_d0 - local_d4 * local_e0;
  local_188 = local_d8 * local_e4;
  local_184 = local_e8 * local_d4;
  fVar16 = local_f0 * local_d4 - local_f4 * local_d0;
  local_180 = local_f4 * local_d8;
  fVar15 = local_f4 * local_e0 - local_f0 * local_e4;
  fVar7 = DAT_301cb550 / (fVar16 * local_e8 + fVar12 * local_f8 + fVar15 * local_d8);
  fVar13 = (local_184 - local_188) * fVar7;
  fVar12 = fVar12 * fVar7;
  fVar16 = fVar16 * fVar7;
  fVar14 = (local_f8 * local_e4 - local_f4 * local_e8) * fVar7;
  fVar15 = fVar15 * fVar7;
  fVar29 = ((local_dc * local_d0 * local_f4 + local_cc * local_f0 * local_e4 +
            local_ec * local_e0 * local_d4) -
           (local_cc * local_e0 * local_f4 + local_ec * local_d0 * local_e4 +
           local_dc * local_f0 * local_d4)) * fVar7;
  fVar25 = (local_d8 * local_e0 - local_e8 * local_d0) * fVar7;
  fVar21 = (local_f8 * local_d0 - local_f0 * local_d8) * fVar7;
  fVar27 = (local_f0 * local_e8 - local_f8 * local_e0) * fVar7;
  fVar20 = ((local_cc * local_e0 * local_f8 + local_ec * local_d0 * local_e8 +
            local_dc * local_f0 * local_d8) -
           (local_dc * local_d0 * local_f8 + local_cc * local_f0 * local_e8 +
           local_ec * local_e0 * local_d8)) * fVar7;
  fVar33 = (local_180 - local_f8 * local_d4) * fVar7;
  fVar7 = ((local_f8 * local_d4 * local_dc + local_188 * local_ec + local_f4 * local_e8 * local_cc)
          - (local_180 * local_dc + local_184 * local_ec + local_f8 * local_e4 * local_cc)) * fVar7;
  if (param_3 != 0) {
    pfVar6 = (float *)(param_2 + 0x18);
    uVar5 = (ulonglong)((param_3 - 1 >> 2) + 1);
    do {
      fVar1 = pfVar6[-6];
      fVar8 = pfVar6[-5];
      fVar9 = pfVar6[-4];
      fVar23 = fVar16 * fVar8 + fVar12 * fVar1 + fVar15 * fVar9 + fVar29;
      fVar22 = fVar21 * fVar8 + fVar25 * fVar1 + fVar27 * fVar9 + fVar20;
      fVar34 = fVar33 * fVar8 + fVar13 * fVar1 + fVar14 * fVar9 + fVar7;
      fVar1 = pfVar6[-3];
      fVar8 = pfVar6[-2];
      fVar9 = pfVar6[-1];
      fVar28 = fVar16 * fVar8 + fVar12 * fVar1 + fVar15 * fVar9 + fVar29;
      fVar24 = fVar21 * fVar8 + fVar25 * fVar1 + fVar27 * fVar9 + fVar20;
      fVar26 = fVar33 * fVar8 + fVar13 * fVar1 + fVar14 * fVar9 + fVar7;
      fVar1 = *pfVar6;
      fVar8 = pfVar6[1];
      fVar9 = pfVar6[2];
      fVar32 = fVar16 * fVar8 + fVar12 * fVar1 + fVar15 * fVar9 + fVar29;
      fVar30 = fVar21 * fVar8 + fVar25 * fVar1 + fVar27 * fVar9 + fVar20;
      fVar31 = fVar33 * fVar8 + fVar13 * fVar1 + fVar14 * fVar9 + fVar7;
      fVar1 = pfVar6[3];
      fVar8 = pfVar6[4];
      fVar9 = pfVar6[5];
      fVar17 = fVar16 * fVar8 + fVar12 * fVar1 + fVar15 * fVar9 + fVar29;
      fVar18 = fVar21 * fVar8 + fVar25 * fVar1 + fVar27 * fVar9 + fVar20;
      fVar19 = fVar33 * fVar8 + fVar13 * fVar1 + fVar14 * fVar9 + fVar7;
      local_1c8 = fVar32;
      local_1c4 = fVar30;
      local_1c0[0] = fVar31;
      local_1b8 = fVar28;
      local_1b4 = fVar24;
      local_1b0[0] = fVar26;
      local_1a8 = fVar17;
      local_1a4 = fVar18;
      local_1a0[0] = fVar19;
      local_198 = fVar23;
      local_194 = fVar22;
      local_190[0] = fVar34;
      local_17c = fVar32;
      local_178 = fVar30;
      local_174 = fVar31;
      local_164 = fVar28;
      local_160 = fVar24;
      local_15c = fVar26;
      local_104 = fVar23;
      local_100 = fVar22;
      local_fc = fVar34;
      fVar8 = ceilf((fVar22 + fVar23 + fVar34) * _DAT_301d1e28);
      fVar1 = *(float *)(param_1 + 0x40);
      fVar9 = ceilf((fVar24 + fVar28 + fVar26) * _DAT_301d1e28);
      fVar10 = ceilf((fVar30 + fVar32 + fVar31) * _DAT_301d1e28);
      fVar11 = ceilf((fVar18 + fVar17 + fVar19) * _DAT_301d1e28);
      pfVar4 = (float *)(param_1 + 0x120);
      *(float *)(param_1 + 0x40) = fVar8 + fVar1 + fVar9 + fVar10 + fVar11;
      if (fVar34 < *pfVar4) {
        pfVar4 = local_190;
      }
      pfVar2 = (float *)(param_1 + 0x11c);
      if (fVar22 < *pfVar2) {
        pfVar2 = &local_194;
      }
      if (*(float *)(param_1 + 0x118) <= fVar23) {
        pfVar3 = (float *)(param_1 + 0x118);
      }
      else {
        pfVar3 = &local_198;
      }
      local_148 = *pfVar2;
      local_14c = *pfVar3;
      local_144 = *pfVar4;
      *(float *)(param_1 + 0x118) = *pfVar3;
      *(float *)(param_1 + 0x11c) = local_148;
      pfVar4 = (float *)(param_1 + 300);
      *(float *)(param_1 + 0x120) = local_144;
      if (*pfVar4 <= fVar34 && fVar34 != *pfVar4) {
        pfVar4 = local_190;
      }
      pfVar2 = (float *)(param_1 + 0x128);
      if (*pfVar2 <= fVar22 && fVar22 != *pfVar2) {
        pfVar2 = &local_194;
      }
      if (fVar23 < *(float *)(param_1 + 0x124) || fVar23 == *(float *)(param_1 + 0x124)) {
        pfVar3 = (float *)(param_1 + 0x124);
      }
      else {
        pfVar3 = &local_198;
      }
      local_118 = *pfVar2;
      local_11c = *pfVar3;
      local_114 = *pfVar4;
      *(float *)(param_1 + 0x124) = *pfVar3;
      *(float *)(param_1 + 0x128) = local_118;
      pfVar4 = (float *)(param_1 + 0x120);
      *(float *)(param_1 + 300) = local_114;
      if (fVar26 < *pfVar4) {
        pfVar4 = local_1b0;
      }
      pfVar2 = (float *)(param_1 + 0x11c);
      if (fVar24 < *pfVar2) {
        pfVar2 = &local_1b4;
      }
      if (*(float *)(param_1 + 0x118) <= fVar28) {
        pfVar3 = (float *)(param_1 + 0x118);
      }
      else {
        pfVar3 = &local_1b8;
      }
      local_130 = *pfVar2;
      local_134 = *pfVar3;
      local_12c = *pfVar4;
      *(float *)(param_1 + 0x118) = *pfVar3;
      *(float *)(param_1 + 0x11c) = local_130;
      pfVar4 = (float *)(param_1 + 300);
      *(float *)(param_1 + 0x120) = local_12c;
      if (*pfVar4 <= fVar26 && fVar26 != *pfVar4) {
        pfVar4 = local_1b0;
      }
      pfVar2 = (float *)(param_1 + 0x128);
      if (*pfVar2 <= fVar24 && fVar24 != *pfVar2) {
        pfVar2 = &local_1b4;
      }
      if (fVar28 < *(float *)(param_1 + 0x124) || fVar28 == *(float *)(param_1 + 0x124)) {
        pfVar3 = (float *)(param_1 + 0x124);
      }
      else {
        pfVar3 = &local_1b8;
      }
      local_16c = *pfVar2;
      local_170 = *pfVar3;
      local_168 = *pfVar4;
      *(float *)(param_1 + 0x124) = *pfVar3;
      *(float *)(param_1 + 0x128) = local_16c;
      pfVar4 = (float *)(param_1 + 0x120);
      *(float *)(param_1 + 300) = local_168;
      if (fVar31 < *pfVar4) {
        pfVar4 = local_1c0;
      }
      pfVar2 = (float *)(param_1 + 0x11c);
      if (fVar30 < *pfVar2) {
        pfVar2 = &local_1c4;
      }
      if (*(float *)(param_1 + 0x118) <= fVar32) {
        pfVar3 = (float *)(param_1 + 0x118);
      }
      else {
        pfVar3 = &local_1c8;
      }
      local_154 = *pfVar2;
      local_158 = *pfVar3;
      local_150 = *pfVar4;
      *(float *)(param_1 + 0x118) = *pfVar3;
      *(float *)(param_1 + 0x11c) = local_154;
      pfVar4 = (float *)(param_1 + 300);
      *(float *)(param_1 + 0x120) = local_150;
      if (*pfVar4 <= fVar31 && fVar31 != *pfVar4) {
        pfVar4 = local_1c0;
      }
      pfVar2 = (float *)(param_1 + 0x128);
      if (*pfVar2 <= fVar30 && fVar30 != *pfVar2) {
        pfVar2 = &local_1c4;
      }
      if (fVar32 < *(float *)(param_1 + 0x124) || fVar32 == *(float *)(param_1 + 0x124)) {
        pfVar3 = (float *)(param_1 + 0x124);
      }
      else {
        pfVar3 = &local_1c8;
      }
      local_13c = *pfVar2;
      local_140 = *pfVar3;
      local_138 = *pfVar4;
      *(float *)(param_1 + 0x124) = *pfVar3;
      *(float *)(param_1 + 0x128) = local_13c;
      pfVar4 = (float *)(param_1 + 0x120);
      *(float *)(param_1 + 300) = local_138;
      if (fVar19 < *pfVar4) {
        pfVar4 = local_1a0;
      }
      pfVar2 = (float *)(param_1 + 0x11c);
      if (fVar18 < *pfVar2) {
        pfVar2 = &local_1a4;
      }
      if (*(float *)(param_1 + 0x118) <= fVar17) {
        pfVar3 = (float *)(param_1 + 0x118);
      }
      else {
        pfVar3 = &local_1a8;
      }
      local_124 = *pfVar2;
      local_128 = *pfVar3;
      local_120 = *pfVar4;
      *(float *)(param_1 + 0x118) = *pfVar3;
      *(float *)(param_1 + 0x11c) = local_124;
      pfVar4 = (float *)(param_1 + 300);
      *(float *)(param_1 + 0x120) = local_120;
      if (*pfVar4 <= fVar19 && fVar19 != *pfVar4) {
        pfVar4 = local_1a0;
      }
      pfVar2 = (float *)(param_1 + 0x128);
      if (*pfVar2 <= fVar18 && fVar18 != *pfVar2) {
        pfVar2 = &local_1a4;
      }
      if (fVar17 < *(float *)(param_1 + 0x124) || fVar17 == *(float *)(param_1 + 0x124)) {
        pfVar3 = (float *)(param_1 + 0x124);
      }
      else {
        pfVar3 = &local_1a8;
      }
      local_10c = *pfVar2;
      pfVar6 = pfVar6 + 0xc;
      uVar5 = uVar5 - 1;
      local_110 = *pfVar3;
      local_108 = *pfVar4;
      *(float *)(param_1 + 0x124) = *pfVar3;
      *(float *)(param_1 + 0x128) = local_10c;
      *(float *)(param_1 + 300) = local_108;
    } while (uVar5 != 0);
  }
  *(float *)(param_1 + 0x40) = *(float *)(param_1 + 0x40) / (float)(param_3 >> 2);
  FUN_300ccbf0(param_1);
  return;
}


// ==== 300d16e0 FUN_300d16e0 size=984 ====

void FUN_300d16e0(longlong param_1,undefined8 param_2,longlong param_3,uint param_4,
                 undefined4 *param_5,void *param_6)

{
  undefined8 *puVar1;
  ulonglong *puVar2;
  longlong lVar3;
  undefined4 *puVar4;
  ulonglong uVar5;
  longlong lVar6;
  longlong lVar7;
  ulonglong uVar8;
  undefined4 *puVar9;
  undefined4 *puVar10;
  ulonglong uVar11;
  ulonglong local_res8;
  undefined4 local_48;
  undefined4 local_44;
  undefined4 local_40;
  
  lVar7 = *(longlong *)(param_1 + 0x48);
  uVar11 = (ulonglong)param_4;
  if (lVar7 != 0) {
    FUN_3008a410(lVar7 + 0x48);
    FUN_301c0060(lVar7);
    *(undefined8 *)(param_1 + 0x48) = 0;
  }
  puVar1 = (undefined8 *)FUN_301c0010(0xa0);
  if (puVar1 == (undefined8 *)0x0) {
    puVar1 = (undefined8 *)0x0;
  }
  else {
    puVar1[9] = 0;
    puVar1[10] = 0;
    *(undefined4 *)((longlong)puVar1 + 0x74) = 0x40a00000;
    puVar1[0xb] = 0;
    *(undefined4 *)(puVar1 + 0xf) = 0x40000000;
    *(undefined4 *)((longlong)puVar1 + 0x7c) = 0x41000000;
    *(undefined4 *)(puVar1 + 0x10) = 0x40000000;
    *(undefined4 *)((longlong)puVar1 + 0x84) = 0x3f400000;
    *(undefined4 *)(puVar1 + 0x11) = 0x3ecccccd;
    *(undefined4 *)((longlong)puVar1 + 0x8c) = 0x40a00000;
    *(undefined4 *)(puVar1 + 0x12) = 0xbf800000;
    *(undefined4 *)((longlong)puVar1 + 0x94) = 0xbf800000;
    *(undefined4 *)(puVar1 + 0x13) = 0;
    *(undefined4 *)((longlong)puVar1 + 0x9c) = 0x3f800000;
  }
  *(undefined8 **)(param_1 + 0x48) = puVar1;
  *puVar1 = param_2;
  *(undefined8 *)(*(longlong *)(param_1 + 0x48) + 8) = *(undefined8 *)(param_1 + 0x50);
  *(undefined4 *)(*(longlong *)(param_1 + 0x48) + 0x60) = *param_5;
  *(undefined4 *)(*(longlong *)(param_1 + 0x48) + 100) = param_5[1];
  *(uint *)(*(longlong *)(param_1 + 0x48) + 0x40) = param_4;
  lVar7 = *(longlong *)(param_1 + 0x48);
  puVar9 = *(undefined4 **)(lVar7 + 0x50);
  lVar3 = (longlong)puVar9 - *(longlong *)(lVar7 + 0x48);
  lVar3 = lVar3 / 6 + (lVar3 >> 0x3f);
  uVar8 = (lVar3 >> 1) - (lVar3 >> 0x3f);
  if (uVar11 < uVar8) {
    puVar10 = (undefined4 *)(*(longlong *)(lVar7 + 0x48) + uVar11 * 0xc);
    if (puVar10 != puVar9) {
      lVar3 = SUB168(SEXT816(0x2aaaaaaaaaaaaaab) * SEXT816(0),8);
      lVar3 = (lVar3 >> 1) - (lVar3 >> 0x3f);
      if (0 < lVar3) {
        lVar6 = (longlong)puVar9 - (longlong)puVar10;
        puVar9 = puVar10;
        do {
          lVar3 = lVar3 + -1;
          puVar10 = puVar9 + 3;
          *puVar9 = *(undefined4 *)(lVar6 + (longlong)puVar9);
          puVar9[1] = *(undefined4 *)(lVar6 + -8 + (longlong)puVar10);
          puVar9[2] = *(undefined4 *)(lVar6 + -4 + (longlong)puVar10);
          puVar9 = puVar10;
        } while (0 < lVar3);
      }
      *(undefined4 **)(lVar7 + 0x50) = puVar10;
    }
  }
  else {
    uVar5 = uVar11 - uVar8;
    if (uVar5 != 0) {
      if ((ulonglong)((*(longlong *)(lVar7 + 0x58) - (longlong)puVar9) / 0xc) < uVar5) {
        local_res8 = uVar8;
        param_5 = (undefined4 *)uVar5;
        puVar2 = (ulonglong *)&param_5;
        if (uVar5 <= uVar8) {
          puVar2 = &local_res8;
        }
        local_res8 = *puVar2 + uVar8;
        if (0x1555555555555555 < local_res8) {
          puts("out of memory\n");
                    /* WARNING: Subroutine does not return */
          exit(1);
        }
        if (local_res8 == 0) {
          param_5 = (undefined4 *)0x0;
        }
        else {
          param_5 = (undefined4 *)FUN_30003480(local_res8 * 0xc);
        }
        puVar4 = param_5;
        for (puVar10 = *(undefined4 **)(lVar7 + 0x48); puVar10 != puVar9; puVar10 = puVar10 + 3) {
          if (puVar4 != (undefined4 *)0x0) {
            *puVar4 = *puVar10;
            puVar4[1] = puVar10[1];
            puVar4[2] = puVar10[2];
          }
          puVar4 = puVar4 + 3;
        }
        if (uVar5 == 1) {
          if (puVar4 != (undefined4 *)0x0) {
            *puVar4 = local_48;
            puVar4[1] = local_44;
            puVar4[2] = local_40;
          }
          puVar4 = puVar4 + 3;
        }
        else {
          for (; uVar5 != 0; uVar5 = uVar5 - 1) {
            if (puVar4 != (undefined4 *)0x0) {
              *puVar4 = local_48;
              puVar4[1] = local_44;
              puVar4[2] = local_40;
            }
            puVar4 = puVar4 + 3;
          }
        }
        puVar10 = *(undefined4 **)(lVar7 + 0x50);
        if (puVar9 != puVar10) {
          lVar3 = (longlong)puVar9 - (longlong)puVar4;
          do {
            if (puVar4 != (undefined4 *)0x0) {
              *puVar4 = *(undefined4 *)(lVar3 + (longlong)puVar4);
              puVar4[1] = *(undefined4 *)(lVar3 + 4 + (longlong)puVar4);
              puVar4[2] = *(undefined4 *)(lVar3 + 8 + (longlong)puVar4);
            }
            puVar4 = puVar4 + 3;
          } while ((undefined4 *)(lVar3 + (longlong)puVar4) != puVar10);
        }
        FUN_3017cd50(lVar7 + 0x48);
        *(undefined4 **)(lVar7 + 0x48) = param_5;
        *(undefined4 **)(lVar7 + 0x50) = puVar4;
        *(undefined4 **)(lVar7 + 0x58) = param_5 + local_res8 * 3;
      }
      else {
        FUN_30019dd0(lVar7 + 0x48,puVar9,uVar5,&local_48,&param_5);
      }
    }
  }
  lVar7 = 0;
  if (param_4 != 0) {
    do {
      lVar6 = lVar7 + 0xc;
      uVar11 = uVar11 - 1;
      lVar3 = *(longlong *)(*(longlong *)(param_1 + 0x48) + 0x48);
      *(undefined4 *)(lVar3 + -0xc + lVar6) = *(undefined4 *)(lVar7 + param_3);
      *(undefined4 *)(lVar3 + -8 + lVar6) = *(undefined4 *)(lVar7 + 4 + param_3);
      *(undefined4 *)(lVar3 + -4 + lVar6) = *(undefined4 *)(lVar7 + 8 + param_3);
      lVar7 = lVar6;
    } while (uVar11 != 0);
  }
  memcpy((void *)(*(longlong *)(param_1 + 0x48) + 0x10),param_6,0x30);
  memcpy((void *)(*(longlong *)(param_1 + 0x48) + 0x68),(void *)(param_1 + 0xa0),0x38);
  return;
}


