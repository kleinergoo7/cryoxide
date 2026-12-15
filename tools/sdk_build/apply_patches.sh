#!/usr/bin/env bash
# Apply the Linux64 compat patches in patches/ to a pristine extraction of
# the CryENGINE2 SDK (crysis1.7z), plus the two case-fix symlinks the build
# relies on. Usage: apply_patches.sh <path/to/SDK/CryENGINE2/Main/Code>
set -euo pipefail
CODE_DIR=${1:?usage: apply_patches.sh <SDK/CryENGINE2/Main/Code>}
HERE=$(cd "$(dirname "$0")" && pwd)
chmod -R u+w "$CODE_DIR" || true
for p in "$HERE"/patches/*.patch; do
    if ! (cd "$CODE_DIR" && git apply --whitespace=nowarn "$p") 2>/dev/null; then
        (cd "$CODE_DIR" && patch -p1 --batch < "$p")
    fi
done
# Case-sensitive filesystem: headers referenced with different casing.
ln -sf SerializeBuffer.h "$CODE_DIR/CryEngine/CryCommon/serializebuffer.h"
ln -sf Shadow_Renderer.h "$CODE_DIR/CryEngine/RenderDll/Common/shadow_renderer.h"
echo "patches applied to $CODE_DIR"
