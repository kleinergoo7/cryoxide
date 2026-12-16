// FMOD C++ API stubs for the mingw Windows build. The SDK ships only a
// MSVC-mangled fmodex64_vc.lib for x64, which GCC cannot link; these
// no-op definitions (returning FMOD_ERR_NOTREADY) let CrySoundSystem
// load and run silently, matching the Linux stub-device behaviour.
#include <fmod.hpp>
#include <fmod_event.hpp>

#define STUB FMOD_RESULT F_API
// Dummy non-null objects returned for created FMOD handles: the engine
// checks FMOD_OK and then uses the handle; zeroed dummies keep every
// subsequent (stubbed) call safe and silent.
static void* fmod_dummy()
{
    static char buf[8192];
    return buf;
}
namespace FMOD {

STUB System::loadPlugin(const char*, FMOD_PLUGINTYPE*, int*) { return FMOD_OK; }
STUB System::unloadPlugin(FMOD_PLUGINTYPE, int) { return FMOD_OK; }
STUB System::createSound(const char*, FMOD_MODE, FMOD_CREATESOUNDEXINFO*, Sound** sound) { if (sound) *sound = (Sound*)fmod_dummy(); return FMOD_OK; }
STUB System::createStream(const char*, FMOD_MODE, FMOD_CREATESOUNDEXINFO*, Sound** sound) { if (sound) *sound = (Sound*)fmod_dummy(); return FMOD_OK; }
STUB System::createDSPByIndex(int, DSP** dsp) { if (dsp) *dsp = (DSP*)fmod_dummy(); return FMOD_OK; }
STUB System::setReverbProperties(const FMOD_REVERB_PROPERTIES*) { return FMOD_OK; }
STUB System::addDSP(DSP*, DSPConnection** conn) { if (conn) *conn = (DSPConnection*)fmod_dummy(); return FMOD_OK; }
STUB System::getRecordPosition(unsigned int* pos) { if (pos) *pos = 0; return FMOD_OK; }
STUB System::recordStart(Sound*, bool) { return FMOD_OK; }
STUB System::recordStop() { return FMOD_OK; }
STUB System::isRecording(bool* rec) { if (rec) *rec = false; return FMOD_OK; }

STUB Sound::getUserData(void** ud) { if (ud) *ud = fmod_dummy(); return FMOD_OK; }
STUB Sound::getDefaults(float* f, float* v, float* p, int* pr) { if (f) *f = 44100.f; if (v) *v = 1.f; if (p) *p = 0.f; if (pr) *pr = 0; return FMOD_OK; }
STUB Sound::getLength(unsigned int* len, FMOD_TIMEUNIT) { if (len) *len = 0; return FMOD_OK; }
STUB Sound::getFormat(FMOD_SOUND_TYPE*, FMOD_SOUND_FORMAT*, int*, int*) { return FMOD_OK; }
STUB Sound::lock(unsigned int, unsigned int, void** p1, void** p2, unsigned int* l1, unsigned int* l2) { if (p1) *p1 = 0; if (p2) *p2 = 0; if (l1) *l1 = 0; if (l2) *l2 = 0; return FMOD_OK; }
STUB Sound::unlock(void*, void*, unsigned int, unsigned int) { return FMOD_OK; }
STUB Sound::release() { return FMOD_OK; }

STUB DSP::getActive(bool* a) { if (a) *a = false; return FMOD_OK; }
STUB DSP::setParameter(int, float) { return FMOD_OK; }
STUB DSP::getParameterInfo(int, char*, char*, char*, int, float*, float*) { return FMOD_OK; }
STUB DSP::remove() { return FMOD_OK; }

STUB Event::getInfo(int* i, char** n, FMOD_EVENT_INFO*) { if (i) *i = 0; if (n) *n = 0; return FMOD_OK; }
STUB Event::getState(FMOD_EVENT_STATE* s) { if (s) *s = (FMOD_EVENT_STATE)0; return FMOD_OK; }

} // namespace FMOD

