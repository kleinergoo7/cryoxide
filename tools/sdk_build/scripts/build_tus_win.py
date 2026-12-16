#!/usr/bin/env python3
"""Cross-build SDK TUs for Windows (x86_64-w64-mingw32) with the native
Win32 code paths (no Linux shims). Reuses the module/file table from
build_tus.py; only the toolchain, includes and force-includes differ."""
import os, sys, glob, subprocess
from concurrent.futures import ThreadPoolExecutor, as_completed

SDK = os.environ.get('SDK_CODE', '/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code')
OUT = os.environ.get('SDK_BUILD_WIN', '/mnt/hdd/Games/ce2sdk-work/winbuild')
CXX = os.environ.get('CXX_WIN', 'x86_64-w64-mingw32-g++')

os.environ['SDK_CODE'] = SDK
os.environ.setdefault('SDK_PROBE', '/nonexistent')
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_tus as bt

FLAGS = [CXX, '-std=gnu++98', '-fpermissive', '-O1', '-g0',
         '-I' + os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'win_compat'),
         '-D_RELEASE', '-DNDEBUG', '-DWIN32', '-D_WINDOWS',
         '-D_WIN32_WINNT=0x0601', '-D_WIN32_IE=0x0800', '-include', 'sal_force.h',
         '-D_CPU_AMD64', '-D_CPU_SSE', '-DEXCLUDE_GPU_PARTICLE_PHYSICS', '-D_declspec(x)=__declspec(x)']


def win_includes(cfg):
    # Drop Linux-only include dirs (probe shims, d3d9 shim headers).
    # Put the module's own source root (and RenderDll for renderer modules)
    # BEFORE BASE so `#include "StdAfx.h"` resolves to this module's StdAfx.h
    # rather than CrySystem/StdAfx.h.
    inc = [i for i in cfg['includes']
           if 'sdkprobe' not in i and 'd3d9shim' not in i]
    own = ['-I' + cfg['src']]
    # win_compat case-wrappers (e.g. dxgi.h) resolve into the DXSDK headers;
    # make sure that directory is reachable from every module.
    dxsdk = '-I' + bt.SDK + '/SDKs/DXSDK/Include'
    if dxsdk not in inc:
        inc = inc + [dxsdk]
    if cfg.get('d3d9'):
        own.append('-I' + bt.E('RenderDll'))
    if cfg['out'] == 'sound':
        own.append('-I' + bt.E('CrySoundSystem/oggvorbis/inc'))
    seen = set()
    ordered = []
    for i in own + inc:
        if i not in seen:
            seen.add(i)
            ordered.append(i)
    return ordered


def build(name):
    cfg = bt.CONFIGS[name]
    outdir = f"{OUT}/{cfg['out']}"
    os.makedirs(outdir, exist_ok=True)
    files = sorted(glob.glob(cfg['src'] + '/**/*.cpp', recursive=True))
    todo = []
    for f in files:
        b = bt.flatten(cfg['src'], f)
        base = os.path.basename(f)[:-4]
        if base == 'StdAfx' or base.endswith('_PRX') or base in cfg['exclude']:
            continue
        # Linux-only sources that the Windows project does not compile.
        if name == 'sys' and base == 'UnixConsole':
            continue
        if name == 'anim' and base == 'FileMapping':
            continue
        rel = os.path.relpath(f, cfg['src'])
        if any(rel.startswith(d + '/') for d in cfg.get('skip_subdirs', ())):
            continue
        obj = f"{outdir}/{b}.o"
        if os.path.exists(obj) and os.path.getmtime(obj) >= os.path.getmtime(f):
            continue
        todo.append((b, f, obj))
    print(f"[{name}] {len(todo)} TUs to build", flush=True)

    def compile_one(job):
        b, f, obj = job
        cmd = FLAGS[:]
        if os.path.basename(f) == 'matrixnm.cpp':
            cmd = ['-O0' if c == '-O1' else c for c in cmd]
        # Shader parser TUs: -O1 exposes a latent UAF in the bin-shader load
        # path (mfPostLoadFX reads a freed selector) that crashes at
        # ShadowMaskGen load; the Linux build masks the same bug with ASAN.
        if os.path.basename(f) in ('ParserBin.cpp', 'ShaderFXParseBin.cpp', 'Parser.cpp', 'ShaderCore.cpp', 'ShaderScript.cpp'):
            cmd = ['-O0' if c == '-O1' else c for c in cmd]
        if cfg.get('d3d9'):
            cmd.append('-DDIRECT3D9')
            cmd.append('-D_RENDERER')
            cmd += ['-include', bt.E('CryCommon') + '/FrameProfiler.h']
        cmd += win_includes(cfg) + cfg['extra'] + ['-c', f, '-o', obj]
        return b, obj, subprocess.run(cmd, capture_output=True, text=True, timeout=900)

    fails = []
    with ThreadPoolExecutor(max_workers=int(os.environ.get('JOBS', '8'))) as ex:
        futs = {ex.submit(compile_one, job): job for job in todo}
        for fut in as_completed(futs):
            b, obj, r = fut.result()
            if r.returncode != 0:
                fails.append(b)
                with open(obj[:-2] + '.err', 'w') as fh:
                    fh.write(r.stderr[:20000] + '\n...TAIL...\n' + r.stderr[-4000:])
                print(f"  FAIL {b}", flush=True)
    print(f"[{name}] fails: {' '.join(fails) if fails else '(none)'}", flush=True)
    return fails


if __name__ == '__main__':
    for name in sys.argv[1:]:
        build(name)
