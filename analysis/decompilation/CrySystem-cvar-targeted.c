// ==== 36565c50 FUN_36565c50 size=385 ====

undefined8 * FUN_36565c50(uint param_1)

{
  char cVar1;
  longlong lVar2;
  ulonglong uVar3;
  char *pcVar4;
  char *pcVar5;
  
  DAT_367c01b0._0_1_ = '\0';
  if ((param_1 >> 9 & 1) != 0) {
    lVar2 = -1;
    pcVar5 = (char *)&DAT_367c01b0;
    do {
      pcVar4 = pcVar5;
      if (lVar2 == 0) break;
      lVar2 = lVar2 + -1;
      pcVar4 = pcVar5 + 1;
      cVar1 = *pcVar5;
      pcVar5 = pcVar4;
    } while (cVar1 != '\0');
    *(undefined8 *)(pcVar4 + -1) = s_SAVEGAME__367726c0._0_8_;
    *(undefined2 *)(pcVar4 + 7) = s_SAVEGAME__367726c0._8_2_;
    pcVar4[9] = s_SAVEGAME__367726c0[10];
  }
  if ((param_1 >> 0xb & 1) != 0) {
    lVar2 = -1;
    pcVar5 = (char *)&DAT_367c01b0;
    do {
      pcVar4 = pcVar5;
      if (lVar2 == 0) break;
      lVar2 = lVar2 + -1;
      pcVar4 = pcVar5 + 1;
      cVar1 = *pcVar5;
      pcVar5 = pcVar4;
    } while (cVar1 != '\0');
    *(undefined8 *)(pcVar4 + -1) = s_READONLY__367726d0._0_8_;
    *(undefined2 *)(pcVar4 + 7) = s_READONLY__367726d0._8_2_;
    pcVar4[9] = s_READONLY__367726d0[10];
  }
  if ((param_1 >> 8 & 1) != 0) {
    lVar2 = -1;
    pcVar5 = (char *)&DAT_367c01b0;
    do {
      pcVar4 = pcVar5;
      if (lVar2 == 0) break;
      lVar2 = lVar2 + -1;
      pcVar4 = pcVar5 + 1;
      cVar1 = *pcVar5;
      pcVar5 = pcVar4;
    } while (cVar1 != '\0');
    *(undefined8 *)(pcVar4 + -1) = s_DUMPTODISK__367726e0._0_8_;
    *(undefined4 *)(pcVar4 + 7) = s_DUMPTODISK__367726e0._8_4_;
    pcVar4[0xb] = s_DUMPTODISK__367726e0[0xc];
  }
  if ((param_1 >> 0xc & 1) != 0) {
    lVar2 = -1;
    pcVar5 = (char *)&DAT_367c01b0;
    do {
      pcVar4 = pcVar5;
      if (lVar2 == 0) break;
      lVar2 = lVar2 + -1;
      pcVar4 = pcVar5 + 1;
      cVar1 = *pcVar5;
      pcVar5 = pcVar4;
    } while (cVar1 != '\0');
    *(undefined8 *)(pcVar4 + -1) = s_REQUIRE_LEVEL_RELOAD__367726f0._0_8_;
    *(undefined8 *)(pcVar4 + 7) = s_REQUIRE_LEVEL_RELOAD__367726f0._8_8_;
    *(undefined4 *)(pcVar4 + 0xf) = s_REQUIRE_LEVEL_RELOAD__367726f0._16_4_;
    *(undefined2 *)(pcVar4 + 0x13) = s_REQUIRE_LEVEL_RELOAD__367726f0._20_2_;
    pcVar4[0x15] = s_REQUIRE_LEVEL_RELOAD__367726f0[0x16];
  }
  if ((param_1 >> 0xd & 1) != 0) {
    lVar2 = -1;
    pcVar5 = (char *)&DAT_367c01b0;
    do {
      pcVar4 = pcVar5;
      if (lVar2 == 0) break;
      lVar2 = lVar2 + -1;
      pcVar4 = pcVar5 + 1;
      cVar1 = *pcVar5;
      pcVar5 = pcVar4;
    } while (cVar1 != '\0');
    *(undefined8 *)(pcVar4 + -1) = s_REQUIRE_APP_RESTART__36772708._0_8_;
    *(undefined8 *)(pcVar4 + 7) = s_REQUIRE_APP_RESTART__36772708._8_8_;
    *(undefined4 *)(pcVar4 + 0xf) = s_REQUIRE_APP_RESTART__36772708._16_4_;
    *(undefined2 *)(pcVar4 + 0x13) = s_REQUIRE_APP_RESTART__36772708._20_2_;
  }
  if ((param_1 >> 0x13 & 1) != 0) {
    lVar2 = -1;
    pcVar5 = (char *)&DAT_367c01b0;
    do {
      pcVar4 = pcVar5;
      if (lVar2 == 0) break;
      lVar2 = lVar2 + -1;
      pcVar4 = pcVar5 + 1;
      cVar1 = *pcVar5;
      pcVar5 = pcVar4;
    } while (cVar1 != '\0');
    *(undefined8 *)(pcVar4 + -1) = s_RESTRICTEDMODE__36772720._0_8_;
    *(undefined8 *)(pcVar4 + 7) = s_RESTRICTEDMODE__36772720._8_8_;
    pcVar4[0xf] = s_RESTRICTEDMODE__36772720[0x10];
  }
  if ((char)DAT_367c01b0 != '\0') {
    uVar3 = 0xffffffffffffffff;
    pcVar5 = (char *)&DAT_367c01b0;
    do {
      if (uVar3 == 0) break;
      uVar3 = uVar3 - 1;
      cVar1 = *pcVar5;
      pcVar5 = pcVar5 + 1;
    } while (cVar1 != '\0');
    (&DAT_367c01ad)[~uVar3] = 0;
  }
  return &DAT_367c01b0;
}