// Extended stubs (symbols referenced by MusicSystem.cpp).
namespace FMOD {
STUB System::createDSPByType(FMOD_DSP_TYPE, DSP** dsp) { if (dsp) *dsp = (DSP*)fmod_dummy(); return FMOD_OK; }
STUB System::getSpeakerMode(FMOD_SPEAKERMODE* m) { if (m) *m = FMOD_SPEAKERMODE_STEREO; return FMOD_OK; }
STUB System::playSound(FMOD_CHANNELINDEX, Sound*, bool, Channel** ch) { if (ch) *ch = (Channel*)fmod_dummy(); return FMOD_OK; }

STUB Channel::getPosition(unsigned int* p, unsigned int) { if (p) *p = (EventParameter*)fmod_dummy(); return FMOD_OK; }
STUB Channel::getReverbProperties(FMOD_REVERB_CHANNELPROPERTIES*) { return FMOD_OK; }
STUB Channel::setReverbProperties(const FMOD_REVERB_CHANNELPROPERTIES*) { return FMOD_OK; }
STUB Channel::setPaused(bool) { return FMOD_OK; }
STUB Channel::setPriority(int) { return FMOD_OK; }
STUB Channel::setSpeakerMix(float, float, float, float, float, float, float, float) { return FMOD_OK; }
STUB Channel::setVolume(float) { return FMOD_OK; }
STUB Channel::stop() { return FMOD_OK; }

STUB Event::getParameterByIndex(int, EventParameter** p) { if (p) *p = (EventParameter*)fmod_dummy(); return FMOD_OK; }
STUB Event::getParameter(const char*, EventParameter** p) { if (p) *p = (EventParameter*)fmod_dummy(); return FMOD_OK; }
STUB Event::getPropertyByIndex(int, void*, bool) { return FMOD_OK; }
STUB Event::set3DAttributes(const FMOD_VECTOR*, const FMOD_VECTOR*, const FMOD_VECTOR*) { return FMOD_OK; }
STUB Event::setCallback(FMOD_EVENT_CALLBACK, void*) { return FMOD_OK; }
STUB Event::setPaused(bool) { return FMOD_OK; }
STUB Event::setPropertyByIndex(int, void*, bool) { return FMOD_OK; }
STUB Event::setVolume(float) { return FMOD_OK; }
STUB Event::start() { return FMOD_OK; }
STUB Event::stop(bool) { return FMOD_OK; }

STUB EventParameter::getInfo(int* i, char** n) { if (i) *i = 0; if (n) *n = 0; return FMOD_OK; }
STUB EventParameter::getValue(float* v) { if (v) *v = 0.f; return FMOD_OK; }
STUB EventParameter::setValue(float) { return FMOD_OK; }
} // namespace FMOD

// libvorbisfile callbacks used by OGGDecoder: report EOF/errors so the
// decoder stops cleanly (no external vorbis libs in the Windows build).
extern "C" int ov_open_callbacks(void* d, void* v, const void* i, long s, void* c) { (void)d; (void)v; (void)i; (void)s; (void)c; return -1; }
extern "C" int ov_read(void*, char*, int, int, int, long*) { return 0; }
extern "C" int ov_clear(void*) { return 0; }
extern "C" void* ov_comment(void*, int*) { return 0; }
extern "C" void* ov_info(void*, int) { return 0; }
extern "C" int ov_pcm_seek(void*, long) { return -1; }
extern "C" long ov_pcm_total(void*, int) { return 0; }
extern "C" int ov_seekable(const void*) { return 0; }
extern "C" void _vorbis_window_init(void*) {}

#include <fmod_event_net.h>
namespace FMOD {
STUB Channel::get3DAttributes(FMOD_VECTOR*, FMOD_VECTOR*) { return FMOD_OK; }
STUB Channel::get3DPanLevel(float* v) { if (v) *v = 1.f; return FMOD_OK; }
STUB Channel::getAudibility(float* v) { if (v) *v = 0.f; return FMOD_OK; }
STUB Channel::getFrequency(float* v) { if (v) *v = 0.f; return FMOD_OK; }
STUB Channel::getMode(unsigned int* m) { if (m) *m = 0; return FMOD_OK; }
STUB Channel::getPan(float* v) { if (v) *v = 0.f; return FMOD_OK; }
STUB Channel::getPaused(bool* b) { if (b) *b = true; return FMOD_OK; }
STUB Channel::getPriority(int* p) { if (p) *p = 128; return FMOD_OK; }
STUB Channel::getVolume(float* v) { if (v) *v = 1.f; return FMOD_OK; }
STUB Channel::isPlaying(bool* b) { if (b) *b = false; return FMOD_OK; }
STUB Channel::set3DAttributes(const FMOD_VECTOR*, const FMOD_VECTOR*) { return FMOD_OK; }
STUB Channel::set3DMinMaxDistance(float, float) { return FMOD_OK; }
STUB Channel::set3DPanLevel(float) { return FMOD_OK; }
STUB Channel::setFrequency(float) { return FMOD_OK; }
STUB Channel::setMode(unsigned int) { return FMOD_OK; }
STUB Channel::setPan(float) { return FMOD_OK; }
STUB Channel::setPosition(unsigned int, FMOD_TIMEUNIT) { return FMOD_OK; }

STUB ChannelGroup::addDSP(DSP*, DSPConnection** c) { if (c) *c = (DSPConnection*)fmod_dummy(); return FMOD_OK; }

STUB DSP::getParameter(int, float* v, char*, int) { if (v) *v = 0.f; return FMOD_OK; }
STUB DSP::release() { return FMOD_OK; }
STUB DSP::setBypass(bool) { return FMOD_OK; }

STUB Event::get3DAttributes(FMOD_VECTOR*, FMOD_VECTOR*, FMOD_VECTOR*) { return FMOD_OK; }
STUB Event::getCategory(EventCategory** c) { if (c) *c = (EventCategory*)fmod_dummy(); return FMOD_OK; }
STUB Event::getPaused(bool* b) { if (b) *b = true; return FMOD_OK; }
STUB Event::getProperty(const char*, void*, bool) { return FMOD_OK; }
STUB Event::getVolume(float* v) { if (v) *v = 1.f; return FMOD_OK; }
STUB Event::set3DOcclusion(float, float) { return FMOD_OK; }

STUB EventParameter::getRange(float* a, float* b) { if (a) *a = 0.f; if (b) *b = 1.f; return FMOD_OK; }

STUB System::getChannelsPlaying(int* n) { if (n) *n = 0; return FMOD_OK; }

FMOD_RESULT NetEventSystem_Update() { return FMOD_OK; }
} // namespace FMOD

