# CVar subsystem

`cryoxide_core::cvar` — console variables and console-variable
groups, semantics recovered from decompilation of the reference
`CrySystem.dll` (`FUN_36565c50` flags→names, `FUN_36575aa0` group
parse/insert, `FUN_36578020` group verify/apply; pseudo-C + asm in
`analysis/decompilation/CrySystem-cvar-*`).

## Flag names

`flag_names(flags)` appends in the reference order and strips the
trailing separator:

| Bit | Name |
|---|---|
| 1<<9 | `SAVEGAME` |
| 1<<11 | `READONLY` |
| 1<<8 | `DUMPTODISK` |
| 1<<12 | `REQUIRE_LEVEL_RELOAD` |
| 1<<13 | `REQUIRE_APP_RESTART` |
| 1<<19 | `RESTRICTEDMODE` |

`VF_CHEAT = 1<<1` is the cheat-protection bit tested by group
verification (not rendered by the dump-names function).

## Registry

- `CVar { name, value, default, flags }`, values typed
  `Int`/`Float`/`Str` (reference type tags 1/2/3).
- `set_from_str` parses with C `sscanf`-style prefix semantics
  per type (`%d`/`%f` prefixes accepted, trailing junk ignored);
  strings take the whole input.
- Duplicate registration and unregistered access are typed errors.

## Groups

- Group names: `default` (case-insensitive) or numeric
  (`sscanf %d`); anything else is “… is no valid group”.
- `parse_group_text`: `key = value` lines; duplicate keys error
  with the reference message (original “mutliple” spelling).
- `verify_group(group, registry, mode)`:
  - unregistered key → “is no registered console variable” error, skipped
  - current == default (exact, incl. float `==`) + cheat flag →
    “is cheat protected” error
  - mismatch → strict mode (0) returns immediately; log modes
    record a diff line (`$3name = $6current $4expected:…` for
    highlighted, plain otherwise) and apply the expected value
- `check_keys_in_default`: non-default groups may only override
  keys present in the default group (“is not missing in default”).

## Verification status

External functions: *inferred* (`static_analysis` in
`analysis/functions.json`). Ours: *differential_passed* on
synthetic cases (flag order, parsing, verify modes, error texts).
Not replicated: RB-tree/string-interning internals, the group
applier's filter-map parameter (inferred exclusion list), and
callback side effects in apply modes.