// ==== 36575aa0 FUN_36575aa0 size=1646 ====

/* WARNING: Type propagation algorithm not settling */

void FUN_36575aa0(longlong param_1,char *param_2,char *param_3,char *param_4)

{
  char cVar1;
  byte bVar2;
  bool bVar3;
  int iVar4;
  undefined8 *puVar5;
  byte *pbVar6;
  byte *pbVar7;
  byte *pbVar8;
  longlong lVar9;
  undefined8 uVar10;
  longlong lVar11;
  ulonglong uVar12;
  byte *pbVar13;
  uint uVar14;
  longlong lVar15;
  char *pcVar16;
  longlong lVar17;
  longlong lVar18;
  bool bVar19;
  undefined1 uVar20;
  undefined1 local_78;
  int local_70;
  undefined4 uStack_6c;
  byte *local_68;
  byte *local_60;
  undefined8 local_58;
  undefined8 local_50;
  undefined8 local_48;
  undefined8 local_40;
  undefined8 local_38;
  
  bVar3 = false;
  iVar4 = _stricmp(param_4,"default");
  lVar11 = 0;
  if (iVar4 == 0) {
    lVar15 = param_1 + 8;
    if (*param_2 == '\0') {
      if (param_3 == (char *)0x0) {
        lVar11 = 0;
      }
      else {
        uVar12 = 0xffffffffffffffff;
        pcVar16 = param_3;
        do {
          if (uVar12 == 0) break;
          uVar12 = uVar12 - 1;
          cVar1 = *pcVar16;
          pcVar16 = pcVar16 + 1;
        } while (cVar1 != '\0');
        lVar11 = ~uVar12 - 1;
      }
      FUN_36506cc0(param_1 + 0x68,param_3,lVar11);
      iVar4 = atoi(param_3);
      pbVar13 = (byte *)(param_1 + 0x38);
      pbVar6 = *(byte **)(param_1 + 0x40);
      pbVar8 = pbVar13;
      if (*(byte **)(param_1 + 0x40) != (byte *)0x0) {
        do {
          if (*(int *)(pbVar6 + 0x20) < iVar4) {
            pbVar7 = *(byte **)(pbVar6 + 0x18);
          }
          else {
            pbVar7 = *(byte **)(pbVar6 + 0x10);
            pbVar8 = pbVar6;
          }
          pbVar6 = pbVar7;
        } while (pbVar7 != (byte *)0x0);
        if (pbVar8 == pbVar13) goto LAB_36575b6c;
        if (iVar4 < *(int *)(pbVar8 + 0x20)) {
          pbVar8 = pbVar13;
        }
      }
      if (pbVar8 != pbVar13) {
        return;
      }
LAB_36575b6c:
      if (DAT_367b66f4 == 0) {
        FUN_36522420();
      }
      puVar5 = (undefined8 *)(*DAT_367b66f8)(0x30,&local_68);
      DAT_367b66e8 = DAT_367b66e8 + 0x30;
      DAT_367b66d8 = DAT_367b66d8 + (longlong)local_68;
      DAT_367b66f0 = DAT_367b66f0 + 1;
      if (puVar5 == (undefined8 *)0x0) {
        puVar5 = (undefined8 *)0x0;
      }
      else {
        puVar5[4] = 0;
        local_50 = 0;
        local_48 = 0;
        local_40 = 0;
        local_38 = 0;
        *puVar5 = 0;
        *(undefined1 *)puVar5 = 0;
        puVar5[1] = 0;
        puVar5[2] = puVar5;
        puVar5[3] = puVar5;
        *(undefined1 *)(puVar5 + 5) = local_78;
      }
      local_68 = pbVar13;
      pbVar6 = *(byte **)(param_1 + 0x40);
      while (pbVar6 != (byte *)0x0) {
        if (*(int *)(pbVar6 + 0x20) < iVar4) {
          pbVar6 = *(byte **)(pbVar6 + 0x18);
        }
        else {
          local_68 = pbVar6;
          pbVar6 = *(byte **)(pbVar6 + 0x10);
        }
      }
      if ((local_68 == pbVar13) || (iVar4 < *(int *)(local_68 + 0x20))) {
        local_60 = (byte *)CONCAT44(local_60._4_4_,iVar4);
        local_58 = 0;
        FUN_36578de0(pbVar13,&local_70,&local_68,&local_60);
        local_68 = (byte *)CONCAT44(uStack_6c,local_70);
      }
      *(undefined8 **)(local_68 + 0x28) = puVar5;
      return;
    }
  }
  else {
    iVar4 = sscanf(param_4,"%d");
    if (iVar4 != 1) {
      (**(code **)(**(longlong **)(DAT_367b66d0 + 0x88) + 0x20))
                (*(longlong **)(DAT_367b66d0 + 0x88),
                 "Error: ConsoleVariableGroup [%s] is no valid group",param_4);
      return;
    }
    pbVar13 = (byte *)(param_1 + 0x38);
    pbVar6 = *(byte **)(param_1 + 0x40);
    pbVar8 = pbVar13;
    if (*(byte **)(param_1 + 0x40) == (byte *)0x0) {
LAB_36575ca9:
      if (pbVar8 == pbVar13) goto LAB_36575cb2;
    }
    else {
      do {
        if (*(int *)(pbVar6 + 0x20) < local_70) {
          pbVar7 = *(byte **)(pbVar6 + 0x18);
        }
        else {
          pbVar7 = *(byte **)(pbVar6 + 0x10);
          pbVar8 = pbVar6;
        }
        pbVar6 = pbVar7;
      } while (pbVar7 != (byte *)0x0);
      if (pbVar8 != pbVar13) {
        if (local_70 < *(int *)(pbVar8 + 0x20)) {
          pbVar8 = pbVar13;
        }
        goto LAB_36575ca9;
      }
LAB_36575cb2:
      if (DAT_367b66f4 == 0) {
        FUN_36522420();
      }
      puVar5 = (undefined8 *)(*DAT_367b66f8)(0x30,&local_68);
      DAT_367b66e8 = DAT_367b66e8 + 0x30;
      DAT_367b66d8 = DAT_367b66d8 + (longlong)local_68;
      DAT_367b66f0 = DAT_367b66f0 + 1;
      if (puVar5 == (undefined8 *)0x0) {
        puVar5 = (undefined8 *)0x0;
      }
      else {
        puVar5[4] = 0;
        local_50 = 0;
        local_48 = 0;
        local_40 = 0;
        local_38 = 0;
        *puVar5 = 0;
        *(undefined1 *)puVar5 = 0;
        puVar5[1] = 0;
        puVar5[2] = puVar5;
        puVar5[3] = puVar5;
        *(undefined1 *)(puVar5 + 5) = local_78;
      }
      pbVar8 = pbVar13;
      pbVar6 = *(byte **)(param_1 + 0x40);
      while (pbVar6 != (byte *)0x0) {
        if (*(int *)(pbVar6 + 0x20) < local_70) {
          pbVar6 = *(byte **)(pbVar6 + 0x18);
        }
        else {
          pbVar8 = pbVar6;
          pbVar6 = *(byte **)(pbVar6 + 0x10);
        }
      }
      if ((pbVar8 == pbVar13) || (local_70 < *(int *)(pbVar8 + 0x20))) {
        local_50 = CONCAT44(local_50._4_4_,local_70);
        local_48 = 0;
        local_68 = pbVar8;
        FUN_36578de0(pbVar13,&local_60,&local_68,&local_50);
        pbVar8 = local_60;
      }
      *(undefined8 **)(pbVar8 + 0x28) = puVar5;
    }
    pbVar8 = pbVar13;
    pbVar6 = *(byte **)(param_1 + 0x40);
    while (pbVar6 != (byte *)0x0) {
      if (*(int *)(pbVar6 + 0x20) < local_70) {
        pbVar6 = *(byte **)(pbVar6 + 0x18);
      }
      else {
        pbVar8 = pbVar6;
        pbVar6 = *(byte **)(pbVar6 + 0x10);
      }
    }
    if ((pbVar8 == pbVar13) || (local_70 < *(int *)(pbVar8 + 0x20))) {
      local_50 = CONCAT44(local_50._4_4_,local_70);
      local_48 = 0;
      local_60 = pbVar8;
      FUN_36578de0(pbVar13,&local_68,&local_60,&local_50);
      pbVar8 = local_68;
    }
    lVar15 = *(longlong *)(pbVar8 + 0x28);
    bVar3 = true;
    if (*param_2 == '\0') {
      return;
    }
  }
  if (lVar15 == 0) {
    return;
  }
  FUN_36507450(&local_60,param_2);
  lVar9 = *(longlong *)(lVar15 + 8);
  lVar18 = lVar15;
  if (*(longlong *)(lVar15 + 8) == 0) {
LAB_36575e9a:
    bVar19 = lVar18 == lVar15;
  }
  else {
    do {
      pbVar13 = *(byte **)(lVar9 + 0x20);
      lVar17 = (longlong)local_60 - (longlong)pbVar13;
      do {
        bVar2 = *pbVar13;
        uVar14 = (uint)pbVar13[lVar17];
        if (bVar2 != uVar14) break;
        pbVar13 = pbVar13 + 1;
      } while (uVar14 != 0);
      if ((int)(bVar2 - uVar14) < 0) {
        lVar17 = *(longlong *)(lVar9 + 0x18);
      }
      else {
        lVar17 = *(longlong *)(lVar9 + 0x10);
        lVar18 = lVar9;
      }
      lVar9 = lVar17;
    } while (lVar17 != 0);
    bVar19 = lVar18 == lVar15;
    if (!bVar19) {
      pbVar13 = local_60;
      do {
        bVar2 = *pbVar13;
        uVar14 = (uint)pbVar13[*(longlong *)(lVar18 + 0x20) - (longlong)local_60];
        if (bVar2 != uVar14) break;
        pbVar13 = pbVar13 + 1;
      } while (uVar14 != 0);
      if ((int)(bVar2 - uVar14) < 0) {
        lVar18 = lVar15;
      }
      goto LAB_36575e9a;
    }
  }
  pbVar13 = local_60 + -0xc;
  if ((-1 < *(int *)pbVar13) && (iVar4 = *(int *)pbVar13 + -1, *(int *)pbVar13 = iVar4, iVar4 < 1))
  {
    DAT_367b4fd0 = DAT_367b4fd0 + (-0xd - *(int *)(local_60 + -4));
    if (DAT_367b66f4 == 0) {
      FUN_36522420();
    }
    lVar9 = (*DAT_367b6710)(pbVar13);
    DAT_367b66e0 = DAT_367b66e0 + lVar9;
  }
  if (!bVar19) {
    lVar9 = **(longlong **)(DAT_367b66d0 + 0x88);
    uVar10 = (**(code **)(*(longlong *)(param_1 + -0x38) + 0x60))(param_1 + -0x38);
    (**(code **)(lVar9 + 0x20))
              (*(undefined8 *)(DAT_367b66d0 + 0x88),
               "Error: ConsoleVariableGroup \'%s\' key \'%s\' specified mutliple times",uVar10,
               param_2);
  }
  FUN_36507450(&local_68,param_2);
  uVar10 = FUN_365787e0(lVar15,&local_68);
  if (param_3 != (char *)0x0) {
    uVar12 = 0xffffffffffffffff;
    pcVar16 = param_3;
    do {
      if (uVar12 == 0) break;
      uVar12 = uVar12 - 1;
      cVar1 = *pcVar16;
      pcVar16 = pcVar16 + 1;
    } while (cVar1 != '\0');
    lVar11 = ~uVar12 - 1;
  }
  FUN_36506cc0(uVar10,param_3,lVar11);
  pbVar13 = local_68;
  if ((-1 < *(int *)(local_68 + -0xc)) &&
     (iVar4 = *(int *)(local_68 + -0xc) + -1, *(int *)(local_68 + -0xc) = iVar4, iVar4 < 1)) {
    DAT_367b4fd0 = DAT_367b4fd0 + (-0xd - *(int *)(local_68 + -4));
    if (DAT_367b66f4 == 0) {
      FUN_36522420();
    }
    lVar11 = (*DAT_367b6710)(pbVar13 + -0xc);
    DAT_367b66e0 = DAT_367b66e0 + lVar11;
  }
  if (!bVar3) {
    return;
  }
  FUN_36507450(&local_60,param_2);
  lVar11 = param_1 + 8;
  lVar15 = *(longlong *)(param_1 + 0x10);
  lVar9 = lVar11;
  if (*(longlong *)(param_1 + 0x10) != 0) {
    do {
      pbVar13 = *(byte **)(lVar15 + 0x20);
      lVar18 = (longlong)local_60 - (longlong)pbVar13;
      do {
        bVar2 = *pbVar13;
        uVar14 = (uint)pbVar13[lVar18];
        if (bVar2 != uVar14) break;
        pbVar13 = pbVar13 + 1;
      } while (uVar14 != 0);
      if ((int)(bVar2 - uVar14) < 0) {
        lVar18 = *(longlong *)(lVar15 + 0x18);
      }
      else {
        lVar18 = *(longlong *)(lVar15 + 0x10);
        lVar9 = lVar15;
      }
      lVar15 = lVar18;
    } while (lVar18 != 0);
    uVar20 = 1;
    if (lVar9 == lVar11) goto LAB_3657604d;
    pbVar13 = local_60;
    do {
      bVar2 = *pbVar13;
      uVar14 = (uint)pbVar13[*(longlong *)(lVar9 + 0x20) - (longlong)local_60];
      if (bVar2 != uVar14) break;
      pbVar13 = pbVar13 + 1;
    } while (uVar14 != 0);
    if ((int)(bVar2 - uVar14) < 0) {
      lVar9 = lVar11;
    }
  }
  uVar20 = lVar9 == lVar11;
LAB_3657604d:
  pbVar13 = local_60 + -0xc;
  if ((-1 < *(int *)pbVar13) && (iVar4 = *(int *)pbVar13 + -1, *(int *)pbVar13 = iVar4, iVar4 < 1))
  {
    DAT_367b4fd0 = DAT_367b4fd0 + (-0xd - *(int *)(local_60 + -4));
    if (DAT_367b66f4 == 0) {
      FUN_36522420();
    }
    lVar11 = (*DAT_367b6710)(pbVar13);
    DAT_367b66e0 = DAT_367b66e0 + lVar11;
  }
  if ((bool)uVar20) {
    lVar11 = **(longlong **)(DAT_367b66d0 + 0x88);
    uVar10 = (**(code **)(*(longlong *)(param_1 + -0x38) + 0x60))(param_1 + -0x38);
    (**(code **)(lVar11 + 0x20))
              (*(undefined8 *)(DAT_367b66d0 + 0x88),
               "Error: ConsoleVariableGroup \'%s\' key \'%s\' is not missing in default",uVar10,
               param_2);
  }
  return;
}