// EventSystem/EventCategory methods are virtual in fmod_event.hpp; the
// engine calls getSystemObject/getCategory on the created handles and
// passes out-params it then dereferences. Give the dummy handles fake
// vtables: known slots get real stubs, everything else is a no-op
// returning FMOD_OK.
extern "C" long fmod_stub_vfunc() { return 0; }
extern "C" long fmod_stub_getsystem(void*, void** out) { if (out) *out = fmod_dummy(); return 0; }
extern "C" long fmod_stub_getvolume(void*, float* out) { if (out) *out = 1.0f; return 0; }
extern "C" long fmod_stub_getinfo2(void*, int* idx, char** name) { if (idx) *idx = 0; if (name) *name = (char*)""; return 0; }
static void* fmod_dummy_with_vtable(void** vtable, char* obj)
{
    *(void**)obj = vtable;
    return obj;
}
extern "C" void* fmod_dummy_eventcategory()
{
    static void* vtable[64];
    static char obj[1024];
    if (!vtable[0])
    {
        for (int i = 0; i < 64; i++) vtable[i] = (void*)fmod_stub_vfunc;
        vtable[0] = (void*)fmod_stub_getinfo2;   // EventCategory::getInfo
        vtable[8] = (void*)fmod_stub_getvolume;  // EventCategory::getVolume
    }
    return fmod_dummy_with_vtable(vtable, obj);
}
extern "C" long fmod_stub_getcategory(void*, const char*, void** out) { if (out) *out = fmod_dummy_eventcategory(); return 0; }
extern "C" long fmod_stub_getproject(void* self, void** out) { (void)self; if (out) *out = fmod_dummy_eventcategory(); return 0; }
extern "C" long fmod_stub_getnum(void*, int* n) { if (n) *n = 0; return 0; }
FMOD_RESULT FMOD_EventSystem_Create(FMOD_EVENTSYSTEM** es)
{
    static void* vtable[128];
    static char event_system_obj[1024];
    if (!vtable[0])
    {
        for (int i = 0; i < 128; i++) vtable[i] = (void*)fmod_stub_vfunc;
        vtable[7] = (void*)fmod_stub_getsystem;    // getSystemObject
        vtable[13] = (void*)fmod_stub_getnum;      // getNumProjects
        vtable[14] = (void*)fmod_stub_getcategory; // getCategory
        vtable[15] = (void*)fmod_stub_getcategory; // getCategoryByIndex (name arg ignored)
        vtable[16] = (void*)fmod_stub_getnum;      // getNumCategories
        vtable[17] = (void*)fmod_stub_getcategory; // getGroup
        vtable[18] = (void*)fmod_stub_getproject;  // getEvent
        vtable[11] = (void*)fmod_stub_getproject;  // getProject
        vtable[12] = (void*)fmod_stub_getproject;  // getProjectByIndex
        vtable[9] = (void*)fmod_stub_getproject;   // load: (name, mode, EventProject**)
    }
    *(void**)event_system_obj = vtable;
    if (es) *es = (FMOD_EVENTSYSTEM*)event_system_obj;
    return FMOD_OK;
}
FMOD_RESULT FMOD_Memory_Initialize(void*, int, FMOD_MEMORY_ALLOCCALLBACK, FMOD_MEMORY_REALLOCCALLBACK, FMOD_MEMORY_FREECALLBACK) { return FMOD_OK; }
extern "C" FMOD_RESULT FMOD_Debug_SetLevel(unsigned int) { return FMOD_OK; }

