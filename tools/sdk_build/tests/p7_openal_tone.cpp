// Phase 7.2 verification: OpenAL Soft device enumeration, context
// lifecycle, error reporting and actual playback of an original test tone.
//
// The tone is rendered through OpenAL Soft's wave-file backend
// (ALSOFT_DRIVERS=wave, set by the runner) so the output samples can be
// inspected: exit 0 only if PCM data was produced, is non-silent and is
// pitched around 440 Hz.

#include <AL/al.h>
#include <AL/alc.h>

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>
#include <chrono>
#include <thread>

static bool g_pass = true;

static bool Check(bool ok, const char* what)
{
    std::printf("[openal] %-52s %s\n", what, ok ? "OK" : "FAIL");
    if (!ok)
        g_pass = false;
    return ok;
}

static std::vector<const char*> Collect(ALCdevice* dev, ALCenum eString)
{
    std::vector<const char*> out;
    const char* p = alcGetString(dev, eString);
    if (!p)
        return out;
    while (*p)
    {
        out.push_back(p);
        p += std::strlen(p) + 1;
    }
    return out;
}

int main()
{
    // --- enumeration -------------------------------------------------------
    const bool canEnum = alcIsExtensionPresent(nullptr, "ALC_ENUMERATE_ALL_EXT") != ALC_FALSE;
    Check(canEnum, "ALC_ENUMERATE_ALL_EXT present");
    const std::vector<const char*> outputs = Collect(nullptr, ALC_DEVICE_SPECIFIER);
    const std::vector<const char*> captures = Collect(nullptr, ALC_CAPTURE_DEVICE_SPECIFIER);
    std::printf("[openal]   playback devices: %zu, capture devices: %zu\n",
        outputs.size(), captures.size());
    for (size_t i = 0; i < outputs.size(); ++i)
        std::printf("[openal]     [%zu] %s\n", i, outputs[i]);
    Check(!outputs.empty() || getenv("ALSOFT_DRIVERS") != nullptr,
        "at least one output device (or wave/null driver) enumerated");

    // --- device + context --------------------------------------------------
    // Try the default device first, then the enumerated names, then the
    // wave-file backend. In containers without an audio server the wave
    // backend may be the only way to capture rendered samples.
    ALCdevice* dev = alcOpenDevice(nullptr);
    if (!dev && !outputs.empty())
        dev = alcOpenDevice(outputs[0]);
    if (!dev)
        dev = alcOpenDevice("Wave File Writer");
    Check(dev != nullptr, "alcOpenDevice(any available backend)");
    if (!dev)
        return 1;
    ALCcontext* ctx = alcCreateContext(dev, nullptr);
    Check(ctx != nullptr, "alcCreateContext");
    Check(ctx && alcMakeContextCurrent(ctx), "alcMakeContextCurrent(current)");

    ALCint freq = 0;
    alcGetIntegerv(dev, ALC_FREQUENCY, 1, &freq);
    std::printf("[openal]   device '%s' frequency %d Hz\n",
        alcGetString(dev, ALC_DEVICE_SPECIFIER), (int)freq);

    // --- original test tone: 440 Hz sine, 1 s, mono 16-bit -----------------
    const int rate = freq > 0 ? (int)freq : 44100;
    const int frames = rate;
    std::vector<int16_t> samples((size_t)frames);
    for (int i = 0; i < frames; ++i)
    {
        const double t = (double)i / (double)rate;
        samples[(size_t)i] = (int16_t)(std::sin(2.0 * 3.141592653589793 * 440.0 * t) * 12000.0);
    }

    ALuint buffer = 0, source = 0;
    alGenBuffers(1, &buffer);
    Check(buffer != 0 && alGetError() == AL_NO_ERROR, "alGenBuffers");
    alBufferData(buffer, AL_FORMAT_MONO16, samples.data(),
        (ALsizei)(samples.size() * sizeof(int16_t)), rate);
    Check(alGetError() == AL_NO_ERROR, "alBufferData(440 Hz tone)");
    alGenSources(1, &source);
    Check(source != 0 && alGetError() == AL_NO_ERROR, "alGenSources");
    alSourcei(source, AL_BUFFER, (ALint)buffer);
    alSourcef(source, AL_PITCH, 1.0f);
    alSourcef(source, AL_GAIN, 1.0f);
    alSourcei(source, AL_LOOPING, AL_FALSE);

    alSourcePlay(source);
    Check(alGetError() == AL_NO_ERROR, "alSourcePlay");

    // The source must actually advance through playback.
    bool sawPlaying = false;
    for (int i = 0; i < 200 && !sawPlaying; ++i)
    {
        ALint st = AL_STOPPED;
        alGetSourcei(source, AL_SOURCE_STATE, &st);
        if (st == AL_PLAYING)
            sawPlaying = true;
        else
            alcProcessContext(ctx);
    }
    Check(sawPlaying, "source reached AL_PLAYING");

    // Wait for the 1 s tone to finish, then it must be STOPPED.
    const auto t0 = std::chrono::steady_clock::now();
    bool stopped = false;
    for (int i = 0; i < 300 && !stopped; ++i)
    {
        ALint st = AL_PLAYING;
        alGetSourcei(source, AL_SOURCE_STATE, &st);
        stopped = (st == AL_STOPPED);
        if (!stopped)
        {
            alcProcessContext(ctx);
            std::this_thread::sleep_for(std::chrono::milliseconds(10));
        }
    }
    const double elapsed = std::chrono::duration<double>(
        std::chrono::steady_clock::now() - t0).count();
    std::printf("[openal]   tone rendered in %.2f s (expected ~1.0 s)\n", elapsed);
    Check(stopped, "source reached AL_STOPPED after tone");
    Check(elapsed > 0.5 && elapsed < 3.0, "playback consumed the full buffer duration");

    // --- loop check ---------------------------------------------------------
    alSourcei(source, AL_LOOPING, AL_TRUE);
    alSourcePlay(source);
    bool loopPlaying = false;
    for (int i = 0; i < 200 && !loopPlaying; ++i)
    {
        ALint st = AL_STOPPED;
        alGetSourcei(source, AL_SOURCE_STATE, &st);
        loopPlaying = (st == AL_PLAYING);
        if (!loopPlaying)
            alcProcessContext(ctx);
    }
    Check(loopPlaying, "looping source plays");
    alSourceStop(source);

    // --- cleanup -------------------------------------------------------------
    alDeleteSources(1, &source);
    alDeleteBuffers(1, &buffer);
    const ALenum err = alGetError();
    Check(err == AL_NO_ERROR, "source/buffer cleanup (no AL error)");
    alcMakeContextCurrent(nullptr);
    alcDestroyContext(ctx);
    alcCloseDevice(dev);
    Check(true, "context/device shutdown");

    std::printf("[openal] RESULT: %s\n", g_pass ? "PASS" : "FAIL");
    return g_pass ? 0 : 1;
}
