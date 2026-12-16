#!/bin/sh
# Create empty placeholder shared libs with the right SONAMEs so that
# circular module links succeed before sibling libraries are built
# (mirrors relink_all.py's placeholder pass). Usage: make_placeholders.sh <dir> <module>...
set -eu
dir=$1
shift
for m in "$@"; do
  if [ ! -f "$dir/lib$m.so" ]; then
    ${CXX:-c++} -shared -Wl,-soname,lib$m.so -o "$dir/lib$m.so" -xc /dev/null
  fi
done
