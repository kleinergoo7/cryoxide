#!/usr/bin/env python3
"""GameSpy remaining C libraries for Windows (mirrors build_gsrest.py)."""
import subprocess, os, glob
SDK = os.environ.get('SDK_CODE', '/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code')
PROBE = os.environ.get('SDK_PROBE', '/tmp/opencode/sdkprobe')
OUT = os.path.join(os.environ.get('SDK_BUILD_WIN', '/mnt/hdd/Games/ce2sdk-work/winbuild'), 'net')
GS = f'{SDK}/SDKs/GameSpy'
dirs = ['gp','pt','sake','sc','gt2','pr','webservices','gstats','voice2','pinger']  # 'peer' also unbuilt on Linux (case-sensitive ../Chat include)
files = []
for d in dirs:
    files += sorted(glob.glob(f'{GS}/{d}/**/*.c', recursive=True))
files=[f for f in files if not any(k in f for k in ('test','Test','stress','bench'))]
_files_exclude={'gvDirectSound.c','gvOSXAudio.c','gvPS2Eyetoy.c','gvGSM.c','gvPS2Audio.c','gvLogitechPS2Codecs.c','gvPS2Headset.c','gvPS2Spu2.c','gvPSPAudio.c'}
files=[f for f in files if os.path.basename(f) not in _files_exclude]
print(len(files), 'files', flush=True)
ok = fail = 0
os.makedirs(OUT, exist_ok=True)
def build_one(f):
    rel = os.path.relpath(f, GS).replace('/', '_')[:-2]
    obj = os.path.join(OUT, 'gs_' + rel + '.o')
    if os.path.exists(obj) and os.path.getmtime(obj) >= os.path.getmtime(f):
        return True
    extra=[]
    if os.path.basename(f)=='gvSpeex.c':
        extra=['-I'+PROBE+'/speexcfg', '-I'+PROBE+'/speex', '-I'+f'{SDK}/SDKs', '-I'+f'{SDK}/SDKs/Speex/include', '-I'+f'{SDK}/SDKs/Speex/include/speex', '-I'+f'{SDK}/SDKs/Speex/libspeex']
    cmd = ['x86_64-w64-mingw32-gcc','-std=gnu99','-O1','-D_RELEASE','-DWIN32','-D_WINDOWS',
           '-I'+GS, '-I'+f'{SDK}/CryEngine/CryCommon'] + extra + ['-c', f, '-o', obj]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=300)
    if r.returncode != 0:
        with open(obj[:-2]+'.err','w') as fh: fh.write(r.stderr[:6000] + '\n...TAIL...\n' + r.stderr[-2000:])
        print('FAIL', rel, flush=True)
        return False
    return True

from concurrent.futures import ThreadPoolExecutor, as_completed
with ThreadPoolExecutor(max_workers=int(os.environ.get('JOBS','8'))) as ex:
    futs={ex.submit(build_one,f):f for f in files}
    for fut in as_completed(futs):
        if fut.result(): ok+=1
        else: fail+=1
print(f'ok={ok} fail={fail}', flush=True)
