// ==== 381c99b0 FUN_381c99b0 size=746 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

undefined4 FUN_381c99b0(void)

{
  short sVar1;
  UINT UVar2;
  WCHAR *pWVar3;
  longlong lVar4;
  short *psVar5;
  longlong lVar6;
  WCHAR local_218;
  undefined1 local_216 [526];
  
  if ((DAT_3865aab8 != (HMODULE)0x0) || (DAT_3865aaa8 != (HMODULE)0x0)) {
    return 1;
  }
  local_218 = L'\0';
  memset(local_216,0,0x208);
  UVar2 = GetSystemDirectoryW(&local_218,0x105);
  if (UVar2 == 0) {
    return 0;
  }
  pWVar3 = &local_218;
  lVar4 = 0x104;
  do {
    if (*pWVar3 == L'\0') {
      if (lVar4 != 0) {
        lVar6 = 0x104 - (0x104 - lVar4);
        psVar5 = (short *)(local_216 + (0x104 - lVar4) * 2 + -2);
        if (lVar6 != 0) {
          lVar4 = (longlong)L"\\d3d10.dll" - (longlong)psVar5;
          goto LAB_381c9a54;
        }
      }
      break;
    }
    pWVar3 = pWVar3 + 1;
    lVar4 = lVar4 + -1;
  } while (lVar4 != 0);
  goto LAB_381c9a7b;
  while( true ) {
    *psVar5 = sVar1;
    psVar5 = psVar5 + 1;
    lVar6 = lVar6 + -1;
    if (lVar6 == 0) break;
LAB_381c9c01:
    sVar1 = *(short *)(lVar4 + (longlong)psVar5);
    if (sVar1 == 0) {
      if (lVar6 != 0) goto LAB_381c9c22;
      break;
    }
  }
  psVar5 = psVar5 + -1;
LAB_381c9c22:
  *psVar5 = 0;
  goto LAB_381c9c27;
  while( true ) {
    *psVar5 = sVar1;
    psVar5 = psVar5 + 1;
    lVar6 = lVar6 + -1;
    if (lVar6 == 0) break;
LAB_381c9a54:
    sVar1 = *(short *)(lVar4 + (longlong)psVar5);
    if (sVar1 == 0) {
      if (lVar6 != 0) goto LAB_381c9a76;
      break;
    }
  }
  psVar5 = psVar5 + -1;
LAB_381c9a76:
  *psVar5 = 0;
LAB_381c9a7b:
  DAT_3865aab8 = LoadLibraryW(&local_218);
  if (DAT_3865aab8 != (HMODULE)0x0) {
    _DAT_3865aac0 = GetProcAddress(DAT_3865aab8,"D3D10CreateStateBlock");
    DAT_3865aac8 = GetProcAddress(DAT_3865aab8,"D3D10CreateDevice");
    _DAT_3865aad0 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskUnion");
    _DAT_3865aad8 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskIntersect");
    _DAT_3865aae0 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskDifference");
    _DAT_3865aae8 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskEnableCapture");
    _DAT_3865aaf0 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskDisableCapture");
    _DAT_3865aaf8 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskEnableAll");
    _DAT_3865ab00 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskDisableAll");
    _DAT_3865ab08 = GetProcAddress(DAT_3865aab8,"D3D10StateBlockMaskGetSetting");
  }
  UVar2 = GetSystemDirectoryW(&local_218,0x105);
  if (UVar2 == 0) {
    return 0;
  }
  lVar4 = 0x104;
  pWVar3 = &local_218;
  do {
    if (*pWVar3 == L'\0') {
      if (lVar4 != 0) {
        lVar6 = 0x104 - (0x104 - lVar4);
        psVar5 = (short *)(local_216 + (0x104 - lVar4) * 2 + -2);
        if (lVar6 != 0) {
          lVar4 = (longlong)L"\\dxgi.dll" - (longlong)psVar5;
          goto LAB_381c9c01;
        }
      }
      break;
    }
    pWVar3 = pWVar3 + 1;
    lVar4 = lVar4 + -1;
  } while (lVar4 != 0);
LAB_381c9c27:
  DAT_3865aaa8 = LoadLibraryW(&local_218);
  if (DAT_3865aaa8 != (HMODULE)0x0) {
    DAT_3865aab0 = GetProcAddress(DAT_3865aaa8,"CreateDXGIFactory");
    if ((DAT_3865aaa8 != (HMODULE)0x0) && (DAT_3865aab8 != (HMODULE)0x0)) {
      return 1;
    }
  }
  return 0;
}


// ==== 381c9cf0 FUN_381c9cf0 size=113 ====

undefined8
FUN_381c9cf0(undefined8 param_1,undefined4 param_2,undefined4 param_3,undefined8 param_4,
            undefined4 param_5,undefined8 param_6)

{
  char cVar1;
  undefined8 uVar2;
  
  cVar1 = FUN_381c99b0();
  if ((cVar1 == '\0') || (DAT_3865aac8 == (code *)0x0)) {
    return 0x80004005;
  }
  uVar2 = (*DAT_3865aac8)(param_1,param_2,0,param_3,param_5,param_6);
  return uVar2;
}


// ==== 381c9ca0 FUN_381c9ca0 size=72 ====

undefined8 FUN_381c9ca0(undefined8 param_1,undefined8 param_2)

{
  char cVar1;
  undefined8 uVar2;
  
  cVar1 = FUN_381c99b0();
  if ((cVar1 == '\0') || (DAT_3865aab0 == (code *)0x0)) {
    return 0x80004005;
  }
                    /* WARNING: Could not recover jumptable at 0x381c9cd5. Too many branches */
                    /* WARNING: Treating indirect jump as call */
  uVar2 = (*DAT_3865aab0)(param_1,param_2);
  return uVar2;
}


