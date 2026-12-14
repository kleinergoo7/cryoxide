# Device creation planning

`cryoxide_core::device` — pure planning semantics recovered from
decompilation of the reference renderer's device-creation path
(`CryRenderD3D10.dll`, artifacts in `analysis/decompilation/CryRender-device*`).
No graphics-API calls live in core; the presentation layer would
execute a plan.

## Recovered flow

1. **Loader** (`FUN_381c99b0`): build `<system32>\d3d10.dll` /
   `<system32>\dxgi.dll` paths, `LoadLibraryW`, resolve
   `D3D10CreateDevice` / `CreateDXGIFactory` (+ state-block helpers).
   Already-loaded check short-circuits to success.
2. **Wrapper** (`FUN_381c9cf0`): if loading failed or the create
   pointer is null → `E_FAIL (0x80004005)`. Otherwise forwards to
   `D3D10CreateDevice` with `Software = NULL` (asm-verified:
   `R8D = 0`, stack args forwarded unchanged).
3. **Main path** (`FUN_381c4480`): `EnumAdapters(settings_ordinal)`
   (failure → `0x80040905`), create device with settings driver
   type/flags, enumerate outputs, create swapchain. Callback
   failures map to `0x80040907`/`0x80040908`; holder error
   `0x80040903` propagates.
4. **Fallback loop** (`FUN_381c7d80`): driver types `[0, 1]` —
   hardware (with the stored adapter), then reference (null
   adapter) — first success wins.
5. **Error strings** (`FUN_381c0870` switch): `0x80040901`
   (D3D9 or D3D10 init text), `0x80040902` (no compatible devices
   vs remote session), `…03` media, `…04` nonzero refs,
   `…05` creating, `…06` resetting, `…07`/`…08` callbacks,
   `…0a` device removed; unknown codes have no message.

## Rust API

- `select_adapter(adapters, ordinal)` — bounds-checked ordinal pick
- `plan_device_creation(settings, adapters)` — `DeviceCreationPlan`
  { adapter index, driver type, flags verbatim, feature level
  `0x1000`, SDK `0x3000`, software module null }
- `fallback_driver_types()` — `[Hardware, Reference]`
- `device_error_message(code, d3d9_context, remote_session)`
- `DeviceError::hresult()` — `AdapterNotFound → 0x80040905`,
  `DllLoadFailed → 0x80004005`

## Verification status

Pseudo-C ↔ asm cross-checked for loader/wrapper/callers; feature
level 10.0 corroborated by runtime DXVK logs for the reference
game on this host. Unresolved: wrapper stack arg7/8 provenance
(SDK/out slots are forwarded unchanged — caller slots not fully
traced), swapchain-desc construction (settings+0x18 filled
elsewhere), and the two creation paths' differing reference-type
adapter handling. External records in `analysis/functions.json`
remain *inferred*; the planning functions are *differential_passed*
on synthetic cases.