namespace FMOD {
STUB ChannelGroup::getPaused(bool* b) { if (b) *b = true; return FMOD_OK; }
STUB ChannelGroup::getVolume(float* v) { if (v) *v = 1.f; return FMOD_OK; }
STUB ChannelGroup::setPaused(bool) { return FMOD_OK; }
STUB ChannelGroup::setVolume(float) { return FMOD_OK; }

FMOD_RESULT NetEventSystem_Init(EventSystem*, unsigned short) { return FMOD_OK; }
FMOD_RESULT NetEventSystem_Shutdown() { return FMOD_OK; }

STUB System::close() { return FMOD_OK; }
STUB System::getAdvancedSettings(FMOD_ADVANCEDSETTINGS*) { return FMOD_OK; }
STUB System::getCPUUsage(float* a, float* b, float* c, float* d) { if (a) *a = 0; if (b) *b = 0; if (c) *c = 0; if (d) *d = 0; return FMOD_OK; }
STUB System::getDriverCaps(int, unsigned int* flags, int* minrate, int* maxrate, FMOD_SPEAKERMODE*) { if (flags) *flags = 0; if (minrate) *minrate = 0; if (maxrate) *maxrate = 0; return FMOD_OK; }
STUB System::getDriverInfo(int id, char* name, int, FMOD_GUID*) { if (id != 0) return FMOD_ERR_NOTREADY; if (name) { const char* d = "Default"; while (*d) *name++ = *d++; *name = 0; } return FMOD_OK; }
STUB System::getDriver(int* id) { if (id) *id = 0; return FMOD_OK; }
STUB System::getDSPBufferSize(unsigned int* len, int* blocks) { if (len) *len = 1024; if (blocks) *blocks = 4; return FMOD_OK; }
STUB System::getHardwareChannels(int* a, int* b, int* c) { if (a) *a = 0; if (b) *b = 0; if (c) *c = 0; return FMOD_OK; }
STUB System::getMasterChannelGroup(ChannelGroup** g) { if (g) *g = (ChannelGroup*)fmod_dummy(); return FMOD_OK; }
STUB System::getNumDrivers(int* n) { if (n) *n = 0; return FMOD_OK; }
STUB System::getOutput(FMOD_OUTPUTTYPE* t) { if (t) *t = FMOD_OUTPUTTYPE_AUTODETECT; return FMOD_OK; }
STUB System::getOutputHandle(void** h) { if (h) *h = fmod_dummy(); return FMOD_OK; }
STUB System::getRecordDriverInfo(int id, char* name, int, FMOD_GUID*) { if (id != 0) return FMOD_ERR_NOTREADY; if (name) { const char* d = "Default"; while (*d) *name++ = *d++; *name = 0; } return FMOD_OK; }
STUB System::getSoftwareFormat(int* rate, FMOD_SOUND_FORMAT*, int* chans, int* bits, FMOD_DSP_RESAMPLER*, int*) { if (rate) *rate = 44100; if (chans) *chans = 2; if (bits) *bits = 16; return FMOD_OK; }
STUB System::getVersion(unsigned int* v) { if (v) *v = FMOD_VERSION; return FMOD_OK; }
STUB System::init(int, unsigned int, void*) { return FMOD_OK; }
STUB System::set3DSettings(float, float, float) { return FMOD_OK; }
STUB System::setAdvancedSettings(FMOD_ADVANCEDSETTINGS*) { return FMOD_OK; }
STUB System::setDriver(int) { return FMOD_OK; }
STUB System::setDSPBufferSize(unsigned int, int) { return FMOD_OK; }
STUB System::setFileSystem(FMOD_FILE_OPENCALLBACK, FMOD_FILE_CLOSECALLBACK, FMOD_FILE_READCALLBACK, FMOD_FILE_SEEKCALLBACK, int) { return FMOD_OK; }
STUB System::setHardwareChannels(int, int, int, int) { return FMOD_OK; }
STUB System::setOutput(FMOD_OUTPUTTYPE) { return FMOD_OK; }
STUB System::setSoftwareChannels(int) { return FMOD_OK; }
STUB System::setSoftwareFormat(int, FMOD_SOUND_FORMAT, int, int, FMOD_DSP_RESAMPLER) { return FMOD_OK; }
STUB System::setSpeakerMode(FMOD_SPEAKERMODE) { return FMOD_OK; }
} // namespace FMOD

FMOD_RESULT FMOD_System_Create(FMOD_SYSTEM** sys) { if (sys) *sys = (FMOD_SYSTEM*)fmod_dummy(); return FMOD_OK; }
FMOD_RESULT FMOD_Memory_GetStats(int* cur, int* pts) { if (cur) *cur = 0; if (pts) *pts = 0; return FMOD_OK; }
