#!/usr/bin/env python3
"""Build missing SDK TUs (subdirectories never globbed in earlier batches).
Reuses the established per-module flags; skips existing .o files.
Parallel by default (JOBS env, default 8): TUs are independent."""
import subprocess, sys, os, glob
from concurrent.futures import ThreadPoolExecutor, as_completed

import os
SDK = os.environ.get('SDK_CODE', '/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code')
PROBE = os.environ.get('SDK_PROBE', '/tmp/opencode/sdkprobe')
OUT = os.environ.get('SDK_BUILD', '/tmp/opencode/sdkbuild')

def inc(*paths):
    return ['-I' + p for p in paths]

BASE = inc(f'{PROBE}', SDK, f'{SDK}/CryEngine/CryCommon', f'{SDK}/CryEngine/CrySystem', f'{SDK}/CryEngine/CryPhysics')
FLAGS = ['g++','-std=gnu++98','-fpermissive','-fPIC','-O1','-D_RELEASE','-DNULL_RENDERER','-D_RENDERER','-DLINUX','-DLINUX64','-D_CPU_X86','-D_CPU_SSE','-include','winbase.h']

def E(m): return f'{SDK}/CryEngine/{m}'

CONFIGS = {
 'anim':   dict(src=E('CryAnimation'), out='anim', includes=BASE+inc(E('CryAnimation')), exclude={'ModelData','CharacterInstanceFull'}, force=None, extra=[]),
 'ai':     dict(src=E('CryAISystem'), out='ai', includes=BASE+inc(E('CryAISystem'),E('Cry3DEngine')), exclude=set(), force=None, extra=[], pre=['IEntity.h','IRenderer.h']),
 'entity': dict(src=E('CryEntitySystem'), out='entity', includes=BASE+inc(E('CryEntitySystem'),E('Cry3DEngine'),E('CryAnimation'),E('CryAction'),E('CryAISystem'),E('CryNetwork'),E('CryScriptSystem'),E('CryScriptSystem/Lua')), exclude=set(), force=None, extra=[]),
 'sound':  dict(src=E('CrySoundSystem'), out='sound', includes=BASE+inc(E('CrySoundSystem'),E('CrySoundSystem/FmodEx/inc')), exclude={'AtgUtil','AtgAudio','AtgApp','MusicSystem','MusicCVars'}, force=None, extra=[], pre=['ISound.h']),
 'script': dict(src=E('CryScriptSystem'), out='script', includes=BASE+inc(E('CryScriptSystem'),E('CryScriptSystem/Lua')), exclude=set(), force='CryScriptStdAfx.h', extra=[]),
 'net':    dict(src=E('CryNetwork'), out='net', includes=BASE+inc(E('CryNetwork'),f'{SDK}/SDKs',f'{SDK}/SDKs/Speex/include'), exclude=set(), force='CryNetStdAfx.h', extra=[], pre=['gamespy_linux.h']),
 'sys':    dict(src=E('CrySystem'), out='sys', includes=BASE+inc(E('CrySystem'),f'{SDK}/SDKs/Scaleform/Include'), exclude={'UniKeyManager','CryMemoryManager2','ProtectionManager'}, force=None, extra=[]),
 'action': dict(src=E('CryAction'), out='action', includes=BASE+inc(E('Cry3DEngine'),E('CryAction'),E('CryAnimation'),E('CryAISystem'),E('CryEntitySystem'),E('CryNetwork'),E('CryScriptSystem'),E('CryScriptSystem/Lua'),E('CrySoundSystem'),f'{SDK}/SDKs/Scaleform/Include'), exclude=set(), force='CryActionStdAfx.h', extra=[]),
 'font':   dict(src=E('CryFont'), out='font', includes=BASE+inc(E('CryFont'),E('CryFont/FreeType2/include')), exclude=set(), force=None, extra=[]),
 'input':  dict(src=E('CryInput'), out='input', includes=BASE+inc(E('CryInput')), exclude={'LinuxInput'}, force=None, extra=[]),
 'movie':  dict(src=E('CryMovie'), out='movie', includes=BASE+inc(E('CryMovie')), exclude=set(), force=None, extra=[]),
 '3d':     dict(src=E('Cry3DEngine'), out='3d', includes=BASE+inc(E('Cry3DEngine'),E('CryAction'),E('CryAnimation'),E('CryEntitySystem'),E('CryNetwork'),E('CryScriptSystem'),E('CryScriptSystem/Lua')), exclude=set(), force='Cry3DStdAfx.h', extra=[]),
 'phys':   dict(src=E('CryPhysics'), out='phys', includes=BASE+inc(E('CryPhysics')), exclude=set(), force=None, extra=[]),
 'game':   dict(src=f'{SDK}/Crysis/GameDll', out='game', includes=BASE+inc(E('Cry3DEngine'),E('CryAction'),E('CryAnimation'),E('CryAISystem'),E('CryEntitySystem'),E('CryNetwork'),E('CryScriptSystem'),E('CryScriptSystem/Lua'),E('CrySoundSystem'),E('CrySoundSystem/FmodEx/inc'),f'{SDK}/Crysis/GameDll',f'{SDK}/SDKs/Scaleform/Include',f'{SDK}/SDKs/DXSDK/Include'), exclude={'Parachute'}, force='GameStdAfx.h', extra=[]),
 'nullown':dict(src=E('RenderDll/XRenderNULL'), out='null', includes=BASE+inc(E('RenderDll/Common'),E('RenderDll/XRenderNULL'),E('RenderDll')), exclude=set(), force='NullRendererStdAfx.h', extra=[]),
 'common9': dict(src=E('RenderDll/Common'), out='d3d9', includes=inc(f'{PROBE}/d3d9shim', f'{SDK}/SDKs/DXSDK/Include')+BASE+inc(E('RenderDll/Common'),E('RenderDll/XRenderNULL'),E('RenderDll'),E('Cry3DEngine'),E('CryFont'),E('RenderDll/Common/Textures/Image/NVDXT')), exclude={'FFT_SSE'}, force='d3d9_prelude.h', extra=[], d3d9=True),
 'xrender9': dict(src=E('RenderDll/XRenderD3D9'), out='d3d9', includes=inc(f'{PROBE}/d3d9shim', f'{SDK}/SDKs/DXSDK/Include')+BASE+inc(E('RenderDll/Common'),E('RenderDll/XRenderD3D9'),E('RenderDll'),E('Cry3DEngine'),E('CryFont')), exclude=set(), force='d3d9_prelude.h', extra=[], d3d9=True, skip_subdirs=('DXPS','OpenGL')),
 'null':   dict(src=E('RenderDll/Common'), out='null', includes=BASE+inc(E('RenderDll/Common'),E('RenderDll/XRenderNULL'),E('RenderDll'),E('Cry3DEngine'),E('CryFont'),E('RenderDll/Common/Textures/Image/NVDXT')), exclude={'FFT_SSE'}, force='null_renderer_prelude.h', extra=[]),
}

