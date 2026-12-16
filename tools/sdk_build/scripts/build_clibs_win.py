#!/usr/bin/env python3
"""Compile in-tree C libraries for Windows (x86_64-w64-mingw32-gcc)."""
import subprocess, sys, os, glob
SDK = os.environ.get('SDK_CODE', '/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code')
PROBE = os.environ.get('SDK_PROBE', '/tmp/opencode/sdkprobe')
OUT = os.environ.get('SDK_BUILD_WIN', '/mnt/hdd/Games/ce2sdk-work/winbuild')
CC = os.environ.get('CC_WIN', 'x86_64-w64-mingw32-gcc')

def cc(src, obj, includes, defines=None, extra=None):
    cmd = [CC,'-std=gnu99','-O1','-D_RELEASE','-DWIN32','-D_WINDOWS']
    for d in (defines or []): cmd.append('-D'+d)
    for i in includes: cmd.append('-I'+i)
    if extra: cmd += extra
    cmd += ['-c', src, '-o', obj]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=300)
    if r.returncode != 0:
        with open(obj[:-2]+'.err','w') as fh: fh.write(r.stderr[:6000] + '\n...TAIL...\n' + r.stderr[-2000:])
        print('  FAIL', os.path.basename(src), flush=True)
        return False
    return True

def batch(label, files, outdir, includes, defines=None, extra=None):
    os.makedirs(f'{OUT}/{outdir}', exist_ok=True)
    ok = fail = 0
    for f in files:
        obj = f'{OUT}/{outdir}/'+os.path.basename(f)[:-2]+'.o'
        if os.path.exists(obj) and os.path.getmtime(obj) >= os.path.getmtime(f): ok += 1; continue
        if cc(f, obj, includes, d if False else defines, extra): ok += 1
        else: fail += 1
    print(f'[{label}] ok={ok} fail={fail}', flush=True)

GS = f'{SDK}/SDKs/GameSpy'
jobs = {
 'expat': ([f'{SDK}/Tools/CryXML/XML/Expat/xmlparse.c', f'{SDK}/Tools/CryXML/XML/Expat/xmlrole.c', f'{SDK}/Tools/CryXML/XML/Expat/xmltok.c'],
           'sys', [f'{SDK}/Tools/CryXML/XML/Expat']),
 'md5': ([f'{GS}/md5c.c'], 'sys', [GS]),
 'bigdigits': ([f'{SDK}/SDKs/BigDigits/bigd.c', f'{SDK}/SDKs/BigDigits/bigdigits.c', f'{SDK}/SDKs/BigDigits/bigdRand.c', f'{SDK}/SDKs/BigDigits/spBigdigits.c', f'{SDK}/SDKs/BigDigits/spRandom.c'],
           'net', [f'{SDK}/SDKs/BigDigits']),
 'luaext': ([f'{SDK}/CryEngine/CryScriptSystem/LuaLib/lbitlib.c', f'{SDK}/CryEngine/CryScriptSystem/vectorlib.c'],
           'script', [f'{SDK}/CryEngine/CryScriptSystem/Lua', f'{SDK}/CryEngine/CryScriptSystem']),
 'lua': (sorted(glob.glob(f'{SDK}/CryEngine/CryScriptSystem/Lua/*.c')),
           'script', [f'{SDK}/CryEngine/CryScriptSystem/Lua']),
 'speex': (sorted(glob.glob(f'{SDK}/SDKs/Speex/libspeex/*.c')),
           'net', [PROBE, f'{PROBE}/speexcfg', f'{SDK}/SDKs/Speex/include', f'{SDK}/SDKs/Speex/libspeex']),
 'freetype': (sorted(glob.glob(f'{SDK}/CryEngine/CryFont/FreeType2/src/**/*.c', recursive=True)),
           'ft', [f'{SDK}/CryEngine/CryFont/FreeType2/include']),
 'gamespy': (sorted(glob.glob(f'{GS}/common/*.c')+glob.glob(f'{GS}/serverbrowsing/*.c')+glob.glob(f'{GS}/natneg/*.c')+glob.glob(f'{GS}/qr2/*.c')+glob.glob(f'{GS}/gcdkey/*.c')+glob.glob(f'{GS}/chat/*.c')+glob.glob(f'{GS}/ghttp/*.c')+[f'{GS}/darray.c', f'{GS}/hashtable.c', f'{GS}/nonport.c']),
           'net', [GS, f'{SDK}/CryEngine/CryCommon']),
}

if __name__ == '__main__':
    for name in sys.argv[1:]:
        files, outdir, incs = jobs[name]
        files = [f for f in files if '/src/tools/' not in f and os.path.basename(f) != 'gsTestMain.c']
        defines = None
        extra = ['-DHAVE_CONFIG_H'] if name == 'speex' else None
        print(f'[{name}] {len(files)} files', flush=True)
        # freetype gzip/zlib options as in build_clibs.py need per-file defines;
        # batch() handles plain defines only (ftgzip.c may fail w/o zlib - noted)
        batch(name, files, outdir, incs, defines, extra)
