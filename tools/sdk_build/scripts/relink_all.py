#!/usr/bin/env python3
"""Relink all CE2 module .so files with DT_NEEDED on every other module
and -Bsymbolic (per-DLL private globals, upstream Windows semantics).
Each module's data symbols (e.g. gEnv) stay private; only undefined
references resolve across the loaded set."""
import subprocess, os

import os
OUT = os.environ.get('SDK_BUILD', '/tmp/opencode/sdkbuild')
LIBS = {
 'libCrySystem':      (['sys/*.o','WinBase.o','crymem.o','CryCommon.o'], ['-lz','-lncurses']),
 'libCryPhysics':     (['phys/*.o'], []),
 'libCryNetwork':     (['net/*.o'], ['-lz']),
 'libCryScriptSystem':(['script/*.o'], []),
 'libCryEntitySystem':(['entity/*.o'], []),
 'libCryFont':        (['font/*.o','ft/*.o'], ['-lz']),
 'libCryInput':       (['input/*.o'], ['-lSDL2']),
 'libCryMovie':       (['movie/*.o'], []),
 'libCryAnimation':   (['anim/*.o'], []),
 'libCryAISystem':    (['ai/*.o'], []),
 'libCry3DEngine':    (['3d/*.o'], []),
 'libCryAction':      (['action/*.o'], []),
 'libCrySoundSystem': (['sound/*.o'], []),
 'libCryGame':        (['game/*.o'], []),
 'libXRenderNULL':    (['null/*.o'], ['-lz']),
}
names = list(LIBS.keys())
for lib, (objs, extra) in LIBS.items():
    others = ['-l'+n[3:] for n in names if n != lib]
    objfiles = []
    for pat in objs:
        objfiles += sorted(__import__('glob').glob(os.path.join(OUT, pat)))
    # crymem.o first: its CryMalloc/CryModuleMalloc definitions win over
    # per-module pool-allocator copies (--allow-multiple-definition keeps
    # the first), giving one consistent header-based allocator everywhere.
    objfiles = [os.path.join(OUT, 'crymem.o')] + [o for o in objfiles if os.path.basename(o) != 'crymem.o']
    if lib == 'libCrySystem':
        # Pool allocator (CryMemoryManager{,2}) cannot be called before
        # CrySystem's own static init (crashes other modules' static init
        # in circular DT_NEEDED order); crymem.o provides malloc-backed
        # CryMalloc family instead. Semantics identical, stats differ.
        objfiles = [o for o in objfiles if os.path.basename(o) not in ('CryMemoryManager.o', 'CryMemoryManager2.o')]
    cmd = (['g++','-shared','-Wl,--allow-multiple-definition','-Wl,-Bsymbolic','-Wl,--no-as-needed',
            '-o', f'{OUT}/{lib}.so'] + objfiles + ['-L'+OUT] + others + extra + ['-lpthread','-ldl'])
    r = subprocess.run(cmd, capture_output=True, text=True, cwd=OUT)
    print(lib, 'OK' if r.returncode == 0 else 'FAIL')
    if r.returncode != 0:
        print(r.stderr[-1500:])
print('done')
