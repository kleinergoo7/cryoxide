# Audio / video / networking audit (Phase 7)

Status: **Phase 7.2 complete** (OpenAL Soft device foundation). FMOD
and null backends remain available; playback (7.3) is next. See the
Phase 7.2 results section at the end of this document.

## Existing audio infrastructure (verified in the tree)

Location: `CryEngine/CrySoundSystem` (43 files reference FMOD).

- Middleware: **FMOD Ex 4.14.03** (`FmodEx/inc`, prebuilt `libfmodex.a`
  for Linux, `.lib` for Windows) plus the FMOD **EventSystem**
  (`FMOD::EventSystem_Create` in `AudioDeviceFmodEx400.cpp`).
- Architecture: `ISoundSystem` interface (`ISoundSystem.h`), device
  layer `IAudioDevice` / `AudioDeviceFmodEx400`, platform layer
  `PlatformSoundFmodEx400`, buffers `SoundBufferFmodEx400` (+Event,
  +Micro, +Network variants), command player, music system
  (`MusicSystem/`), microphone (`Microphone*`), reverb
  (`ReverbInstance_Classic_Reverb`, `_FreeVerb`, `_Princeton2016`,
  `_RoomMachine844`, `ReverbManagerEAX`, `ReverbManagerDSP`).
- Decoding: in-tree **Ogg Vorbis** (`oggvorbis/inc` + `lib`), FMOD
  native formats otherwise.
- Null/headless fallback: `DummySound.h` + `NULL_SOUND` paths in
  `SoundSystem.cpp`, `CrySoundSystem.cpp`, `SoundSystemCommon.cpp`.
- Known open issues carried from earlier phases: Windows sound-init
  null-call crash under Wine (traced to `CAudioDeviceFmodEx400`
  construction), `[sndtrace]` debug prints still present (16 sites in
  `AudioDeviceFmodEx400.cpp`, `CommandPlayerFmodEx400.cpp`,
  `CrySoundSystem.cpp`, `SoundSystem.cpp`), FMOD C++ stubs on
  mingw (silent audio by design).

## Verified requirements (from the interface and call sites)

Playback and mixing; device enumeration/init; streaming and looping;
3D positional audio with listener; volume/pitch/attenuation; channel
groups and categories; callbacks; reverb/environmental effects; EAX
legacy paths; microphone capture; music system state machine;
networked sound events; null backend for headless.

## Backend evaluation

| Candidate | Fit |
|---|---|
| OpenAL Soft (1.24.2 available on this system, headers + lib) | Best fit: 3D positional audio, listener model, streaming sources, EFX reverb (maps onto the existing EAX/DSP reverb layer), portable Linux (PipeWire/PulseAudio/ALSA via its own backend) and Windows. Requires an Ogg decoder (in-tree Ogg Vorbis can stay). |
| miniaudio | Lightweight device/mixing/decoding, but no built-in 3D listener/EFX model - would require rebuilding the spatial layer. Not installed here. |
| SDL3 Audio (3.4.22 available) | Portable low-level device + stream, uses PipeWire/PulseAudio on Linux and WASAPI on Windows; no 3D/reverb - same spatial gap as miniaudio. |

Recommendation: **OpenAL Soft** as the single cohesive backend, behind
the existing `IAudioDevice`/`ISoundSystem` interfaces, with the null
backend retained. Decoding: keep in-tree Ogg Vorbis (already present),
add WAV/PCM via the backend; FLAC/MP3 only if the existing asset set
requires them (needs an asset-format audit before adding libraries).

## Migration requirements / blockers

1. The FMOD **EventSystem** has no direct OpenAL equivalent - the event
   layer must be re-implemented over `SoundBuffer`/`SoundSystem` types.
2. `SoundBufferFmodEx400*` family (Event/Micro/Network) is FMOD-typed;
   each needs an OpenAL-backed counterpart.
3. Reverb instances rely on FMOD DSP; EFX maps roughly onto
   `ReverbManagerEAX`/`DSP` but parameters need per-instance mapping.
4. Microphone capture needs an OpenAL Soft capture device (`ALC_CAPTURE`).
5. The Windows sound-init crash must be fixed or replaced by the new
   backend path (it is in the FMOD device constructor being replaced).
6. Validation requires audible-output testing (gamescope smoke only
   proves initialization, not sound).

## Recommended next steps

1. Confirm the missing Phase 7 instructions (networking part).
2. Implement `AudioDeviceOpenAL` + `PlatformSoundOpenAL` first
   (init, device, 2D playback, streaming), validate with the menu and
   level audio events.
3. Port the event layer, then 3D audio, then reverb/EFX, then
   microphone.
4. Keep FMOD sources until the OpenAL path passes functional tests.

## Phase 6 findings relevant here

From `SANITIZERS.md`: the alloc-dealloc-mismatch fix touches every
module including CrySoundSystem (sized deletes now paired). No audio
TUs were ASan-flagged in the runs so far; the mixed-instrumentation
suppression remains in effect and is not proof of memory safety.


## Phase 7.2 results (OpenAL Soft device foundation)

Implemented and validated:

- `CMakeLists.txt`: `find_package(OpenAL REQUIRED)`, `CrySoundSystem`
  links `OpenAL::OpenAL` on UNIX. `vcpkg.json` gains `openal-soft`.
- New `CrySoundSystem/AudioDeviceOpenAL.h/.cpp` implementing
  `IAudioDevice`:
  - Device enumeration (`ALC_DEVICE_SPECIFIER`), default/requested
    device open (`alcOpenDevice`, `CRY_OPENAL_DEVICE` override),
    context create/make-current/destroy with correct ownership.
  - Error reporting via ALC error codes (`GetALError`/
    `GetALErrorString`) logged on failure; init failure returns false
    so the existing caller falls back to the dummy sound system.
  - `GetParam`/`SetParam` for system frequency, master volume, mute,
    pause (context suspend/process) and Doppler (stored + applied).
  - Capture-device enumeration for `GetRecordDeviceInfo`.
  - `CreateSoundBuffer`/`CreatePlatformSound` return null with a log
    line until Phase 7.3 - no fabricated success.
  - `GetSoundLibrary`/`GetEventSystem` return null (no FMOD/EventSystem
    equivalents); FMOD-typed callers must not be reached with the
    OpenAL backend selected (selection is opt-in, default stays FMOD).
- Backend selection in `CrySoundSystem.cpp`:
  `CRY_AUDIO_BACKEND=openal` (Linux) selects OpenAL; FMOD remains the
  default; dummy fallback unchanged.
- Standalone verification (`tests/p7_openal_tone.cpp` +
  `tests/run_p7_openal_tone.sh`): enumerates devices, opens a context,
  plays an original 440 Hz test tone, verifies PLAYING -> STOPPED
  after 1.02 s for a 1 s buffer, looping playback, and clean shutdown.
  The wave-file capture backend is unavailable in this OpenAL Soft
  build (`alcOpenDevice` fails under `ALSOFT_DRIVERS=wave`), so the
  tone renders on the default device; sample-level capture is the
  documented gap.
- Builds: GCC full build green (`libCrySoundSystem.so` links
  `libopenal.so.1`); Clang `obj_sound` builds clean.
- Runtime: client boots to the menu with the OpenAL selection present
  (native X11 run). In-engine device logs were not observed because
  the sound system initializes lazily after the menu; Phase 7.3's
  buffer tests will exercise it directly.

Not yet done: buffer/source playback in the engine (7.3), spatial
audio (7.4), streaming/mixing (7.5), EFX events + microphone (7.6),
video/FFmpeg (7.7), networking (7.8).
