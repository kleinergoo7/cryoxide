#!/usr/bin/env python3
"""Link Windows PE modules (DLLs + Crysis.exe) from winbuild objects.
Circular module references are handled by generating an import library
per module from its objects' defined symbols (nm -> .def -> dlltool),
mirroring the Linux relink_all.py placeholder approach."""
import subprocess, os, glob, sys

SDK = os.environ.get('SDK_CODE', '/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code')
OUT = os.environ.get('SDK_BUILD_WIN', '/mnt/hdd/Games/ce2sdk-work/winbuild')
CXX = 'x86_64-w64-mingw32-g++'; NM = 'x86_64-w64-mingw32-nm'; DLLTOOL = 'x86_64-w64-mingw32-dlltool'
BRIDGE_A = os.environ.get('RUFFLE_BRIDGE_A_WIN', '')
HERE = os.path.dirname(os.path.abspath(__file__))
SHIMS = os.path.join(HERE, '..', 'shims')
WINCOMPAT = os.path.join(HERE, '..', 'win_compat')

MODULES = {
 'CrySystem':      (['sys/*.o'], ['-lz','-lws2_32','-lwinmm','-lpsapi','-lversion','-lshlwapi','-ldxguid','-lntdll']),
 'CryPhysics':     (['phys/*.o'], []),
 'CryNetwork':     (['net/*.o'], ['-lws2_32','-liphlpapi']),
 'CryScriptSystem':(['script/*.o'], []),
 'CryEntitySystem':(['entity/*.o'], []),
 'CryFont':        (['font/*.o','ft/*.o'], ['-lz']),
 'CryInput':       (['input/*.o'], ['-ldinput8','-ldxguid','-lxinput9_1_0','-ldsound']),
 'CryMovie':       (['movie/*.o'], []),
 'CryAnimation':   (['anim/*.o'], []),
 'CryAISystem':    (['ai/*.o'], []),
 'Cry3DEngine':    (['3d/*.o'], []),
 'CryAction':      (['action/*.o'], []),
 'CrySoundSystem': (['sound/*.o'], []),
 'CryRenderD3D9':  (['d3d9/*.o'], ['-ld3d9','-ld3dx9','-ldxguid','-lwinmm', f'{SDK}/CryEngine/RenderDll/Common/NVAPI/nvapi64.lib']),
 'CryGame':        (['game/*.o'], []),
}
SYSROOT_LIBS = ['-luser32','-lgdi32','-ladvapi32','-lshell32','-lole32','-loleaut32','-luuid','-lversion','-lshlwapi','-limm32','-lcomdlg32','-lcomctl32','-lvfw32','-lwininet','-ldbghelp','-limagehlp','-lddraw']

def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)

