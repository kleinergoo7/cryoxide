// ==== 380c8710 FUN_380c8710 size=1101 ====

undefined8
FUN_380c8710(longlong *param_1,int param_2,int param_3,int param_4,undefined8 param_5,char param_6)

{
  bool bVar1;
  longlong lVar2;
  longlong lVar3;
  int iVar4;
  int iVar5;
  int iVar6;
  int iVar7;
  longlong lVar8;
  undefined8 uVar9;
  longlong *plVar10;
  undefined8 *puVar11;
  int iVar12;
  char *pcVar13;
  
  if ((char)param_1[0x14c] == '\0') {
    pcVar13 = "Windowed";
    if (param_6 != '\0') {
      pcVar13 = "Fullscreen";
    }
    (**(code **)(*DAT_382e74b8 + 0x10))
              (DAT_382e74b8,"Change resolution: %dx%dx%d (%s)",param_2,param_3,param_4,pcVar13);
    *(uint *)((longlong)param_1 + 0x287b4) = *(uint *)((longlong)param_1 + 0x287b4) & 0xfff7ffff;
    if (param_2 < 0x200) {
      param_2 = 0x200;
    }
    if (param_3 < 300) {
      param_3 = 300;
    }
    iVar12 = 0x20;
    if (param_4 < 0x18) {
      iVar12 = 0x10;
    }
    if (((((int)param_1[0x50f1] == DAT_382e9b5c) && (iVar12 == (int)param_1[0x519e])) &&
        ((char)param_1[0x59be] == param_6)) &&
       ((param_3 == *(int *)((longlong)param_1 + 0x28cec) && (param_2 == (int)param_1[0x519d])))) {
      bVar1 = false;
    }
    else {
      bVar1 = true;
    }
    *(int *)(param_1 + 0x519d) = param_2;
    *(int *)((longlong)param_1 + 0x28cec) = param_3;
    *(int *)(param_1 + 0x519e) = iVar12;
    *(char *)(param_1 + 0x59be) = param_6;
    iVar4 = 0;
    if ((*(uint *)((longlong)param_1 + 0x287b4) >> 0xc & 1) == 0) {
      iVar4 = DAT_382e9b5c;
    }
    *(int *)(param_1 + 0x50f1) = iVar4;
    if ((param_6 != '\0') && (iVar12 == 0x10)) {
      *(undefined4 *)((longlong)param_1 + 0x28cf4) = 0x10;
      *(undefined4 *)(param_1 + 0x519f) = 0;
    }
    (**(code **)(*param_1 + 0x30))(param_1,param_1[0x5334]);
    lVar8 = FUN_381be740();
    *(uint *)(lVar8 + 0x40) = (uint)((char)param_1[0x59be] == '\0');
    (**(code **)(*param_1 + 0x170))(param_1);
    if ((*(uint *)((longlong)param_1 + 0x287b4) >> 0xc & 1) != 0) {
      param_2 = *(int *)((longlong)param_1 + 0x2879c);
      param_3 = (int)param_1[0x50f4];
    }
    if (bVar1) {
      *(int *)(lVar8 + 0x18) = param_2;
      *(int *)(lVar8 + 0x1c) = param_3;
      FUN_381c5b90((char)param_1[0x59be] == '\0',param_2,param_3,(int)param_1[0x519f],
                   (int)param_1[0x519e]);
      FUN_381c3750((int)param_1[0x519d],*(undefined4 *)((longlong)param_1 + 0x28cec));
      FUN_381c5760();
      uVar9 = FUN_381be8e0();
      FUN_380c8000(uVar9);
      (**(code **)(*param_1 + 0xa8))
                (param_1,0,0,(int)param_1[0x519d],*(undefined4 *)((longlong)param_1 + 0x28cec));
    }
    if ((*(uint *)((longlong)param_1 + 0x287b4) >> 0xc & 1) == 0) {
      if ((char)param_1[0x59be] == '\0') {
        SetWindowLongA((HWND)param_1[0x5334],-0x10,*(LONG *)((longlong)param_1 + 0x299d4));
      }
      else {
        SetWindowLongA((HWND)param_1[0x5334],-0x10,-0x70000000);
      }
      FUN_381be740();
    }
    if ((param_6 == '\0') && ((*(uint *)((longlong)param_1 + 0x287b4) >> 0xc & 1) == 0)) {
      iVar12 = *(int *)((longlong)param_1 + 0x2879c);
      lVar8 = param_1[0x519d];
      lVar2 = param_1[0x50f4];
      iVar4 = *(int *)((longlong)param_1 + 0x28cec);
      iVar5 = GetSystemMetrics(7);
      lVar3 = param_1[0x519d];
      iVar6 = GetSystemMetrics(7);
      iVar7 = GetSystemMetrics(4);
      SetWindowPos((HWND)param_1[0x5334],(HWND)&DAT_fffffffffffffffe,(iVar12 - (int)lVar8) / 2,
                   ((int)lVar2 - iVar4) / 2,(int)lVar3 + iVar5 * 2,
                   iVar7 + *(int *)((longlong)param_1 + 0x28cec) + iVar6 * 2,0x40);
    }
    else if ((char)param_1[0x59be] != '\0') {
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8,"Final resolution: %dx%dx%d (%s)",(int)param_1[0x519d],
                 *(undefined4 *)((longlong)param_1 + 0x28cec),iVar12,pcVar13);
    }
    FUN_380c5530(param_1);
    (**(code **)(*param_1 + 0x28))(param_1,param_1[0x5334],DAT_382e9b40 != 0);
    plVar10 = (longlong *)(**(code **)(*DAT_382e6a98 + 0x120))();
    if (plVar10 != (longlong *)0x0) {
      (**(code **)(*plVar10 + 0x10))(plVar10,"default");
    }
    *(undefined1 *)(param_1 + 0x14c) = 0;
    if ((char)param_1[0x59be] != '\0') {
      FUN_380c63e0(param_1,DAT_382e9794 + *(float *)(param_1 + 0x5192),DAT_382e978c,DAT_382e9790,1);
    }
    FUN_38021040();
    puVar11 = &DAT_3863f5c0;
    DAT_382d7890 = 0;
    DAT_382d7898 = 0;
    do {
      *puVar11 = 0;
      puVar11 = puVar11 + 8;
    } while ((longlong)puVar11 < 0x3863f9c0);
    *(int *)(param_1 + 0x523e) = (int)param_1[0x523e] + 1;
    *(uint *)((longlong)param_1 + 0x287b4) = *(uint *)((longlong)param_1 + 0x287b4) & 0xfff7ffff;
  }
  return 1;
}