def flatten(src_root, f):
    rel = os.path.relpath(f, src_root)[:-4]  # strip .cpp
    return rel.replace('/', '_')

def build(name):
    cfg = CONFIGS[name]
    os.makedirs(f"{OUT}/{cfg['out']}", exist_ok=True)
    files = sorted(glob.glob(cfg['src'] + '/**/*.cpp', recursive=True))
    todo = []
    for f in files:
        b = flatten(cfg['src'], f)
        base = os.path.basename(f)[:-4]
        if base == 'StdAfx' or base.endswith('_PRX') or base in cfg['exclude']:
            continue
        rel = os.path.relpath(f, cfg['src'])
        if any(rel.startswith(d + '/') for d in cfg.get('skip_subdirs', ())):
            continue
        obj = f"{OUT}/{cfg['out']}/{b}.o"
        if os.path.exists(obj) and os.path.getmtime(obj) >= os.path.getmtime(f):
            continue
        todo.append((b, f, obj))
    print(f"[{name}] {len(todo)} TUs to build")
    def compile_one(job):
        b, f, obj = job
        cmd = FLAGS[:]
        # matrixnm.cpp relies on implicit instantiations from its dead
        # ForceCompilerToGenerateCodeForMatrixTemplates() helper; -O1
        # eliminates it (and the double instantiations other TUs need).
        if os.path.basename(f) == 'matrixnm.cpp':
            cmd = ['-O0' if c == '-O1' else c for c in cmd]
        if cfg.get('d3d9'):
            cmd = ['-DDIRECT3D9' if c == '-DNULL_RENDERER' else c for c in cmd]
        for pre in cfg.get('pre', []):
            cmd += ['-include', pre]
        if cfg['force']:
            cmd += ['-include', cfg['force']]
        cmd += cfg['includes'] + cfg['extra'] + ['-c', f, '-o', obj]
        return b, obj, subprocess.run(cmd, capture_output=True, text=True, timeout=900, cwd=PROBE)
    fails = []
    jobs_n = int(os.environ.get('JOBS', '8'))
    with ThreadPoolExecutor(max_workers=jobs_n) as ex:
        futs = {ex.submit(compile_one, job): job for job in todo}
        for fut in as_completed(futs):
            b, obj, r = fut.result()
            if r.returncode != 0:
                fails.append(b)
                with open(obj[:-2] + '.err', 'w') as fh:
                    fh.write(r.stderr[-8000:])
                print(f"  FAIL {b}", flush=True)
    print(f"[{name}] fails: {' '.join(fails) if fails else '(none)'}")
    return fails

if __name__ == '__main__':
    for name in sys.argv[1:]:
        build(name)