def build_root_objects():
    os.makedirs(OUT, exist_ok=True)
    flags = [CXX,'-std=gnu++98','-fpermissive','-O1','-g0','-D_RELEASE','-DNDEBUG','-DWIN32','-D_WINDOWS','-D_WIN32_WINNT=0x0601','-D_CPU_AMD64','-D_CPU_SSE','-DEXCLUDE_GPU_PARTICLE_PHYSICS','-D_declspec(x)=__declspec(x)','-I'+WINCOMPAT,'-I'+SDK,'-I'+SDK+'/CryEngine/CryCommon','-I'+SDK+'/CryEngine/CrySystem']
    jobs = [
      ('CryCommon.o', f'{SDK}/CryEngine/CryCommon/CryCommon.cpp', [], flags),
      ('win_launcher.o', f'{SDK}/Crysis/Launcher/Main.cpp', ['-I'+SDK+'/Crysis/Launcher'], flags),
    ]
    # GFx shim (Ruffle backend) into CrySystem; needs Scaleform headers + bridge header
    gfxflags = flags + ['-I'+SDK+'/SDKs/Scaleform/Include']
    jobs.append(('sys/gfx_shim_win.o', os.path.join(SHIMS,'gfx_shim.cpp'), [], gfxflags))
    # Frame-sequence video player into the D3D9 renderer
    vpflags = flags + ['-DDIRECT3D9','-D_RENDERER','-include',SDK+'/CryEngine/CryCommon/ISystem.h','-include',SDK+'/CryEngine/RenderDll/StdAfx.h','-I'+SDK+'/CryEngine/RenderDll','-I'+SDK+'/CryEngine/RenderDll/Common','-I'+SDK+'/CryEngine/RenderDll/XRenderD3D9','-I'+SDK+'/SDKs/DXSDK/Include']
    jobs.append(('net/PasswordReminder_win.o', f'{SDK}/SDKs/GameSpy/pr/PasswordReminder.cpp', ['-I'+SDK+'/SDKs/GameSpy','-I'+SDK+'/SDKs','-I'+SDK+'/CryEngine/CryCommon','-I'+os.environ.get('SDK_PROBE','/tmp/opencode/sdkprobe')+'/pr_stdafx'], flags))
    jobs.append(('d3d9/ResourceCompilerHelper_win.o', f'{SDK}/CryEngine/CryCommon/ResourceCompilerHelper.cpp', ['-include','cstring'], flags))
    jobs.append(('sys/EngineSettingsManager_win.o', f'{SDK}/CryEngine/CryCommon/EngineSettingsManager.cpp', [], flags))
    _snd_inc = ['-I'+SDK+'/CryEngine/CrySoundSystem','-I'+SDK+'/CryEngine/CrySoundSystem/FmodEx/inc','-I'+SDK+'/CryEngine/CrySoundSystem/oggvorbis/inc']
    _snd_flags = flags + _snd_inc
    for _f in ['MusicSystem/MusicSystem.cpp','MusicSystem/MusicCVars.cpp','MusicSystem/RandGen/RandGen.cpp','MusicSystem/Pattern/MusicPattern.cpp','MusicSystem/Pattern/MusicPatternInstance.cpp','MusicSystem/Decoder/ADPCMDecoder.cpp','MusicSystem/Decoder/OGGDecoder.cpp','MusicSystem/Decoder/PCMDecoder.cpp']:
        _o = 'sound/' + _f.split('/')[-1][:-4] + '_win.o'
        jobs.append((_o, f'{SDK}/CryEngine/CrySoundSystem/{_f}', _snd_inc + ['-include',SDK+'/CryEngine/CrySoundSystem/StdAfx.h','-include','platform_impl.h','-include','ISystem.h','-include','IConsole.h'], flags))
    jobs.append(('sound/fmod_stub_win.o', os.path.join(SHIMS,'fmod_stub_win.cpp'), ['-I'+SDK+'/CryEngine/CrySoundSystem/FmodEx/inc'], flags))
    jobs.append(('d3d9/nvdxt_stub_win.o', os.path.join(SHIMS,'nvdxt_stub_win.cpp'), ['-I'+SDK+'/CryEngine/RenderDll/Common/Textures/Image/NVDXT'], flags))
    jobs.append(('crymem_win.o', os.path.join(SHIMS,'crymem_win.cpp'), [], flags))
    jobs.append(('msvc_compat_win.o', os.path.join(SHIMS,'msvc_compat_win.cpp'), [], flags))
    jobs.append(('d3d9/videoplayer_frames_win.o', os.path.join(SHIMS,'videoplayer_frames.cpp'), [], vpflags))
    for obj, src, extra_inc, fl in jobs:
        dst = os.path.join(OUT, obj)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        if os.path.exists(dst) and os.path.getmtime(dst) >= os.path.getmtime(src):
            continue
        r = run(fl + extra_inc + ['-c', src, '-o', dst])
        print('root', obj, 'OK' if r.returncode==0 else 'FAIL', flush=True)
        if r.returncode != 0:
            with open(dst[:-2]+'.err','w') as fh: fh.write(r.stderr[-8000:])
            print(r.stderr[-1200:], flush=True)

def obj_list(pats):
    out=[]
    for pat in pats: out += sorted(glob.glob(os.path.join(OUT, pat)))
    # Pool allocator cannot be called before CrySystem static init (crashes
    # other modules' static init); crymem_win.o (malloc-backed) goes first
    # in every link instead, mirroring the Linux build.
    out = [o for o in out if os.path.basename(o) not in ('CryMemoryManager.o', 'CryMemoryManager2.o')]
    return out