// ==== 380c94c0 FUN_380c94c0 size=5598 ====

/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

longlong FUN_380c94c0(longlong *param_1,undefined8 param_2,undefined8 param_3,undefined4 param_4,
                     undefined4 param_5,undefined4 param_6,undefined4 param_7,undefined4 param_8,
                     char param_9,longlong param_10,longlong param_11)

{
  char cVar1;
  uint uVar2;
  int iVar3;
  undefined4 uVar4;
  undefined4 uVar5;
  longlong lVar6;
  HMODULE hModule;
  undefined8 uVar7;
  longlong lVar8;
  char *pcVar9;
  longlong *plVar10;
  char *pcVar11;
  char *pcVar12;
  undefined1 *puVar13;
  ulonglong uVar14;
  undefined1 local_38 [4];
  undefined1 local_34 [4];
  undefined1 local_30 [4];
  undefined1 local_2c [4];
  longlong local_28;
  undefined4 local_20;
  int local_1c;
  
  if ((DAT_382e6a98 == 0) || (DAT_382e74b8 == (longlong *)0x0)) {
    return 0;
  }
  lVar6 = (**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"r_Width");
  param_1[0x50f7] = lVar6;
  lVar6 = (**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"r_Height");
  param_1[0x50f8] = lVar6;
  lVar6 = (**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"r_Fullscreen");
  param_1[0x50f9] = lVar6;
  lVar6 = (**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"r_DisplayInfo");
  param_1[0x50fb] = lVar6;
  lVar6 = (**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"r_ColorBits");
  param_1[0x50fa] = lVar6;
  (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8,"Direct3D10 driver is creating...");
  (**(code **)(*DAT_382e74b8 + 0x10))
            (DAT_382e74b8,"Crytek Direct3D10 driver version %4.2f (%s <%s>).",_DAT_38255ae0,
             "Mar 11 2008","20:17:09");
  FUN_380c6380(param_1 + 0x5329,"- Crysis DX10 - %s (%s)","Mar 11 2008","20:17:09");
  uVar5 = 0;
  param_1[0x5333] = param_10;
  if (param_11 == 0) {
    if (param_9 == '\0') goto LAB_380c9635;
  }
  else {
    if (param_11 == 1) {
      param_11 = 0;
    }
    *(uint *)((longlong)param_1 + 0x287b4) = *(uint *)((longlong)param_1 + 0x287b4) | 0x1000;
    param_9 = '\0';
LAB_380c9635:
    cVar1 = (**(code **)(*(longlong *)*DAT_382e74d0 + 0x248))();
    if (cVar1 != '\0') goto LAB_380c9652;
  }
  DAT_382e98e4 = 0;
LAB_380c9652:
  hModule = LoadLibraryA("CompressATI2.dll");
  param_1[0x5336] = (longlong)hModule;
  if (hModule != (HMODULE)0x0) {
    DAT_382e2570 = GetProcAddress(hModule,"CompressTextureATI");
    DAT_382e2568 = GetProcAddress((HMODULE)param_1[0x5336],"DeCompressTextureATI");
    DAT_382e2578 = GetProcAddress((HMODULE)param_1[0x5336],"DeleteDataATI");
  }
  *(undefined4 *)(param_1 + 0x519e) = param_6;
  *(undefined4 *)((longlong)param_1 + 0x28cf4) = param_7;
  *(undefined4 *)(param_1 + 0x519d) = param_4;
  *(undefined4 *)((longlong)param_1 + 0x28cec) = param_5;
  *(char *)(param_1 + 0x59be) = param_9;
  *(undefined4 *)(param_1 + 0x519f) = param_8;
  cVar1 = FUN_380c66d0(param_1,param_4,param_5,param_9,param_11);
  uVar4 = (undefined4)((ulonglong)param_11 >> 0x20);
  if (cVar1 == '\0') {
    (**(code **)(*param_1 + 0x50))(param_1,0);
    lVar6 = 0;
  }
  else {
    cVar1 = FUN_380c90d0(param_1);
    if (cVar1 == '\0') {
      (**(code **)(*param_1 + 0x50))(param_1,1);
      lVar6 = 0;
    }
    else {
      lVar6 = FUN_381be740();
      uVar7 = FUN_381c83f0(0);
      lVar8 = FUN_381c6570(uVar7,*(undefined4 *)(lVar6 + 8));
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," ****** D3D10 CryRender Stats ******");
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Driver description: %S",lVar8 + 0x138);
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Full stats: %s",param_1 + 0x533b);
      iVar3 = *(int *)(lVar6 + 0xc);
      if (iVar3 == 0) {
        (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Rasterizer: Hardware");
      }
      else if (iVar3 == 1) {
        (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Rasterizer: Reference");
      }
      else if (iVar3 == 3) {
        (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Rasterizer: Software");
      }
      if (DAT_382e9b40 == 0) {
        (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Full scene AA: Disabled");
      }
      else {
        local_28 = 0;
        local_1c = 0;
        local_20 = 0;
        uVar2 = FUN_380c8b60(param_1,&local_28,0);
        lVar6 = local_28;
        lVar8 = (ulonglong)uVar2 * 0x4c + local_28;
        (**(code **)(*DAT_382e74b8 + 0x10))
                  (DAT_382e74b8," Full scene AA: Enabled: %s (%d Quality)",lVar8,
                   *(undefined4 *)(lVar8 + 0x44));
        if (local_1c != 0) {
          FUN_380db2e0(lVar6);
        }
      }
      pcVar9 = "Windowed";
      if ((char)param_1[0x59be] != '\0') {
        pcVar9 = "Full Screen";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," Current Resolution: %dx%dx%d %s",(int)param_1[0x519d],
                 *(undefined4 *)((longlong)param_1 + 0x28cec),CONCAT44(uVar4,(int)param_1[0x519e]),
                 pcVar9);
      puVar13 = local_38;
      FUN_381c63d0(uVar7,local_2c,local_30,local_34,puVar13);
      lVar6 = *DAT_382e74b8;
      uVar7 = (**(code **)(*DAT_382e6aa8 + 0x18))();
      (**(code **)(lVar6 + 0x10))(DAT_382e74b8," Texture filtering type: %s",uVar7);
      pcVar9 = "Disabled";
      if ((int)param_1[0x50f5] == 1) {
        pcVar11 = "FP16";
      }
      else {
        pcVar11 = "Disabled";
        if ((int)param_1[0x50f5] == 2) {
          pcVar11 = "MRT";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," HDR Rendering: %s",pcVar11);
      pcVar11 = "Disabled";
      if ((*(byte *)((longlong)param_1 + 0x287b4) & 0x20) != 0) {
        pcVar11 = "Enabled";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," MRT HDR Rendering: %s",pcVar11);
      pcVar11 = "Not supported";
      pcVar12 = "Not supported";
      if ((*(uint *)(param_1 + 0x514e) >> 0xf & 1) != 0) {
        pcVar12 = "Supported";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Occlusion queries: %s",pcVar12);
      pcVar12 = "Not supported";
      if (*(char *)((longlong)param_1 + 0x287b1) != '\0') {
        pcVar12 = "Supported";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Geometry instancing: %s",pcVar12);
      pcVar12 = "Not supported";
      if ((*(byte *)((longlong)param_1 + 0x287b4) & 0x80) != 0) {
        pcVar12 = "Supported";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Dynamic branching in shaders: %s",pcVar12);
      pcVar12 = "Not supported";
      if ((*(uint *)((longlong)param_1 + 0x287b4) >> 0xb & 1) != 0) {
        pcVar12 = "Supported";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Vertex textures: %s",pcVar12);
      pcVar12 = "Not supported";
      if ((*(uint *)((longlong)param_1 + 0x287b4) >> 8 & 1) != 0) {
        pcVar12 = "Supported";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," R16F rendertarget: %s",pcVar12);
      cVar1 = *(char *)((longlong)param_1 + 0x28a6c);
      if (cVar1 == '\x01') {
        pcVar11 = "3Dc";
      }
      else if (cVar1 == '\x02') {
        pcVar11 = "V8U8";
      }
      else if (cVar1 == '\x03') {
        pcVar11 = "CxV8U8";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," NormalMaps compression (%d): %s",cVar1,pcVar11);
      pcVar11 = "Software";
      if ((*(byte *)(param_1 + 0x514e) & 0x10) != 0) {
        pcVar11 = "Hardware";
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Gamma control: %s",pcVar11);
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Vertex Shaders version %d.%d",4);
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Pixel Shaders version %d.%d",4);
      FUN_380fe2e0(0);
      *(uint *)(param_1 + 0x514e) = *(uint *)(param_1 + 0x514e) | 0x700000;
      *(undefined4 *)((longlong)param_1 + 0xf2c) = 4;
      if (*(char *)((longlong)param_1 + 0x287b1) == '\0') {
        plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"r_GeomInstancing");
        if (plVar10 != (longlong *)0x0) {
          (**(code **)(*plVar10 + 0x20))(plVar10,0);
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Pixel shaders usage: %s","PS.4.0");
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Vertex shaders usage: %s","VS.4.0");
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," Shadow maps type: %s","Mixed Depth/2D maps");
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," Stencil shadows type: %s","Two sided");
      lVar6 = *DAT_382e74b8;
      cVar1 = FUN_380fcfe0(param_1);
      if (cVar1 != '\0') {
        pcVar9 = "Enabled";
      }
      (**(code **)(lVar6 + 0x10))(DAT_382e74b8," 3DC emulation: %s",pcVar9);
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," *****************************************")
      ;
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8,&DAT_38251b00);
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8,"Init Shaders");
      FUN_381705e0(param_1 + 0x5246);
      FUN_381776e0(param_1 + 0x5246);
      uVar14 = (ulonglong)puVar13 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderGeneral",param_1 + 0x52ab,1,uVar14,
                           "Defines the shader quality of General\nUsage: q_ShaderGeneral 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5870);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,0,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderGeneral");
      pcVar9 = "Unknown";
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," %s shader quality: %s","General",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderMetal",param_1 + 0x52ac,1,uVar14,
                           "Defines the shader quality of Metal\nUsage: q_ShaderMetal 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c58e0);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,1,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderMetal");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," %s shader quality: %s","Metal",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderGlass",param_1 + 0x52ad,1,uVar14,
                           "Defines the shader quality of Glass\nUsage: q_ShaderGlass 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5960);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,2,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderGlass");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," %s shader quality: %s","Glass",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderVegetation",param_1 + 0x52ae,1,uVar14,
                           "Defines the shader quality of Vegetation\nUsage: q_ShaderVegetation 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c59e0);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,3,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderVegetation");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," %s shader quality: %s","Vegetation",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderIce",param_1 + 0x52af,1,uVar14,
                           "Defines the shader quality of Ice\nUsage: q_ShaderIce 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5a60);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,4,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderIce");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," %s shader quality: %s",&DAT_38255408,pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderTerrain",param_1 + 0x52b0,1,uVar14,
                           "Defines the shader quality of Terrain\nUsage: q_ShaderTerrain 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5ae0);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,5,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderTerrain");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," %s shader quality: %s","Terrain",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderShadow",param_1 + 0x52b1,1,uVar14,
                           "Defines the shader quality of Shadow\nUsage: q_ShaderShadow 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5b60);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,6,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderShadow");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," %s shader quality: %s","Shadow",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderWater",param_1 + 0x52b2,1,uVar14,
                           "Defines the shader quality of Water\nUsage: q_ShaderWater 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5be0);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,7,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderWater");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8," %s shader quality: %s","Water",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderFX",param_1 + 0x52b3,1,uVar14,
                           "Defines the shader quality of FX\nUsage: q_ShaderFX 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5c60);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,8,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderFX");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," %s shader quality: %s",&DAT_38255250,pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderPostProcess",param_1 + 0x52b4,1,uVar14,
                           "Defines the shader quality of PostProcess\nUsage: q_ShaderPostProcess 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5ce0);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,9,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderPostProcess");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," %s shader quality: %s","PostProcess",pcVar11);
      uVar14 = uVar14 & 0xffffffff00000000;
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderHDR",param_1 + 0x52b5,1,uVar14,
                           "Defines the shader quality of HDR\nUsage: q_ShaderHDR 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5d60);
      uVar4 = 0;
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar4 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar4 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,10,uVar4);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderHDR");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," %s shader quality: %s",&DAT_38255170,pcVar11);
      plVar10 = (longlong *)
                (**(code **)(*DAT_382e6aa0 + 0x20))
                          (DAT_382e6aa0,"q_ShaderSky",param_1 + 0x52b6,1,uVar14 & 0xffffffff00000000
                           ,
                           "Defines the shader quality of Sky\nUsage: q_ShaderSky 0=low/1=med/2=high/3=very high (default)"
                           ,FUN_380c5de0);
      uVar2 = (**(code **)(*DAT_382e9b68 + 0x38))();
      if ((uVar2 >> 0x16 & 1) != 0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (-1 < iVar3) {
          iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
          if (iVar3 < 4) {
            uVar5 = (**(code **)(*plVar10 + 8))(plVar10);
          }
          else {
            uVar5 = 4;
          }
        }
      }
      (**(code **)(*DAT_382e9b68 + 0x300))(DAT_382e9b68,0xb,uVar5);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_ShaderSky");
      if (plVar10 == (longlong *)0x0) {
        pcVar11 = "Unknown";
      }
      else {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar11 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar11 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar11 = "High";
        }
        else if (iVar3 == 3) {
          pcVar11 = "VeryHigh";
        }
        else {
          pcVar11 = "Unknown";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))
                (DAT_382e74b8," %s shader quality: %s",&DAT_3825510c,pcVar11);
      uVar7 = (**(code **)(*DAT_382e6aa0 + 0x10))
                        (DAT_382e6aa0,"q_Renderer",3,0,
                         "Defines the quality of Renderer\nUsage: q_Renderer 0=low/1=med/2=high/3=very high (default)"
                         ,FUN_380c5e60);
      FUN_380c5e60(uVar7);
      plVar10 = (longlong *)(**(code **)(*DAT_382e6aa0 + 0x98))(DAT_382e6aa0,"q_Renderer");
      if (plVar10 != (longlong *)0x0) {
        iVar3 = (**(code **)(*plVar10 + 8))(plVar10);
        if (iVar3 == 0) {
          pcVar9 = "Low";
        }
        else if (iVar3 == 1) {
          pcVar9 = "Medium";
        }
        else if (iVar3 == 2) {
          pcVar9 = "High";
        }
        else if (iVar3 == 3) {
          pcVar9 = "VeryHigh";
        }
      }
      (**(code **)(*DAT_382e74b8 + 0x10))(DAT_382e74b8,"Render quality: %s",pcVar9);
      (**(code **)(*DAT_382e6aa0 + 0xe8))
                (DAT_382e6aa0,"q_Quality",FUN_380c69d0,0,
                 "If called with a parameter it sets the quality of all q_.. variables\notherwise it prints their current state\nUsage: q_Quality [0=low/1=med/2=high/3=very high]"
                );
      FUN_3809dc90(param_1);
      FUN_38184660(param_1 + 0x5246);
      FUN_380a3570(param_1);
      lVar6 = param_1[0x5334];
      *(undefined1 *)((longlong)param_1 + 0x2cde4) = 1;
    }
  }
  return lVar6;
}


