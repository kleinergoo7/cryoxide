#!/usr/bin/env python3
import subprocess, os, glob
import os
SDK = os.environ.get('SDK_CODE', '/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code')
PROBE = os.environ.get('SDK_PROBE', '/tmp/opencode/sdkprobe')
OUT = os.path.join(os.environ.get('SDK_BUILD', '/tmp/opencode/sdkbuild'), 'net')
GS = f'{SDK}/SDKs/GameSpy'
dirs = ['gp','pt','sake','sc','gt2','peer','pr','webservices','gstats','voice2','pinger']
files = []
for d in dirs:
    files += sorted(glob.glob(f'{GS}/{d}/**/*.c', recursive=True))
print(len(files), 'files')
ok = fail = 0
for f in files:
    rel = os.path.relpath(f, GS).replace('/', '_')[:-2]
    obj = os.path.join(OUT, 'gs_' + rel + '.o')
    if os.path.exists(obj):
        ok += 1; continue
    cmd = ['gcc','-std=gnu99','-fPIC','-O1','-D_RELEASE','-DLINUX','-DLINUX64','-D_LINUX=1',
           '-I'+PROBE, '-I'+GS, '-I'+f'{SDK}/CryEngine/CryCommon', '-c', f, '-o', obj]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=300, cwd=PROBE)
    if r.returncode != 0:
        fail += 1
        with open(obj[:-2]+'.err','w') as fh: fh.write(r.stderr[-6000:])
        print('FAIL', rel)
    else:
        ok += 1
print(f'ok={ok} fail={fail}')
