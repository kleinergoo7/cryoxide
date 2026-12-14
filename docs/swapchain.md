# Swapchain descriptor planning

`cryoxide_core::swapchain` — pure planning semantics recovered from
decompilation of the reference `CryRenderD3D10.dll`
(`FUN_381c5b90` builder, `FUN_381c9870` converter, `FUN_381c9680`
format table, `FUN_380c8710` ChangeResolution, `FUN_381c03d0`
backbuffer, `FUN_381bf9e0` factory init; pseudo-C + asm in
`analysis/decompilation/CryRender-swapdesc*`). No graphics-API
calls live in core.

## Descriptor shape

0x78 bytes: header word + 28 payload words, plus a 17-word
companion struct passed alongside. Consumer `FUN_381c4be0` reads
width from word 6, height from word 7, and the windowed word from
word 0x10 (header 0) or 0x14 (header 1).

## Builder defaults and overrides (`FUN_381c5b90`)

Payload words (pN = payload index N): p1=1, p2=0x16, p3=2,
p4=width arg, p5=height arg, p6=0x15 if depth arg == 32 else
0x16, p7=1 (2 if the usage global is nonzero), p10=1,
p14=windowed arg, p16=0x4d (0x4b if mode-flag arg nonzero),
p19=0x80000000 (0 if global +0x28788 nonzero).

Overrides, applied in reference order:

- settings +0x2bf is set to 1 at entry ⇒ p3 |= 0x50 and companion
  word 6 = 1; the +0x2c0 (0x40) / +0x2c1 (0x20) arms are
  unreachable on this path (preserved).
- +0x2b4 / +0x2b8 nonzero ⇒ width/height replacement, companion
  word 7 = 1.
- +0x29c != -1 ⇒ p0 = value, companion word 3 = 1.
- +0x2a8 ⇒ p14 = 0 (and companion word 7 = 0 when no size
  overrides); +0x2a0 ⇒ p14 = 1 (applied later, wins).
- +0x2bc/+0x2bd/+0x2be ⇒ p1 = 1/2/4 (later wins), companion[3]=1.
- +0x2c4 == 0 ⇒ p19 = 0x80000000; == 1 ⇒ p19 = 0; either sets
  companion[16] = 1. Default -1 leaves p19 as initialized above.
- +0x284 nonzero ⇒ whole build fails with `E_FAIL (0x80004005)`.
- selector +0x298: 9 ⇒ companion[0]=1; 10 ⇒ companion[0]=1,
  header=1, payload converted via `convert_payload`.

Companion word 2 is never written by the reference builder on
this path; Rust zeroes it (documented divergence).

## Conversion (`FUN_381c9870` / `FUN_381c9680`)

Word remapping with zeroed-output assumptions (caller memsets):
width/height move to words 4/5, format code (word 6) through the
jump table to word 8, refresh pair special-cases word8==1,
word 13 := 0x20, word 14 := word 7 input, sample pair copied to
16/17, windowed (word 14) to word 18, word 22 := 0, word-19
values 1/2/4/8 map to 1/2/3/4 at word 23 (other values: 1 unless
0x80000000, which maps to 0), word 25 set when word 16 nonzero,
word 26 = converted format of word 16.

Format table: 0x14/15/16/1a/1b/1d/1e→0x1c, 0x17→0x55,
0x18/19→0x56, 0x1c→0x41, 0x1f/23→0x18, 0x20/21→0x57, 0x22→0x23,
0x24→0xb, 0x47/4d→0x28, 0x4b→0x2d, 0x6f→0x36, 0x70→0x22,
0x71→10, 0x72→0x29, 0x73→0x10, 0x74→2, default 0.

## Resolution normalization (`FUN_380c8710`)

Width clamped to ≥512, height to ≥300; depth snapped to 16
(requested < 24) or 32. Fullscreen at 16-bit zeroes the stored
mode-flag field. Unchanged iff width/height/depth/fullscreen/
refresh-id all match current values. Runtime cross-check: the
reference game's `Game.log` mode `1920x1080x32` is a fixed point.

## Backbuffer desc (`FUN_381c03d0`)

Texture desc: size from the adapter mode output, mip levels 1,
array size 1, format from settings+0x70, sample count +0x34,
sample quality +0x38, usage 0, bind flags 0x40, CPU/misc 0.
RTV dimension: 3, or 5 when sample count > 1 (unsigned).

## Mode-descriptor adoption (`FUNC_381c86c0`)

`adopt_mode_desc(display, requested, flags)` copies each of the 28
requested mode words into the output descriptor only when the
corresponding flags word is non-zero; otherwise it installs the
reference default: 0, 1, 2, 0x20, 0x28, the current desktop
width/height (from the `FUN_381c84f0` probe, modeled as `DisplayMode`
inputs), or 0x280×0x1e0 when the 0x12 selector is non-zero. Word 0x16
is always 0 and word 0xd always 0x20. The `FUN_381c84f0` probe itself
is not executed; its resulting words are supplied as inputs.

## Mode matching and scoring (`FUNC_381c6650` / `FUNC_381c6860`)

`mode_matches` applies the selector flags: width/height/format words,
resolution-list membership, refresh-ratio closeness (`|num/den -
requested| < 0.1`), and format-list membership (`id` equal and the
requested value below the entry maximum).

`mode_score` sums the reference bonuses in the original order: 1000
for an equal width word, 100 for an equal height word, 0.1 when the
height word is 1, 10 for an equal 0x12 word, 1 for resolution-list
membership, a format score (1.0 when equal, else `0.9 - |bit depth
difference| * 0.2` clamped at 0), 1 for format-list membership and 1
when any listed refresh ratio is within 0.1. Bit depth maps format
codes to 32/16/10/8/5 by the reference switch tables.

## Best-mode selection (`FUNC_381c8f80`)

`select_best_mode` walks adapters and their mode lists in order,
keeps candidates that pass `mode_matches`, scores them with
`mode_score` against the adopted descriptor, and keeps the strictly
highest score (initial best is the `.rdata` constant -1.0f, so ties
keep the first candidate). Returns the selected mode words, or `None`
for the reference error `0x80040902`. The post-selection fill of the
full mode struct (`FUN_381c8890`) is not ported.

## Post-selection fill (`FUNC_381c8890` / `FUNC_381c6de0`)

`fill_mode_desc` builds the final 28-word descriptor for the selected
mode: resolved width/height (requested, desktop, 0x280×0x1e0, or the
closest listed mode by Manhattan distance via `resolve_closest`),
sample count selection, refresh numerator/denominator choice, sample
quality `0x20`-or'd word, window handle words, and the refresh pair
chosen by closest ratio. The reference's uninitialized stack reads are
replaced by documented corrected behavior (see
`analysis/reconstruction/fill_mode_desc.c`), never UB. Window handles
are inputs.

## Verification status

External functions: *inferred* (`static_analysis`).
Ours: *differential_passed* on synthetic cases (19 tests, including
2000-case C-oracle digests for `adopt_mode_desc`, `mode_matches` and
`mode_score`).
Excludes: actual CreateSwapChain/CreateTexture2D calls, window
placement side effects of ChangeResolution, and the stale
companion-word-2 value.