// ==== 36578020 FUN_36578020 size=1064 ====

undefined1 FUN_36578020(longlong *param_1,longlong param_2,int param_3,longlong param_4)

{
  byte bVar1;
  char cVar2;
  char cVar3;
  uint uVar4;
  int iVar5;
  int iVar6;
  undefined4 uVar7;
  byte *pbVar8;
  longlong *plVar9;
  char *pcVar10;
  undefined8 uVar11;
  ulonglong uVar12;
  undefined8 uVar13;
  longlong lVar14;
  longlong lVar15;
  undefined1 uVar16;
  undefined8 uVar17;
  longlong lVar18;
  byte *pbVar19;
  longlong lVar20;
  bool bVar21;
  float fVar22;
  undefined1 local_res10;
  float local_48;
  
  lVar14 = *(longlong *)(param_2 + 0x10);
  local_res10 = 1;
  uVar16 = 1;
  if (lVar14 != param_2) {
    do {
      if ((param_4 == 0) || (*(longlong *)(param_4 + 8) == 0)) {
LAB_365780ed:
        plVar9 = (longlong *)
                 (**(code **)(*(longlong *)DAT_367b66d0[6] + 0x98))
                           ((longlong *)DAT_367b66d0[6],*(undefined8 *)(lVar14 + 0x20));
        if (plVar9 == (longlong *)0x0) {
          if ((((longlong *)*DAT_367b66d0 == (longlong *)0x0) ||
              (lVar15 = (**(code **)(*(longlong *)*DAT_367b66d0 + 0xe8))(), lVar15 == 0)) ||
             (lVar15 = (**(code **)(*(longlong *)*DAT_367b66d0 + 0x1a8))(), lVar15 == 0))
          goto LAB_365783c3;
          uVar17 = *(undefined8 *)(lVar14 + 0x20);
          lVar15 = *(longlong *)DAT_367b66d0[0x11];
          uVar13 = (**(code **)(*param_1 + 0x60))(param_1);
          pcVar10 = 
          "Error: ConsoleVariableGroup \'%s\' key \'%s\' is no registered console variable";
        }
        else {
          iVar5 = (**(code **)(*plVar9 + 0x58))(plVar9);
          if (iVar5 == 1) {
            iVar5 = sscanf(*(char **)(lVar14 + 0x28),"%d");
            if (iVar5 == 1) {
              pcVar10 = *(char **)(lVar14 + 0x28);
              iVar5 = (**(code **)(*plVar9 + 8))(plVar9);
              iVar6 = atoi(pcVar10);
              if (iVar5 == iVar6) goto LAB_365781d3;
            }
            else {
LAB_365781d3:
              iVar5 = (**(code **)(*plVar9 + 0x80))(plVar9);
              iVar6 = (**(code **)(*plVar9 + 8))(plVar9);
              bVar21 = iVar6 == iVar5;
LAB_365781ee:
              if (bVar21) goto LAB_36578307;
            }
            if (param_3 == 0) {
              return 0;
            }
            lVar15 = *(longlong *)(lVar14 + 0x28);
            local_res10 = 0;
            pcVar10 = (char *)(**(code **)(*plVar9 + 0x18))(plVar9);
            lVar15 = lVar15 - (longlong)pcVar10;
            do {
              cVar2 = *pcVar10;
              cVar3 = pcVar10[lVar15];
              if (cVar2 != cVar3) break;
              pcVar10 = pcVar10 + 1;
            } while (cVar3 != '\0');
            if (cVar2 == cVar3) {
              if (param_3 == 3) {
                (**(code **)(*(longlong *)DAT_367b66d0[0x11] + 0x48))
                          ((longlong *)DAT_367b66d0[0x11],"     %s = Custom expected:%s",
                           *(undefined8 *)(lVar14 + 0x20),*(undefined8 *)(lVar14 + 0x28));
              }
            }
            else if (param_3 == 1) {
              uVar17 = *(undefined8 *)(lVar14 + 0x28);
              uVar13 = *(undefined8 *)(lVar14 + 0x20);
              uVar11 = (**(code **)(*plVar9 + 0x18))(plVar9);
              FUN_365080f0("     $3%s = $6%s $4expected:%s",uVar13,uVar11,uVar17);
            }
            else if ((1 < param_3) && (param_3 < 4)) {
              uVar17 = *(undefined8 *)(lVar14 + 0x28);
              uVar13 = *(undefined8 *)(lVar14 + 0x20);
              lVar15 = *(longlong *)DAT_367b66d0[0x11];
              uVar11 = (**(code **)(*plVar9 + 0x18))(plVar9);
              (**(code **)(lVar15 + 0x48))
                        (DAT_367b66d0[0x11],"     %s = %s expected:%s",uVar13,uVar11,uVar17);
            }
            lVar15 = *plVar9;
            uVar7 = (**(code **)(lVar15 + 8))(plVar9);
            (**(code **)(lVar15 + 0x88))(plVar9,uVar7,param_3);
          }
          else if (iVar5 == 2) {
            iVar5 = sscanf(*(char **)(lVar14 + 0x28),"%f");
            if (iVar5 == 1) {
              fVar22 = (float)(**(code **)(*plVar9 + 0x10))(plVar9);
              bVar21 = fVar22 == local_48;
              goto LAB_365781ee;
            }
          }
          else if (iVar5 == 3) {
            lVar15 = (**(code **)(*plVar9 + 0x18))(plVar9);
            pcVar10 = *(char **)(lVar14 + 0x28);
            lVar15 = lVar15 - (longlong)pcVar10;
            do {
              cVar2 = *pcVar10;
              cVar3 = pcVar10[lVar15];
              if (cVar2 != cVar3) break;
              pcVar10 = pcVar10 + 1;
            } while (cVar3 != '\0');
            bVar21 = cVar2 == cVar3;
            goto LAB_365781ee;
          }
LAB_36578307:
          uVar12 = (**(code **)(*plVar9 + 0x48))(plVar9);
          if ((uVar12 & 2) == 0) goto LAB_365783c3;
          uVar17 = *(undefined8 *)(lVar14 + 0x20);
          lVar15 = *(longlong *)DAT_367b66d0[0x11];
          uVar13 = (**(code **)(*param_1 + 0x60))(param_1);
          pcVar10 = "Error: ConsoleVariableGroup \'%s\' key \'%s\' is cheat protected";
        }
        (**(code **)(lVar15 + 0x20))(DAT_367b66d0[0x11],pcVar10,uVar13,uVar17);
      }
      else {
        pbVar19 = *(byte **)(lVar14 + 0x20);
        lVar15 = *(longlong *)(param_4 + 8);
        lVar20 = param_4;
        do {
          pbVar8 = *(byte **)(lVar15 + 0x20);
          lVar18 = (longlong)pbVar19 - (longlong)pbVar8;
          do {
            bVar1 = *pbVar8;
            uVar4 = (uint)pbVar8[lVar18];
            if (bVar1 != uVar4) break;
            pbVar8 = pbVar8 + 1;
          } while (uVar4 != 0);
          if ((int)(bVar1 - uVar4) < 0) {
            lVar18 = *(longlong *)(lVar15 + 0x18);
          }
          else {
            lVar18 = *(longlong *)(lVar15 + 0x10);
            lVar20 = lVar15;
          }
          lVar15 = lVar18;
        } while (lVar18 != 0);
        if (lVar20 == param_4) goto LAB_365780ed;
        lVar15 = *(longlong *)(lVar20 + 0x20) - (longlong)pbVar19;
        do {
          bVar1 = *pbVar19;
          uVar4 = (uint)pbVar19[lVar15];
          if (bVar1 != uVar4) break;
          pbVar19 = pbVar19 + 1;
        } while (uVar4 != 0);
        if ((int)(bVar1 - uVar4) < 0) goto LAB_365780ed;
      }
LAB_365783c3:
      lVar15 = *(longlong *)(lVar14 + 0x18);
      if (lVar15 == 0) {
        lVar15 = *(longlong *)(lVar14 + 8);
        if (lVar14 == *(longlong *)(lVar15 + 0x18)) {
          do {
            lVar14 = lVar15;
            lVar15 = *(longlong *)(lVar14 + 8);
          } while (lVar14 == *(longlong *)(lVar15 + 0x18));
        }
        if (*(longlong *)(lVar14 + 0x18) != lVar15) {
          lVar14 = lVar15;
        }
      }
      else {
        for (lVar20 = *(longlong *)(lVar15 + 0x10); lVar14 = lVar15, lVar20 != 0;
            lVar20 = *(longlong *)(lVar20 + 0x10)) {
          lVar15 = lVar20;
        }
      }
    } while (lVar14 != param_2);
    uVar16 = local_res10;
  }
  return uVar16;
}