def make_implibs():
    impdir = os.path.join(OUT, 'implib'); os.makedirs(impdir, exist_ok=True)
    for name,(pats,_) in MODULES.items():
        objs = obj_list(pats)
        if 'CrySystem'==name: objs += [os.path.join(OUT,'crymem_win.o'), os.path.join(OUT,'CryCommon.o'), os.path.join(OUT,'sys/gfx_shim_win.o'), os.path.join(OUT,'msvc_compat_win.o')]
        if 'CryNetwork'==name: objs += [os.path.join(OUT,'net/PasswordReminder_win.o')]
        if 'CryRenderD3D9'==name: objs += [os.path.join(OUT,'d3d9/ResourceCompilerHelper_win.o')]
        if 'CrySystem'==name: objs += [os.path.join(OUT,'sys/EngineSettingsManager_win.o')]
        if 'CrySoundSystem'==name: objs += [os.path.join(OUT,x) for x in ['sound/MusicSystem_win.o','sound/MusicCVars_win.o','sound/RandGen_win.o','sound/MusicPattern_win.o','sound/MusicPatternInstance_win.o','sound/ADPCMDecoder_win.o','sound/OGGDecoder_win.o','sound/PCMDecoder_win.o','sound/fmod_stub_win.o']]
        syms=set()
        for o in objs:
            if not os.path.exists(o): continue
            r = run([NM,'-g','--defined-only',o])
            for line in r.stdout.splitlines():
                parts=line.split()
                if len(parts)>=3: syms.add(parts[-1])
        # DllMain must not be exported via implibs: other modules' CRT
        # startup would bind to CrySystem's DllMain instead of the weak CRT one.
        # gEnv is defined per-module by platform_impl.h and initialized by
        # each module's ModuleInitISystem; exporting it via implibs would
        # make some TUs bind to CrySystem's copy and others to the local
        # one (split-brain gEnv -> null pTimer etc. at static init).
        syms = sorted(s for s in syms if not s.startswith('.') and s not in ('DllMain', 'gEnv'))
        deff = os.path.join(impdir, name+'.def')
        with open(deff,'w') as fh:
            fh.write(f'LIBRARY "{name}.dll"\nEXPORTS\n')
            for s in syms: fh.write(f'  {s}\n')
        lib = os.path.join(impdir, f'lib{name}.dll.a')
        r = run([DLLTOOL,'-d',deff,'-l',lib,'-D',name+'.dll'])
        print('implib', name, len(syms), 'OK' if r.returncode==0 else 'FAIL '+r.stderr[-300:], flush=True)

def link_modules():
    impdir = os.path.join(OUT,'implib')
    names=list(MODULES.keys())
    for name,(pats,extra) in MODULES.items():
        objs = [os.path.join(OUT,'crymem_win.o')] + obj_list(pats) + [os.path.join(OUT,'msvc_compat_win.o')]
        if name=='CrySystem': objs += [os.path.join(OUT,'CryCommon.o'), os.path.join(OUT,'sys/gfx_shim_win.o')]
        if name=='CryNetwork': objs += [os.path.join(OUT,'net/PasswordReminder_win.o')]
        if name=='CryRenderD3D9': objs += [os.path.join(OUT,'d3d9/ResourceCompilerHelper_win.o'), os.path.join(OUT,'d3d9/nvdxt_stub_win.o')]
        if name=='CrySystem': objs += [os.path.join(OUT,'sys/EngineSettingsManager_win.o')]
        if name=='CrySoundSystem': objs += [os.path.join(OUT,x) for x in ['sound/MusicSystem_win.o','sound/MusicCVars_win.o','sound/RandGen_win.o','sound/MusicPattern_win.o','sound/MusicPatternInstance_win.o','sound/ADPCMDecoder_win.o','sound/OGGDecoder_win.o','sound/PCMDecoder_win.o','sound/fmod_stub_win.o']]
        others = [f'-L{impdir}', '-Wl,--enable-auto-import,--enable-runtime-pseudo-reloc'] + \
                 [f'-l{n}' for n in names if n!=name] + SYSROOT_LIBS + extra
        if name in ('CrySystem','CryRenderD3D9') and BRIDGE_A:
            others += [BRIDGE_A, '-lsynchronization', '-lws2_32', '-lbcrypt', '-lntdll']
        cmd = [CXX,'-shared','-Wl,--export-all-symbols','-Wl,--allow-multiple-definition','-o',os.path.join(OUT,name+'.dll')] + objs + others
        r = run(cmd, cwd=OUT)
        print(name+'.dll', 'OK' if r.returncode==0 else 'FAIL', flush=True)
        if r.returncode!=0:
            with open(os.path.join(OUT,name+'.link.err'),'w') as fh: fh.write(r.stdout[-2000:]+r.stderr[-12000:])
            print(r.stderr[-2500:], flush=True)
    # launcher exe
    exeobjs=[os.path.join(OUT,'win_launcher.o'), os.path.join(OUT,'msvc_compat_win.o')]
    others=[f'-L{impdir}','-Wl,--enable-auto-import,--enable-runtime-pseudo-reloc']+[f'-l{n}' for n in names]+SYSROOT_LIBS
    cmd=[CXX,'-mwindows','-o',os.path.join(OUT,'Crysis.exe')]+exeobjs+others
    r=run(cmd,cwd=OUT)
    print('Crysis.exe','OK' if r.returncode==0 else 'FAIL',flush=True)
    if r.returncode!=0:
        with open(os.path.join(OUT,'Crysis.link.err'),'w') as fh: fh.write(r.stdout[-2000:]+r.stderr[-12000:])
        print(r.stderr[-2500:],flush=True)

if __name__=='__main__':
    build_root_objects()
    make_implibs()
    link_modules()
    print('WIN_LINK_DONE', flush=True)
