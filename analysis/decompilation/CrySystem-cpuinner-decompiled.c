// ==== 3650a090 FUN_3650a090 size=1858 ====

/* WARNING: Removing unreachable block (ram,0x3650a15a) */
/* WARNING: Removing unreachable block (ram,0x3650a10c) */
/* WARNING: Removing unreachable block (ram,0x3650a272) */
/* WARNING: Removing unreachable block (ram,0x3650a21e) */
/* WARNING: Removing unreachable block (ram,0x3650a798) */
/* WARNING: Removing unreachable block (ram,0x3650a767) */
/* WARNING: Removing unreachable block (ram,0x3650a0d3) */
/* WARNING: Removing unreachable block (ram,0x3650a1e5) */
/* WARNING: Removing unreachable block (ram,0x3650a780) */
/* WARNING: Globals starting with '_' overlap smaller symbols at the same address */

undefined8 FUN_3650a090(undefined4 *param_1)

{
  char cVar1;
  uint *puVar2;
  longlong lVar3;
  uint uVar4;
  int iVar5;
  undefined4 uVar6;
  longlong lVar7;
  char *pcVar8;
  char *pcVar9;
  bool bVar10;
  double dVar11;
  
  memset(param_1,0,0x110);
  lVar7 = cpuid_basic_info(0);
  if (((s_AuthenticAMD_367616d8._0_4_ == *(int *)(lVar7 + 4)) &&
      (s_AuthenticAMD_367616d8._4_4_ == *(int *)(lVar7 + 8))) &&
     (s_AuthenticAMD_367616d8._8_4_ == *(int *)(lVar7 + 0xc))) {
    param_1[2] = param_1[2] | 0x1c;
    *param_1 = 3;
    puVar2 = (uint *)cpuid_Version_info(1);
    uVar4 = *puVar2;
    *(undefined1 *)(param_1 + 3) = 0;
    *(undefined1 *)((longlong)param_1 + 0xd) = 0;
    param_1[0xe] = 0x444d41;
    param_1[0xd] = uVar4 & 0xf;
    param_1[0xb] = (int)uVar4 >> 8 & 0xf;
    param_1[0xc] = (int)uVar4 >> 4 & 0xf;
    FUN_3650a000(param_1 + 0x1e);
    pcVar8 = "Unknown";
    lVar7 = cpuid_Version_info(1);
    if ((*(uint *)(lVar7 + 8) & 1) != 0) {
      pcVar8 = "On-Chip";
    }
    pcVar9 = pcVar8;
    do {
      cVar1 = *pcVar9;
      pcVar9 = pcVar9 + 1;
      pcVar9[(longlong)param_1 + (0xb7 - (longlong)pcVar8)] = cVar1;
    } while (cVar1 != '\0');
    dVar11 = (double)FUN_36509eb0(param_1 + 0x42);
    *(undefined1 *)(param_1 + 0x3f) = 1;
    param_1[0x3e] = (int)dVar11;
    return 1;
  }
  lVar7 = cpuid_basic_info(0);
  if (((s_GenuineIntel_367616e8._0_4_ == *(int *)(lVar7 + 4)) &&
      (s_GenuineIntel_367616e8._4_4_ == *(int *)(lVar7 + 8))) &&
     (s_GenuineIntel_367616e8._8_4_ == *(int *)(lVar7 + 0xc))) {
    param_1[2] = param_1[2] | 0x18;
    *param_1 = 1;
    puVar2 = (uint *)cpuid_Version_info(1);
    uVar4 = *puVar2;
    *(undefined1 *)(param_1 + 3) = 0;
    *(undefined1 *)((longlong)param_1 + 0xd) = 0;
    param_1[0xd] = uVar4 & 0xf;
    param_1[0xb] = (int)uVar4 >> 8 & 0xf;
    param_1[0xc] = (int)uVar4 >> 4 & 0xf;
    param_1[0xe] = s_Intel_367687a8._0_4_;
    *(undefined2 *)(param_1 + 0xf) = s_Intel_367687a8._4_2_;
    FUN_3650a000(param_1 + 0x1e);
    lVar7 = cpuid_Version_info(1);
    pcVar8 = "Unknown";
    if ((*(uint *)(lVar7 + 8) & 1) != 0) {
      pcVar8 = "On-Chip";
    }
    pcVar9 = pcVar8;
    do {
      cVar1 = *pcVar9;
      pcVar9 = pcVar9 + 1;
      pcVar9[(longlong)param_1 + (0xb7 - (longlong)pcVar8)] = cVar1;
    } while (cVar1 != '\0');
    dVar11 = (double)FUN_36509eb0(param_1 + 0x42);
    *(undefined1 *)(param_1 + 0x3f) = 1;
    param_1[0x3e] = (int)dVar11;
    return 1;
  }
  param_1[0xc] = 0;
  param_1[0xd] = 0;
  param_1[0xb] = 0xf;
  dVar11 = (double)FUN_36509eb0(param_1 + 0x42);
  param_1[2] = 0;
  param_1[0x3e] = (int)dVar11;
  *(undefined1 *)(param_1 + 3) = 0;
  strncpy((char *)(param_1 + 0x1e),"Unknown",0x40);
  strncat((char *)(param_1 + 0x1e),"",0x40);
  strncpy((char *)(param_1 + 0x2e),"Unknown",0x40);
  strncpy((char *)(param_1 + 0xe),"Unknown",0x40);
  _DAT_367b4fe0 = 0;
  iVar5 = _stricmp("Unknown","Intel");
  if (iVar5 == 0) {
    *param_1 = 1;
  }
  else {
    iVar5 = _stricmp("Unknown","Cyrix");
    if (iVar5 == 0) {
      *param_1 = 2;
    }
    else {
      iVar5 = _stricmp("Unknown","AMD");
      if (iVar5 == 0) {
        *param_1 = 3;
      }
      else {
        iVar5 = _stricmp("Unknown","Centaur");
        if (iVar5 == 0) {
          *param_1 = 4;
        }
        else {
          iVar5 = _stricmp("Unknown","NexGen");
          if (iVar5 == 0) {
            *param_1 = 5;
          }
          else {
            iVar5 = _stricmp("Unknown","UMC");
            uVar6 = 0;
            if (iVar5 == 0) {
              uVar6 = 6;
            }
            *param_1 = uVar6;
          }
        }
      }
    }
  }
  pcVar8 = strstr("Unknown","8086");
  if (pcVar8 == (char *)0x0) {
    pcVar8 = strstr("Unknown","80286");
    if (pcVar8 == (char *)0x0) {
      pcVar8 = strstr("Unknown","80386");
      if (pcVar8 == (char *)0x0) {
        pcVar8 = strstr("Unknown","80486");
        if (pcVar8 == (char *)0x0) {
          iVar5 = _stricmp("Unknown","Pentium MMX");
          bVar10 = iVar5 == 0;
          if (!bVar10) {
            iVar5 = _stricmp("Unknown","Pentium");
            bVar10 = iVar5 == 0;
            if (!bVar10) {
              iVar5 = _stricmp("Unknown","Pentium Pro");
              bVar10 = iVar5 == 0;
              if (bVar10) {
                param_1[1] = 6;
              }
              else {
                iVar5 = _stricmp("Unknown","Pentium II");
                bVar10 = iVar5 == 0;
                if (bVar10) {
                  param_1[1] = 7;
                }
                else {
                  iVar5 = _stricmp("Unknown","Pentium III");
                  bVar10 = iVar5 == 0;
                  if (bVar10) {
                    param_1[1] = 8;
                  }
                  else {
                    iVar5 = _stricmp("Unknown","Pentium 4");
                    bVar10 = iVar5 == 0;
                    if (bVar10) {
                      param_1[1] = 9;
                    }
                    else {
                      iVar5 = _stricmp("Unknown","Celeron");
                      bVar10 = iVar5 == 0;
                      if (bVar10) {
                        param_1[1] = 0xc;
                      }
                      else {
                        iVar5 = _stricmp("Unknown","Pentium II Xeon");
                        bVar10 = iVar5 == 0;
                        if (bVar10) {
                          param_1[1] = 10;
                        }
                        else {
                          iVar5 = _stricmp("Unknown","Pentium III Xeon");
                          bVar10 = iVar5 == 0;
                          if (bVar10) {
                            param_1[1] = 0xb;
                          }
                          else {
                            iVar5 = _stricmp("Unknown","MediaGX");
                            bVar10 = iVar5 == 0;
                            if (bVar10) {
                              param_1[1] = 0x16;
                            }
                            else {
                              iVar5 = _stricmp("Unknown","6x86");
                              bVar10 = iVar5 == 0;
                              if (bVar10) {
                                param_1[1] = 0x17;
                              }
                              else {
                                iVar5 = _stricmp("Unknown","GXm");
                                bVar10 = iVar5 == 0;
                                if (bVar10) {
                                  param_1[1] = 0x18;
                                }
                                else {
                                  iVar5 = _stricmp("Unknown","6x86MX");
                                  bVar10 = iVar5 == 0;
                                  if (bVar10) {
                                    param_1[1] = 0x19;
                                  }
                                  else {
                                    iVar5 = _stricmp("Unknown","Am486 or Am5x86");
                                    bVar10 = iVar5 == 0;
                                    if (bVar10) {
                                      param_1[1] = 0xe;
                                    }
                                    else {
                                      iVar5 = _stricmp("Unknown","K5");
                                      bVar10 = iVar5 == 0;
                                      if (bVar10) {
                                        param_1[1] = 0xf;
                                      }
                                      else {
                                        iVar5 = _stricmp("Unknown","K6");
                                        bVar10 = iVar5 == 0;
                                        if (bVar10) {
                                          param_1[1] = 0x10;
                                        }
                                        else {
                                          iVar5 = _stricmp("Unknown","K6-2");
                                          bVar10 = iVar5 == 0;
                                          if (bVar10) {
                                            param_1[1] = 0x11;
                                          }
                                          else {
                                            iVar5 = _stricmp("Unknown","K6-III");
                                            bVar10 = iVar5 == 0;
                                            if (bVar10) {
                                              param_1[1] = 0x12;
                                            }
                                            else {
                                              iVar5 = _stricmp("Unknown","Athlon");
                                              bVar10 = iVar5 == 0;
                                              if (bVar10) {
                                                param_1[1] = 0x14;
                                              }
                                              else {
                                                iVar5 = _stricmp("Unknown","Duron");
                                                bVar10 = iVar5 == 0;
                                                if (bVar10) {
                                                  param_1[1] = 0x15;
                                                }
                                                else {
                                                  iVar5 = _stricmp("Unknown","WinChip");
                                                  bVar10 = iVar5 == 0;
                                                  if (bVar10) {
                                                    param_1[1] = 0x1a;
                                                  }
                                                  else {
                                                    iVar5 = _stricmp("Unknown","WinChip2");
                                                    bVar10 = iVar5 == 0;
                                                    uVar6 = 0;
                                                    if (bVar10) {
                                                      uVar6 = 0x1b;
                                                    }
                                                    param_1[1] = uVar6;
                                                  }
                                                }
                                              }
                                            }
                                          }
                                        }
                                      }
                                    }
                                  }
                                }
                              }
                            }
                          }
                        }
                      }
                    }
                  }
                }
              }
              goto LAB_3650a745;
            }
          }
          param_1[1] = 5;
        }
        else {
          param_1[1] = 4;
          bVar10 = false;
        }
      }
      else {
        param_1[1] = 3;
        bVar10 = false;
      }
    }
    else {
      param_1[1] = 2;
      bVar10 = false;
    }
  }
  else {
    param_1[1] = 1;
    bVar10 = false;
  }
LAB_3650a745:
  lVar7 = 8;
  *(undefined1 *)(param_1 + 0x3f) = 1;
  pcVar8 = "Unknown";
  pcVar9 = "GenuineIntel";
  do {
    if (lVar7 == 0) break;
    lVar7 = lVar7 + -1;
    bVar10 = *pcVar8 == *pcVar9;
    pcVar8 = pcVar8 + 1;
    pcVar9 = pcVar9 + 1;
  } while (bVar10);
  if (((bVar10) && (4 < (int)param_1[0xd])) &&
     (lVar7 = cpuid_Version_info(1), (*(uint *)(lVar7 + 8) >> 0x1c & 1) != 0)) {
    lVar7 = cpuid_Version_info(1);
    lVar3 = cpuid_Version_info(1);
    *(bool *)(param_1 + 0x3f) =
         (byte)((byte)((uint)*(undefined4 *)(lVar7 + 4) >> 0x18) &
               (char)((uint)*(undefined4 *)(lVar3 + 4) >> 0x10) - 1U) == 0;
  }
  return 1;
}


