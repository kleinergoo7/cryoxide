#!/usr/bin/env python3
"""Parallel ASAN build of common9+xrender9 (+ d3dx9_compat) into
$SDK_BUILD/d3d9asan/ (diagnostic only: link those objects as
cryrenderd3d9.so to get free/use stacks for latent lifetime bugs).
Incremental: skips TUs whose .o is newer than the source.
Env: SDK_CODE, SDK_PROBE, SDK_BUILD (defaults as in build_tus.py).
"""
import subprocess, os, glob, sys
from concurrent.futures import ThreadPoolExecutor, as_completed

SDK = os.environ.get('SDK_CODE', '/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code')
PROBE = os.environ.get('SDK_PROBE', '/tmp/opencode/sdkprobe')
OUT = os.path.join(os.environ.get('SDK_BUILD', '/tmp/opencode/sdkbuild'), 'd3d9asan')
VKD3D = os.environ.get('VKD3D_BUILD_DIR', '/mnt/hdd/Games/ce2sdk-work/vkd3d')
os.makedirs(OUT, exist_ok=True)

def inc(*p): return ['-I' + x for x in p]
def E(m): return f'{SDK}/CryEngine/{m}'
BASE = inc(f'{PROBE}', SDK, f'{SDK}/CryEngine/CryCommon', f'{SDK}/CryEngine/CrySystem', f'{SDK}/CryEngine/CryPhysics')
FLAGS = ['g++','-std=gnu++98','-fpermissive','-fPIC','-O0','-g','-fsanitize=address','-fno-omit-frame-pointer',
         '-D_RELEASE','-DDIRECT3D9','-D_RENDERER','-DLINUX','-DLINUX64','-D_CPU_X86','-D_CPU_SSE',
         '-include','winbase.h','-include','d3d9_prelude.h']

CONFIGS = {
 'common9': dict(src=E('RenderDll/Common'), includes=inc(f'{PROBE}/d3d9shim', f'{SDK}/SDKs/DXSDK/Include', f'{VKD3D}/include')+BASE+inc(E('RenderDll/Common'),E('RenderDll/XRenderNULL'),E('RenderDll'),E('Cry3DEngine'),E('CryFont'),E('RenderDll/Common/Textures/Image/NVDXT')), exclude={'FFT_SSE'}, skip=()),
 'xrender9': dict(src=E('RenderDll/XRenderD3D9'), includes=inc(f'{PROBE}/d3d9shim', f'{SDK}/SDKs/DXSDK/Include', f'{VKD3D}/include')+BASE+inc(E('RenderDll/Common'),E('RenderDll/XRenderD3D9'),E('RenderDll'),E('Cry3DEngine'),E('CryFont')), exclude=set(), skip=('DXPS','OpenGL')),
}

def flatten(src, f):
    return os.path.relpath(f, src)[:-4].replace('/', '_')

jobs = []
for name, cfg in CONFIGS.items():
    for f in sorted(glob.glob(cfg['src'] + '/**/*.cpp', recursive=True)):
        b = flatten(cfg['src'], f); base = os.path.basename(f)[:-4]
        if base == 'StdAfx' or base.endswith('_PRX') or base in cfg['exclude']:
            continue
        rel = os.path.relpath(f, cfg['src'])
        if any(rel.startswith(d + '/') for d in cfg['skip']):
            continue
        obj = f"{OUT}/{b}.o"
        if os.path.exists(obj) and os.path.getmtime(obj) >= os.path.getmtime(f):
            continue
        jobs.append((b, f, obj, cfg['includes']))

# compat TU
jobs.append(('d3dx9_compat', f'{PROBE}/d3dx9_compat.cpp', f'{OUT}/d3dx9_compat.o',
             inc(f'{PROBE}/d3d9shim', f'{SDK}/SDKs/DXSDK/Include', f'{VKD3D}/include', PROBE, SDK,
                 f'{SDK}/CryEngine/CryCommon', f'{SDK}/CryEngine/CrySystem', f'{SDK}/CryEngine/CryPhysics',
                 E('RenderDll/Common'), E('RenderDll/XRenderD3D9'), E('RenderDll'), E('Cry3DEngine'))))

def run(job):
    b, f, obj, includes = job
    cmd = FLAGS[:] + includes + ['-c', f, '-o', obj]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=1200, cwd=PROBE)
    return b, r

jobs = [j for j in jobs if not (os.path.exists(j[2]) and os.path.getmtime(j[2]) >= os.path.getmtime(j[1]))]
print(f"{len(jobs)} TUs to build (parallel)", flush=True)
fails = []
done = 0
with ThreadPoolExecutor(max_workers=8) as ex:
    futs = {ex.submit(run, j): j for j in jobs}
    for fut in as_completed(futs):
        b, r = fut.result(); done += 1
        if r.returncode != 0:
            fails.append(b)
            open(f"{OUT}/{b}.err", 'w').write(r.stderr[-8000:])
            print(f"FAIL {b} ({done}/{len(jobs)})", flush=True)
        elif done % 20 == 0:
            print(f"...{done}/{len(jobs)}", flush=True)
print("fails:", ' '.join(fails) if fails else '(none)')
sys.exit(1 if fails else 0)
