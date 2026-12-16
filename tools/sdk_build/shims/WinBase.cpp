// WinBase.cpp - POSIX implementation of the Linux Win32-wrapper API that
// CryCommon declares (Linux_Win32Wrapper.h / LinuxSpecific.h / platform.h /
// MultiThread.h) for the CryENGINE2 Linux64 build. The SDK snapshot does
// not ship this file; platform_impl.h:255 states these functions are
// "implemented in WinBase.cpp". Handle values are indices into a registry
// (CHandle<int,-1> cannot hold pointers on LP64), except that all access
// goes through the APIs implemented here.
#define eCryModule eCryM_System
#include <CryModuleDefs.h>
#include <platform.h>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <strings.h>
#include <ctype.h>
#include <dirent.h>
#include <fnmatch.h>
#include <pthread.h>
#include <chrono> // Phase 4: steady_clock / sleep_for
#include <thread>
#include <signal.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>
#include <fcntl.h>
#include <limits.h>
#include <map>
#include <string>
#include <vector>

#ifndef WAIT_OBJECT_0
#define WAIT_OBJECT_0 ((DWORD)0)
#endif
#ifndef WAIT_TIMEOUT
#define WAIT_TIMEOUT ((DWORD)258)
#endif
#ifndef WAIT_FAILED
#define WAIT_FAILED ((DWORD)0xFFFFFFFF)
#endif
#ifndef INFINITE
#define INFINITE ((DWORD)0xFFFFFFFF)
#endif
#ifndef _A_ARCH
#define _A_ARCH (0x20)
#endif
#ifndef FILE_ATTRIBUTE_DIRECTORY
#define FILE_ATTRIBUTE_DIRECTORY 0x00000010
#endif
#ifndef FILE_ATTRIBUTE_NORMAL
#define FILE_ATTRIBUTE_NORMAL 0x00000080
#endif
#ifndef INVALID_FILE_ATTRIBUTES
#define INVALID_FILE_ATTRIBUTES ((DWORD)0xFFFFFFFF)
#endif

// ---------------------------------------------------------------------------
// small helpers
// ---------------------------------------------------------------------------
static void fmt_i64_buf(long long v, char *buf, int radix)
{
    char tmp[70]; int i = 0; bool neg = false;
    unsigned long long u;
    if (radix == 10 && v < 0) { neg = true; u = (unsigned long long)(-(v + 1)) + 1ULL; }
    else u = (unsigned long long)v;
    if (u == 0) tmp[i++] = '0';
    while (u) { unsigned d = u % (unsigned)radix; tmp[i++] = d < 10 ? char('0' + d) : char('a' + d - 10); u /= (unsigned)radix; }
    char *p = buf;
    if (neg) *p++ = '-';
    while (i) *p++ = tmp[--i];
    *p = 0;
}

int strcmpi(const char *a, const char *b) { return strcasecmp(a, b); }
char *ltoa(long v, char *buf, int radix) { fmt_i64_buf(v, buf, radix); return buf; }
char *_ui64toa(unsigned long long v, char *buf, int radix) { fmt_i64_buf((long long)v, buf, radix); return buf; }
long long _atoi64(char *str) { return strtoll(str, NULL, 10); }
int memicmp(const char *s1, const char *s2, DWORD len) { return strncasecmp(s1, s2, len); }

extern "C" char *strlwr(char *str) { for (char *p = str; *p; ++p) *p = (char)tolower((unsigned char)*p); return str; }
extern "C" char *strupr(char *str) { for (char *p = str; *p; ++p) *p = (char)toupper((unsigned char)*p); return str; }

char *_strtime(char *date) { time_t t = time(NULL); struct tm *tmv = localtime(&t); strftime(date, 9, "%H:%M:%S", tmv); return date; }
char *_strdate(char *date) { time_t t = time(NULL); struct tm *tmv = localtime(&t); strftime(date, 9, "%m/%d/%y", tmv); return date; }

unsigned int GetCurrentThreadId() { return (unsigned int)syscall(SYS_gettid); }

bool QueryPerformanceCounter(LARGE_INTEGER *counter)
{
    // Phase 4: std::chrono::steady_clock (monotonic); 100ns units preserved
    // so engine timer math is unchanged.
    using namespace std::chrono;
    counter->QuadPart = (LONGLONG)duration_cast<nanoseconds>(
        steady_clock::now().time_since_epoch()).count() / 100LL;
    return true;
}
bool QueryPerformanceFrequency(LARGE_INTEGER *frequency)
{
    frequency->QuadPart = 10000000LL; // matches QPC units above (100ns)
    return true;
}

static void sleep_ms(unsigned int ms)
{
    // Phase 4: portable sleep (std::this_thread handles EINTR internally).
    std::this_thread::sleep_for(std::chrono::milliseconds(ms));
}
DWORD Sleep(DWORD dwMilliseconds) { sleep_ms(dwMilliseconds); return 0; }
DWORD SleepEx(DWORD dwMilliseconds, BOOL) { sleep_ms(dwMilliseconds); return 0; }
void CrySleep(unsigned int dwMilliseconds) { sleep_ms(dwMilliseconds); }

void OutputDebugString(const char *str) { if (str) { fputs(str, stderr); fflush(stderr); } }
void DebugBreak() { raise(SIGTRAP); }

// ---------------------------------------------------------------------------
// interlocked (MultiThread.h Linux declarations)
// ---------------------------------------------------------------------------
long CryInterlockedIncrement(int volatile *lpAddend) { return (long)__sync_add_and_fetch((int *)lpAddend, 1); }
long CryInterlockedDecrement(int volatile *lpAddend) { return (long)__sync_sub_and_fetch((int *)lpAddend, 1); }
long CryInterlockedExchangeAdd(long volatile *lpAddend, long Value) { return __sync_fetch_and_add((long *)lpAddend, Value); }
long CryInterlockedCompareExchange(long volatile *dst, long exchange, long comperand)
{
    return __sync_val_compare_and_swap((long *)dst, comperand, exchange);
}
void *CryInterlockedCompareExchangePointer(void *volatile *dst, void *exchange, void *comperand)
{
    return __sync_val_compare_and_swap(dst, comperand, exchange);
}

// ---------------------------------------------------------------------------
// critical sections (recursive pthread mutexes)
// ---------------------------------------------------------------------------
static pthread_mutex_t *make_cs()
{
    pthread_mutex_t *m = (pthread_mutex_t *)malloc(sizeof(pthread_mutex_t));
    pthread_mutexattr_t attr;
    pthread_mutexattr_init(&attr);
#ifdef PTHREAD_MUTEX_RECURSIVE
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE);
#else
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE_NP);
#endif
    pthread_mutex_init(m, &attr);
    pthread_mutexattr_destroy(&attr);
    return m;
}
void *CryCreateCriticalSection() { return make_cs(); }
void CryDeleteCriticalSection(void *cs)
{
    if (!cs) return;
    pthread_mutex_destroy((pthread_mutex_t *)cs);
    free(cs);
}
void CryEnterCriticalSection(void *cs) { if (cs) pthread_mutex_lock((pthread_mutex_t *)cs); }
void CryLeaveCriticalSection(void *cs) { if (cs) pthread_mutex_unlock((pthread_mutex_t *)cs); }
bool CryTryCriticalSection(void *cs) { return cs && pthread_mutex_trylock((pthread_mutex_t *)cs) == 0; }
void CryInitializeCriticalSection(void *cs)
{
    if (!cs) return;
    pthread_mutexattr_t attr;
    pthread_mutexattr_init(&attr);
#ifdef PTHREAD_MUTEX_RECURSIVE
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE);
#else
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE_NP);
#endif
    pthread_mutex_init((pthread_mutex_t *)cs, &attr);
    pthread_mutexattr_destroy(&attr);
}

// ---------------------------------------------------------------------------
// handle registry
// ---------------------------------------------------------------------------
enum HandleKind { HK_File, HK_Event, HK_Mutex, HK_Thread };
struct HandleObj
{
    HandleKind kind;
    int fd;                 // HK_File
    pthread_mutex_t mutex;  // HK_Event / HK_Mutex
    pthread_cond_t cond;    // HK_Event
    bool signaled;          // HK_Event
    bool manualReset;       // HK_Event
    pthread_t thread;       // HK_Thread
    volatile int finished;  // HK_Thread
    DWORD threadId;         // HK_Thread
    HandleObj() : kind(HK_File), fd(-1), signaled(false), manualReset(false), finished(0), threadId(0) {}
};

static pthread_mutex_t g_regMutex = PTHREAD_MUTEX_INITIALIZER;
static std::map<int, HandleObj *> g_registry;
static int g_nextHandle = 1000;

static HandleObj *lookup_handle(HANDLE h)
{
    int key = (int)h;
    pthread_mutex_lock(&g_regMutex);
    std::map<int, HandleObj *>::iterator it = g_registry.find(key);
    HandleObj *obj = it == g_registry.end() ? NULL : it->second;
    pthread_mutex_unlock(&g_regMutex);
    return obj;
}
static HANDLE register_handle(HandleObj *obj)
{
    pthread_mutex_lock(&g_regMutex);
    int key = g_nextHandle++;
    g_registry[key] = obj;
    pthread_mutex_unlock(&g_regMutex);
    return HANDLE(key);
}

// ---------------------------------------------------------------------------
// file API
// ---------------------------------------------------------------------------
HANDLE CreateFile(const char *lpFileName, DWORD dwDesiredAccess, DWORD dwShareMode, void *lpSecurityAttributes,
                  DWORD dwCreationDisposition, DWORD dwFlagsAndAttributes, HANDLE hTemplateFile)
{
    (void)dwShareMode; (void)lpSecurityAttributes; (void)dwFlagsAndAttributes; (void)hTemplateFile;
    int flags = 0;
    if (dwDesiredAccess == GENERIC_READ) flags |= O_RDONLY;
    else if (dwDesiredAccess == GENERIC_WRITE) flags |= O_WRONLY;
    else flags |= O_RDWR;
    switch (dwCreationDisposition)
    {
    case CREATE_NEW: flags |= O_CREAT | O_EXCL; break;
    case CREATE_ALWAYS: flags |= O_CREAT | O_TRUNC; break;
    case OPEN_ALWAYS: flags |= O_CREAT; break;
    case TRUNCATE_EXISTING: flags |= O_TRUNC; break;
    case OPEN_EXISTING: default: break;
    }
    int fd = open(lpFileName, flags, 0666);
    if (fd < 0) return HANDLE(-1);
    HandleObj *obj = new HandleObj();
    obj->kind = HK_File; obj->fd = fd;
    return register_handle(obj);
}

BOOL CloseHandle(HANDLE hObject)
{
    int key = (int)hObject;
    pthread_mutex_lock(&g_regMutex);
    std::map<int, HandleObj *>::iterator it = g_registry.find(key);
    if (it == g_registry.end())
    {
        pthread_mutex_unlock(&g_regMutex);
        return FALSE;
    }
    HandleObj *obj = it->second;
    g_registry.erase(it);
    pthread_mutex_unlock(&g_regMutex);
    if (obj->kind == HK_File && obj->fd >= 0) close(obj->fd);
    else if (obj->kind == HK_Event) { pthread_mutex_destroy(&obj->mutex); pthread_cond_destroy(&obj->cond); }
    else if (obj->kind == HK_Mutex) pthread_mutex_destroy(&obj->mutex);
    else if (obj->kind == HK_Thread) pthread_detach(obj->thread);
    delete obj;
    return TRUE;
}

static bool read_into(HANDLE hFile, LPVOID lpBuffer, DWORD nNumberOfBytesToRead, LPDWORD lpNumberOfBytesRead, LPOVERLAPPED lpOverlapped)
{
    HandleObj *obj = lookup_handle(hFile);
    if (!obj || obj->kind != HK_File) return false;
    ssize_t r;
    if (lpOverlapped)
    {
        off_t off = ((off_t)lpOverlapped->OffsetHigh << 32) | lpOverlapped->Offset;
        r = pread(obj->fd, lpBuffer, nNumberOfBytesToRead, off);
    }
    else
        r = read(obj->fd, lpBuffer, nNumberOfBytesToRead);
    if (r < 0) return false;
    if (lpNumberOfBytesRead) *lpNumberOfBytesRead = (DWORD)r;
    if (lpOverlapped) lpOverlapped->dwNumberOfBytesTransfered = (DWORD)r;
    return true;
}

BOOL ReadFile(HANDLE hFile, LPVOID lpBuffer, DWORD nNumberOfBytesToRead, LPDWORD lpNumberOfBytesRead, LPOVERLAPPED lpOverlapped)
{
    return read_into(hFile, lpBuffer, nNumberOfBytesToRead, lpNumberOfBytesRead, lpOverlapped) ? TRUE : FALSE;
}
BOOL ReadFileEx(HANDLE hFile, LPVOID lpBuffer, DWORD nNumberOfBytesToRead, LPOVERLAPPED lpOverlapped, LPOVERLAPPED_COMPLETION_ROUTINE lpCompletionRoutine)
{
    DWORD done = 0;
    if (!read_into(hFile, lpBuffer, nNumberOfBytesToRead, &done, lpOverlapped)) return FALSE;
    if (lpCompletionRoutine) lpCompletionRoutine(0, done, lpOverlapped);
    return TRUE;
}
HRESULT GetOverlappedResult(HANDLE hFile, void *lpOverlapped, LPDWORD lpNumberOfBytesTransferred, BOOL bWait)
{
    (void)hFile; (void)bWait;
    LPOVERLAPPED ov = (LPOVERLAPPED)lpOverlapped;
    if (lpNumberOfBytesTransferred && ov) *lpNumberOfBytesTransferred = ov->dwNumberOfBytesTransfered;
    return 0;
}
BOOL CancelIo(HANDLE hFile) { (void)hFile; return TRUE; }

DWORD SetFilePointer(HANDLE hFile, LONG lDistanceToMove, PLONG lpDistanceToMoveHigh, DWORD dwMoveMethod)
{
    HandleObj *obj = lookup_handle(hFile);
    if (!obj || obj->kind != HK_File) return INVALID_FILE_SIZE;
    if (lpDistanceToMoveHigh && *lpDistanceToMoveHigh != 0)
    {
        // 64-bit distance requested: combine and seek absolutely relative to method on current pos for BEGIN/CURRENT/END via lseek with composed offset for BEGIN.
        long long dist = ((long long)(*lpDistanceToMoveHigh) << 32) | (unsigned long)(unsigned int)lDistanceToMove;
        off_t base = 0;
        if (dwMoveMethod == FILE_CURRENT) base = lseek(obj->fd, 0, SEEK_CUR);
        else if (dwMoveMethod == FILE_END) base = lseek(obj->fd, 0, SEEK_END);
        off_t nv = lseek(obj->fd, base + (off_t)dist, SEEK_SET);
        if (nv < 0) return INVALID_FILE_SIZE;
        *lpDistanceToMoveHigh = (LONG)(nv >> 32);
        return (DWORD)(nv & 0xFFFFFFFFL);
    }
    off_t nv = lseek(obj->fd, (off_t)lDistanceToMove, (int)dwMoveMethod);
    if (nv < 0) return INVALID_FILE_SIZE;
    if (lpDistanceToMoveHigh) *lpDistanceToMoveHigh = (LONG)(nv >> 32);
    return (DWORD)(nv & 0xFFFFFFFFL);
}

DWORD GetFileSize(HANDLE hFile, DWORD *lpFileSizeHigh)
{
    HandleObj *obj = lookup_handle(hFile);
    if (!obj || obj->kind != HK_File) return INVALID_FILE_SIZE;
    struct stat st;
    if (fstat(obj->fd, &st) != 0) return INVALID_FILE_SIZE;
    if (lpFileSizeHigh) *lpFileSizeHigh = (DWORD)(st.st_size >> 32);
    return (DWORD)(st.st_size & 0xFFFFFFFFL);
}

static DWORD file_attrs_from_stat(const struct stat &st)
{
    if (S_ISDIR(st.st_mode)) return FILE_ATTRIBUTE_DIRECTORY;
    return FILE_ATTRIBUTE_NORMAL;
}
DWORD GetFileAttributes(LPCSTR lpFileName)
{
    struct stat st;
    if (stat(lpFileName, &st) != 0) return INVALID_FILE_ATTRIBUTES;
    return file_attrs_from_stat(st);
}
BOOL SetFileAttributes(LPCSTR lpFileName, DWORD attributes)
{
    struct stat st;
    if (stat(lpFileName, &st) != 0) return FALSE;
    mode_t mode = st.st_mode;
    if (attributes & 0x00000001) // READONLY
        mode &= ~(S_IWUSR | S_IWGRP | S_IWOTH);
    else
        mode |= (S_IWUSR | S_IWGRP | S_IWOTH);
    return chmod(lpFileName, mode) == 0 ? TRUE : FALSE;
}
unsigned int CryGetFileAttributes(const char *lpFileName) { return GetFileAttributes(lpFileName); }
bool CrySetFileAttributes(const char *lpFileName, uint32 dwFileAttributes) { return SetFileAttributes(lpFileName, dwFileAttributes) != 0; }

static long long filetime_to_unix100ns(const FILETIME *ft)
{
    ULARGE_INTEGER u;
    memcpy(&u, ft, sizeof(u));
    return (long long)u.QuadPart - 116444736000000000LL; // 100ns units between 1601 and 1970
}
BOOL SetFileTime(HANDLE hFile, const FILETIME *lpCreationTime, const FILETIME *lpLastAccessTime, const FILETIME *lpLastWriteTime)
{
    (void)lpCreationTime;
    HandleObj *obj = lookup_handle(hFile);
    if (!obj || obj->kind != HK_File) return FALSE;
    struct timespec times[2];
    struct stat st;
    if (fstat(obj->fd, &st) != 0) return FALSE;
    times[0] = st.st_atim;
    times[1] = st.st_mtim;
    if (lpLastAccessTime)
    {
        long long v = filetime_to_unix100ns(lpLastAccessTime);
        times[0].tv_sec = (time_t)(v / 10000000LL);
        times[0].tv_nsec = (long)((v % 10000000LL) * 100LL);
    }
    if (lpLastWriteTime)
    {
        long long v = filetime_to_unix100ns(lpLastWriteTime);
        times[1].tv_sec = (time_t)(v / 10000000LL);
        times[1].tv_nsec = (long)((v % 10000000LL) * 100LL);
    }
    return futimens(obj->fd, times) == 0 ? TRUE : FALSE;
}
const uint64 GetFileModifTime(FILE *hFile)
{
    struct stat st;
    if (!hFile || fstat(fileno(hFile), &st) != 0) return 0;
    return (uint64)st.st_mtime;
}

BOOL SystemTimeToFileTime(const SYSTEMTIME *syst, LPFILETIME ft)
{
    // days from civil (Howard Hinnant algorithm), epoch 1970-01-01
    long long y = (long long)syst->wYear - (syst->wMonth <= 2 ? 1 : 0);
    long long era = (y >= 0 ? y : y - 399) / 400;
    unsigned yoe = (unsigned)(y - era * 400);
    unsigned mp = (syst->wMonth + 9) % 12;
    unsigned doy = (153 * mp + 2) / 5 + syst->wDay - 1;
    unsigned doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    long long days1970 = era * 146097LL + (long long)doe - 719468LL;
    unsigned long long v = (unsigned long long)(days1970 + 134774LL) * 864000000000ULL; // to 1601 + 100ns/day... (134774 days 1601->1970)
    v += ((unsigned long long)syst->wHour * 3600ULL + (unsigned long long)syst->wMinute * 60ULL + syst->wSecond) * 10000000ULL;
    v += (unsigned long long)syst->wMilliseconds * 10000ULL;
    ULARGE_INTEGER u;
    u.QuadPart = v;
    memcpy(ft, &u, sizeof(u));
    return TRUE;
}

BOOL DeleteFile(LPCSTR lpFileName) { return unlink(lpFileName) == 0 ? TRUE : FALSE; }
BOOL MoveFile(LPCSTR lpExistingFileName, LPCSTR lpNewFileName) { return rename(lpExistingFileName, lpNewFileName) == 0 ? TRUE : FALSE; }
BOOL RemoveDirectory(LPCSTR lpPathName) { return rmdir(lpPathName) == 0 ? TRUE : FALSE; }
int _mkdir(const char *dirname) { return mkdir(dirname, 0777); }
int CryCreateDirectory(const char *lpPathName, void *lpSecurityAttributes)
{
    (void)lpSecurityAttributes;
    return mkdir(lpPathName, 0777) == 0 ? 1 : 0;
}
DWORD GetCurrentDirectory(DWORD nBufferLength, char *lpBuffer)
{
    char cwd[4096];
    if (!getcwd(cwd, sizeof(cwd))) return 0;
    DWORD need = (DWORD)strlen(cwd) + 1;
    if (lpBuffer && nBufferLength >= need) strcpy(lpBuffer, cwd);
    else if (lpBuffer && nBufferLength > 0) { strncpy(lpBuffer, cwd, nBufferLength - 1); lpBuffer[nBufferLength - 1] = 0; }
    return nBufferLength >= need ? need - 1 : need;
}
int CryGetCurrentDirectory(unsigned int nBufferLength, char *lpBuffer) { return (int)GetCurrentDirectory(nBufferLength, lpBuffer); }
int CryMessageBox(const char *lpText, const char *lpCaption, unsigned int uType)
{
    (void)uType;
    fprintf(stderr, "%s: %s\n", lpCaption ? lpCaption : "Message", lpText ? lpText : "");
    fflush(stderr);
    return 0;
}
BOOL GetUserName(LPSTR lpBuffer, LPDWORD nSize)
{
    const char *name = getlogin();
    char fallback[64];
    if (!name)
    {
        // fall back to uid-based name via environment-free numeric id
        snprintf(fallback, sizeof(fallback), "%u", (unsigned)getuid());
        name = fallback;
    }
    DWORD need = (DWORD)strlen(name) + 1;
    if (!lpBuffer || !nSize || *nSize < need) { if (nSize) *nSize = need; return FALSE; }
    strcpy(lpBuffer, name);
    *nSize = need;
    return TRUE;
}
bool IsBadReadPtr(void *ptr, unsigned int size)
{
    if (!ptr) return true;
    FILE *f = fopen("/proc/self/maps", "r");
    if (!f) return false;
    char line[512];
    uintptr_t begin = (uintptr_t)ptr, end = begin + size;
    bool ok = false;
    while (fgets(line, sizeof(line), f))
    {
        unsigned long lo, hi;
        char perms[8];
        if (sscanf(line, "%lx-%lx %7s", &lo, &hi, perms) == 3 && perms[0] == 'r')
        {
            if (begin >= lo && end <= hi) { ok = true; break; }
        }
    }
    fclose(f);
    return !ok;
}

// ---------------------------------------------------------------------------
// events, mutexes, threads
// ---------------------------------------------------------------------------
static void init_event_obj(HandleObj *obj, BOOL manual, BOOL initial)
{
    pthread_mutex_init(&obj->mutex, NULL);
    pthread_cond_init(&obj->cond, NULL);
    obj->manualReset = manual != FALSE;
    obj->signaled = initial != FALSE;
}
HANDLE CreateEvent(LPSECURITY_ATTRIBUTES, BOOL bManualReset, BOOL bInitialState, LPCSTR)
{
    HandleObj *obj = new HandleObj();
    obj->kind = HK_Event;
    init_event_obj(obj, bManualReset, bInitialState);
    return register_handle(obj);
}
BOOL SetEvent(HANDLE hEvent)
{
    HandleObj *obj = lookup_handle(hEvent);
    if (!obj || obj->kind != HK_Event) return FALSE;
    pthread_mutex_lock(&obj->mutex);
    obj->signaled = true;
    pthread_cond_broadcast(&obj->cond);
    pthread_mutex_unlock(&obj->mutex);
    return TRUE;
}
BOOL ResetEvent(HANDLE hEvent)
{
    HandleObj *obj = lookup_handle(hEvent);
    if (!obj || obj->kind != HK_Event) return FALSE;
    pthread_mutex_lock(&obj->mutex);
    obj->signaled = false;
    pthread_mutex_unlock(&obj->mutex);
    return TRUE;
}
HANDLE CreateMutex(LPSECURITY_ATTRIBUTES, BOOL bInitialOwner, LPCSTR)
{
    HandleObj *obj = new HandleObj();
    obj->kind = HK_Mutex;
    pthread_mutexattr_t attr;
    pthread_mutexattr_init(&attr);
#ifdef PTHREAD_MUTEX_RECURSIVE
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE);
#else
    pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE_NP);
#endif
    pthread_mutex_init(&obj->mutex, &attr);
    pthread_mutexattr_destroy(&attr);
    if (bInitialOwner) pthread_mutex_lock(&obj->mutex);
    return register_handle(obj);
}
BOOL ReleaseMutex(HANDLE hMutex)
{
    HandleObj *obj = lookup_handle(hMutex);
    if (!obj || obj->kind != HK_Mutex) return FALSE;
    return pthread_mutex_unlock(&obj->mutex) == 0 ? TRUE : FALSE;
}

static DWORD wait_event(HandleObj *obj, DWORD ms)
{
    struct timespec deadline;
    bool timed = ms != INFINITE;
    if (timed)
    {
        clock_gettime(CLOCK_REALTIME, &deadline);
        deadline.tv_sec += ms / 1000;
        deadline.tv_nsec += (long)(ms % 1000) * 1000000L;
        if (deadline.tv_nsec >= 1000000000L) { deadline.tv_sec++; deadline.tv_nsec -= 1000000000L; }
    }
    pthread_mutex_lock(&obj->mutex);
    while (!obj->signaled)
    {
        int rc;
        if (timed) rc = pthread_cond_timedwait(&obj->cond, &obj->mutex, &deadline);
        else rc = pthread_cond_wait(&obj->cond, &obj->mutex);
        if (rc != 0) break;
    }
    bool sig = obj->signaled;
    if (sig && !obj->manualReset) obj->signaled = false;
    pthread_mutex_unlock(&obj->mutex);
    return sig ? WAIT_OBJECT_0 : WAIT_TIMEOUT;
}
static bool obj_signaled(HandleObj *obj)
{
    if (!obj) return false;
    if (obj->kind == HK_Event)
    {
        pthread_mutex_lock(&obj->mutex);
        bool s = obj->signaled;
        if (s && !obj->manualReset) obj->signaled = false;
        pthread_mutex_unlock(&obj->mutex);
        return s;
    }
    if (obj->kind == HK_Thread) return obj->finished != 0;
    if (obj->kind == HK_File) return true;
    if (obj->kind == HK_Mutex) return pthread_mutex_trylock(&obj->mutex) == 0 ? (pthread_mutex_unlock(&obj->mutex), true) : false;
    return false;
}
static DWORD wait_any_poll(HANDLE *handles, DWORD count, bool waitAll, DWORD ms)
{
    DWORD waited = 0;
    for (;;)
    {
        DWORD firstHit = WAIT_FAILED;
        bool all = true;
        for (DWORD i = 0; i < count; ++i)
        {
            HandleObj *obj = lookup_handle(handles[i]);
            bool s = obj_signaled(obj);
            if (s && firstHit == WAIT_FAILED) firstHit = i;
            if (!s) all = false;
        }
        if (waitAll ? all : (firstHit != WAIT_FAILED)) return waitAll ? WAIT_OBJECT_0 : WAIT_OBJECT_0 + firstHit;
        if (ms != INFINITE && waited >= ms) return WAIT_TIMEOUT;
        sleep_ms(1);
        waited += 1;
    }
}
DWORD WaitForSingleObject(HANDLE hHandle, DWORD dwMilliseconds)
{
    HandleObj *obj = lookup_handle(hHandle);
    if (!obj) return WAIT_FAILED;
    if (obj->kind == HK_Event) return wait_event(obj, dwMilliseconds);
    if (obj->kind == HK_Mutex)
    {
        if (dwMilliseconds == 0)
            return pthread_mutex_trylock(&obj->mutex) == 0 ? WAIT_OBJECT_0 : WAIT_TIMEOUT;
        DWORD waited = 0;
        for (;;)
        {
            if (pthread_mutex_trylock(&obj->mutex) == 0) return WAIT_OBJECT_0;
            if (dwMilliseconds != INFINITE && waited >= dwMilliseconds) return WAIT_TIMEOUT;
            sleep_ms(1); waited += 1;
        }
    }
    HANDLE hs[1]; hs[0] = hHandle;
    return wait_any_poll(hs, 1, false, dwMilliseconds);
}
DWORD WaitForSingleObjectEx(HANDLE hHandle, DWORD dwMilliseconds, BOOL) { return WaitForSingleObject(hHandle, dwMilliseconds); }
DWORD WaitForMultipleObjectsEx(DWORD nCount, const HANDLE *lpHandles, BOOL bWaitAll, DWORD dwMilliseconds, BOOL)
{
    return wait_any_poll(const_cast<HANDLE *>(lpHandles), nCount, bWaitAll != FALSE, dwMilliseconds);
}

struct ThreadStartInfo { LPTHREAD_START_ROUTINE fn; LPVOID param; HandleObj *obj; };
static void *thread_trampoline(void *arg)
{
    ThreadStartInfo *info = (ThreadStartInfo *)arg;
    info->obj->threadId = GetCurrentThreadId();
    DWORD rc = info->fn(info->param);
    info->obj->finished = 1;
    delete info;
    return (void *)(uintptr_t)rc;
}
HANDLE CreateThread(LPSECURITY_ATTRIBUTES, SIZE_T, LPTHREAD_START_ROUTINE lpStartAddress, LPVOID lpParameter, DWORD, LPDWORD lpThreadId)
{
    HandleObj *obj = new HandleObj();
    obj->kind = HK_Thread;
    HANDLE h = register_handle(obj);
    ThreadStartInfo *info = new ThreadStartInfo();
    info->fn = lpStartAddress; info->param = lpParameter; info->obj = obj;
    if (pthread_create(&obj->thread, NULL, thread_trampoline, info) != 0)
    {
        delete info;
        return HANDLE(-1);
    }
    if (lpThreadId) *lpThreadId = obj->threadId; // may still be 0 if trampoline has not run yet; Win32 callers re-read via handle
    return h;
}

// ---------------------------------------------------------------------------
// path helpers
// ---------------------------------------------------------------------------
void _splitpath(const char *inpath, char *drv, char *dir, char *fname, char *ext)
{
    if (drv) drv[0] = 0;
    const char *slash = NULL;
    for (const char *p = inpath; *p; ++p) if (*p == '/' || *p == '\\') slash = p;
    const char *nameStart = slash ? slash + 1 : inpath;
    if (dir)
    {
        size_t n = (size_t)(nameStart - inpath);
        if (n > 255) n = 255;
        memcpy(dir, inpath, n); dir[n] = 0;
    }
    const char *dot = NULL;
    for (const char *p = nameStart; *p; ++p) if (*p == '.') dot = p;
    if (fname)
    {
        size_t n = dot ? (size_t)(dot - nameStart) : strlen(nameStart);
        if (n > 255) n = 255;
        memcpy(fname, nameStart, n); fname[n] = 0;
    }
    if (ext) strcpy(ext, dot ? dot : "");
}
void _makepath(char *path, const char *drive, const char *dir, const char *filename, const char *ext)
{
    char *p = path;
    if (drive) p += sprintf(p, "%s", drive);
    if (dir) p += sprintf(p, "%s", dir);
    if (filename) p += sprintf(p, "%s", filename);
    if (ext && ext[0]) p += sprintf(p, "%s%s", ext[0] == '.' ? "" : ".", ext);
    *p = 0;
}
static std::string normalize_path(const std::string &in)
{
    bool absolute = !in.empty() && in[0] == '/';
    std::vector<std::string> parts;
    size_t i = 0;
    while (i < in.size())
    {
        while (i < in.size() && (in[i] == '/' || in[i] == '\\')) i++;
        size_t j = i;
        while (j < in.size() && in[j] != '/' && in[j] != '\\') j++;
        std::string comp = in.substr(i, j - i);
        if (comp == "..")
        {
            if (!parts.empty() && parts.back() != "..") parts.pop_back();
            else if (!absolute) parts.push_back(comp);
        }
        else if (!comp.empty() && comp != ".")
            parts.push_back(comp);
        i = j;
    }
    std::string out = absolute ? "/" : "";
    for (size_t k = 0; k < parts.size(); ++k)
    {
        if (k) out += "/";
        out += parts[k];
    }
    if (out.empty()) out = ".";
    return out;
}
// _fullpath: provided inline by LinuxSpecific.h:413 (used by all modules).
void adaptFilenameToLinux(char *rAdjustedFilename)
{
    for (char *p = rAdjustedFilename; *p; ++p) if (*p == '\\') *p = '/';
}
void replaceDoublePathFilename(char *szFileName)
{
    std::string in = szFileName ? szFileName : "";
    std::string out;
    bool prevSlash = false;
    for (size_t i = 0; i < in.size();)
    {
        if (in[i] == '\\') in[i] = '/';
        if (in[i] == '/' && prevSlash) { i++; continue; }
        if (in[i] == '/' && in.compare(i, 3, "/./") == 0) { i += 2; continue; }
        out += in[i];
        prevSlash = in[i] == '/';
        i++;
    }
    if (out.size() >= 2 && out.compare(out.size() - 2, 2, "/.") == 0) out.erase(out.size() - 2);
    strcpy(szFileName, out.c_str());
}
const int comparePathNames(const char *cpFirst, const char *cpSecond, const unsigned int len)
{
    return strncasecmp(cpFirst, cpSecond, len);
}
const bool GetFilenameNoCase(const char *file, char *buffer, const bool cCreateNew)
{
    if (!file || !buffer) return false;
    std::string src = file;
    for (size_t i = 0; i < src.size(); ++i) if (src[i] == '\\') src[i] = '/';
    bool absolute = !src.empty() && src[0] == '/';
    std::string current = absolute ? "/" : ".";
    std::string result;
    size_t i = 0;
    bool missing = false;
    while (i < src.size())
    {
        while (i < src.size() && src[i] == '/') i++;
        if (i >= src.size()) break;
        size_t j = src.find('/', i);
        if (j == std::string::npos) j = src.size();
        std::string comp = src.substr(i, j - i);
        i = j;
        if (comp == "." || comp == "..")
        {
            if (!result.empty()) result += "/";
            result += comp;
            if (comp == "..")
            {
                // collapse lexically for resolution of subsequent components
                std::string parent = current == "/" ? "/" : ".";
                std::vector<std::string> parts;
                size_t k = 0;
                std::string cur = current;
                while (k < cur.size())
                {
                    while (k < cur.size() && cur[k] == '/') k++;
                    size_t m = cur.find('/', k);
                    if (m == std::string::npos) m = cur.size();
                    if (m > k) parts.push_back(cur.substr(k, m - k));
                    k = m;
                }
                if (!parts.empty()) parts.pop_back();
                current = "";
                if (current.empty() && absolute) current = "/";
                for (size_t t = 0; t < parts.size(); ++t) { if (!current.empty() && current[current.size() - 1] != '/') current += "/"; current += parts[t]; }
                if (current.empty()) current = absolute ? "/" : ".";
                (void)parent;
            }
            continue;
        }
        std::string foundName;
        bool found = false;
        if (!missing)
        {
            DIR *d = opendir(current.c_str());
            if (d)
            {
                struct dirent *e;
                while ((e = readdir(d)) != NULL)
                {
                    if (strcasecmp(e->d_name, comp.c_str()) == 0) { foundName = e->d_name; found = true; break; }
                }
                closedir(d);
            }
        }
        if (!found)
        {
            if (!cCreateNew) return false;
            missing = true;
            foundName = comp;
        }
        if (!result.empty()) result += "/";
        result += foundName;
        if (current == "/") current = "/" + foundName;
        else if (current == ".") current = foundName;
        else current = current + "/" + foundName;
    }
    if (result.empty()) result = ".";
    if (absolute && (result.empty() || result[0] != '/')) result = "/" + result;
    strcpy(buffer, result.c_str());
    return true;
}

// ---------------------------------------------------------------------------
// _findfirst64 / _findnext64 / _findclose
// ---------------------------------------------------------------------------
__finddata64_t::~__finddata64_t()
{
    if (m_Dir) { closedir(m_Dir); m_Dir = NULL; }
}
void __finddata64_t::CopyFoundData(const char *rMatchedFileName)
{
    memset(name, 0, sizeof(name));
    strncpy(name, rMatchedFileName, sizeof(name) - 1);
    std::string full = m_DirectoryName;
    if (full.empty() || full[full.size() - 1] != '/') full += "/";
    full += rMatchedFileName;
    struct stat st;
    attrib = 0;
    size = 0; time_create = time_access = time_write = 0;
    if (stat(full.c_str(), &st) == 0)
    {
        if (S_ISDIR(st.st_mode)) attrib |= _A_SUBDIR;
        if ((st.st_mode & S_IWUSR) == 0) attrib |= _A_RDONLY;
        attrib |= _A_ARCH;
        size = (__time64_t)st.st_size;
        time_create = (__time64_t)st.st_ctime;
        time_access = (__time64_t)st.st_atime;
        time_write = (__time64_t)st.st_mtime;
    }
}
static bool dos_match(const char *pattern, const char *name)
{
    if (strcmp(pattern, "*.*") == 0) return true;
    // CryPak lowercases search patterns (AdjustFileName) while on-disk
    // names keep their case (GameData.pak), so match case-insensitively
    // like the Win32 FindFirstFile this emulates.
    return fnmatch(pattern, name, FNM_CASEFOLD) == 0;
}
// Resolve a directory path component-by-component, case-insensitively,
// when the exact-case path does not exist (CryPak lowercases paths, the
// Linux filesystem does not). Returns true and the resolved path on success.
static bool resolve_dir_case_insensitive(const std::string &path, std::string &resolved)
{
    bool absolute = !path.empty() && path[0] == '/';
    std::string current = absolute ? "/" : ".";
    size_t i = 0;
    while (i < path.size())
    {
        while (i < path.size() && path[i] == '/') i++;
        if (i >= path.size()) break;
        size_t j = path.find('/', i);
        if (j == std::string::npos) j = path.size();
        std::string comp = path.substr(i, j - i);
        i = j;
        if (comp == "." || comp == "..")
        {
            if (current != "/") current += "/";
            current += comp;
            continue;
        }
        DIR *d = opendir(current.c_str());
        if (!d) return false;
        std::string found;
        struct dirent *e;
        while ((e = readdir(d)) != NULL)
        {
            if (strcasecmp(e->d_name, comp.c_str()) == 0) { found = e->d_name; break; }
        }
        closedir(d);
        if (found.empty()) return false;
        if (current != "/") current += "/";
        current += found;
    }
    resolved = current;
    return true;
}
intptr_t _findfirst64(const char *filespec, __finddata64_t *pFindData)
{
    if (!filespec || !pFindData) return -1;
    std::string spec = filespec;
    for (size_t i = 0; i < spec.size(); ++i) if (spec[i] == '\\') spec[i] = '/';
    std::string dirPart = ".";
    std::string pattern = spec;
    size_t slash = spec.find_last_of('/');
    if (slash != std::string::npos)
    {
        dirPart = spec.substr(0, slash);
        if (dirPart.empty()) dirPart = "/";
        pattern = spec.substr(slash + 1);
    }
    if (pFindData->m_Dir) { closedir(pFindData->m_Dir); pFindData->m_Dir = NULL; }
    pFindData->m_Entries.clear();
    strncpy(pFindData->m_DirectoryName, dirPart.c_str(), sizeof(pFindData->m_DirectoryName) - 1);
    pFindData->m_DirectoryName[sizeof(pFindData->m_DirectoryName) - 1] = 0;
    strncpy(pFindData->m_ToMatch, pattern.c_str(), sizeof(pFindData->m_ToMatch) - 1);
    pFindData->m_ToMatch[sizeof(pFindData->m_ToMatch) - 1] = 0;
    pFindData->m_Dir = opendir(dirPart.c_str());
    if (!pFindData->m_Dir)
    {
        std::string resolved;
        if (resolve_dir_case_insensitive(dirPart, resolved))
        {
            strncpy(pFindData->m_DirectoryName, resolved.c_str(), sizeof(pFindData->m_DirectoryName) - 1);
            pFindData->m_DirectoryName[sizeof(pFindData->m_DirectoryName) - 1] = 0;
            pFindData->m_Dir = opendir(resolved.c_str());
        }
    }
    if (!pFindData->m_Dir) return -1;
    struct dirent *e;
    while ((e = readdir(pFindData->m_Dir)) != NULL)
    {
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0) continue;
        if (dos_match(pattern.c_str(), e->d_name)) pFindData->m_Entries.push_back(e->d_name);
    }
    pFindData->m_LastIndex = -1;
    if (pFindData->m_Entries.empty()) return -1;
    pFindData->m_LastIndex = 0;
    pFindData->CopyFoundData(pFindData->m_Entries[0].c_str());
    return (intptr_t)pFindData;
}
int _findnext64(intptr_t last, __finddata64_t *pFindData)
{
    (void)last;
    if (!pFindData) return -1;
    int next = pFindData->m_LastIndex + 1;
    if (next < 0 || next >= (int)pFindData->m_Entries.size()) return -1;
    pFindData->m_LastIndex = next;
    pFindData->CopyFoundData(pFindData->m_Entries[next].c_str());
    return 0;
}
int _findclose(intptr_t handle)
{
    // m_Dir is private (only _findfirst64/_findnext64 are friends);
    // the directory is closed by ~__finddata64_t or the next _findfirst64.
    (void)handle;
    return 0;
}


// ---------------------------------------------------------------------------
// Window/display/string API surface used by the D3D9 renderer and DXUT.
// HWND values are SDL_Window* casts (DXVK-native convention, verified in
// Phase A); SDL is reached via dlopen so the dedicated server (no SDL
// window, SDL may be absent) degrades to harmless no-ops.
// ---------------------------------------------------------------------------
#include "windows.h"
#include <dlfcn.h>
#include <map>

typedef void *(*PFN_generic)();
static void *sdl_sym(const char *name)
{
    static void *h = NULL;
    if (!h)
    {
        h = dlopen("libSDL2-2.0.so.0", RTLD_LAZY | RTLD_GLOBAL);
        if (!h) h = dlopen("libSDL2.so", RTLD_LAZY | RTLD_GLOBAL);
        if (!h) return NULL;
    }
    return dlsym(h, name);
}

struct SDL_DisplayModeShim { unsigned int format; int w; int h; int refresh_rate; void *driverdata; };
static bool sdl_display_mode(SDL_DisplayModeShim *mode)
{
    typedef int (*PFN_GetDisplayMode)(int, SDL_DisplayModeShim *);
    PFN_GetDisplayMode fn = (PFN_GetDisplayMode)sdl_sym("SDL_GetDisplayMode");
    return fn && fn(0, mode) == 0;
}
static bool sdl_window_size(void *hwnd, int *w, int *h)
{
    typedef void (*PFN_GetWindowSize)(void *, int *, int *);
    PFN_GetWindowSize fn = (PFN_GetWindowSize)sdl_sym("SDL_GetWindowSize");
    if (!fn || !hwnd) return false;
    fn(hwnd, w, h);
    return true;
}
static bool sdl_window_pos(void *hwnd, int *x, int *y)
{
    typedef void (*PFN_GetWindowPosition)(void *, int *, int *);
    PFN_GetWindowPosition fn = (PFN_GetWindowPosition)sdl_sym("SDL_GetWindowPosition");
    if (!fn || !hwnd) return false;
    fn(hwnd, x, y);
    return true;
}

static pthread_mutex_t g_styleMutex = PTHREAD_MUTEX_INITIALIZER;
static std::map<void *, long> g_windowStyles;
long GetWindowLongA(void *hwnd, int nIndex)
{
    (void)nIndex;
    pthread_mutex_lock(&g_styleMutex);
    std::map<void *, long>::iterator it = g_windowStyles.find(hwnd);
    long v = it == g_windowStyles.end() ? 0 : it->second;
    pthread_mutex_unlock(&g_styleMutex);
    return v;
}
long GetWindowLongW(void *hwnd, int nIndex) { return GetWindowLongA(hwnd, nIndex); }
int SetWindowLongA(void *hwnd, int nIndex, long dwNewLong)
{
    (void)nIndex;
    pthread_mutex_lock(&g_styleMutex);
    long prev = g_windowStyles[hwnd];
    g_windowStyles[hwnd] = dwNewLong;
    pthread_mutex_unlock(&g_styleMutex);
    return (int)prev;
}
int SetWindowLongW(void *hwnd, int nIndex, long dwNewLong) { return SetWindowLongA(hwnd, nIndex, dwNewLong); }
long SetWindowLongPtrA(void *hwnd, int nIndex, long dwNewLong) { return SetWindowLongA(hwnd, nIndex, dwNewLong); }
long SetWindowLongPtrW(void *hwnd, int nIndex, long dwNewLong) { return SetWindowLongA(hwnd, nIndex, dwNewLong); }
long GetWindowLongPtrA(void *hwnd, int nIndex) { return GetWindowLongA(hwnd, nIndex); }
long GetWindowLongPtrW(void *hwnd, int nIndex) { return GetWindowLongA(hwnd, nIndex); }

int SetWindowPos(void *hwnd, void *hwndInsertAfter, int x, int y, int cx, int cy, unsigned int uFlags)
{
    if (!hwnd) return FALSE;
    typedef void (*PFN_SetWindowPosition)(void *, int, int);
    typedef void (*PFN_SetWindowSize)(void *, int, int);
    typedef void (*PFN_SetWindowAlwaysOnTop)(void *, int);
    PFN_SetWindowPosition posFn = (PFN_SetWindowPosition)sdl_sym("SDL_SetWindowPosition");
    PFN_SetWindowSize sizeFn = (PFN_SetWindowSize)sdl_sym("SDL_SetWindowSize");
    PFN_SetWindowAlwaysOnTop topFn = (PFN_SetWindowAlwaysOnTop)sdl_sym("SDL_SetWindowAlwaysOnTop");
    if (posFn && !(uFlags & SWP_NOMOVE)) posFn(hwnd, x, y);
    if (sizeFn && !(uFlags & SWP_NOSIZE)) sizeFn(hwnd, cx, cy);
    if (topFn && !(uFlags & SWP_NOZORDER))
    {
        if (hwndInsertAfter == (void *)(uintptr_t)-1) topFn(hwnd, 1);
        else if (hwndInsertAfter == (void *)(uintptr_t)-2) topFn(hwnd, 0);
    }
    return TRUE;
}
int GetSystemMetrics(int nIndex)
{
    SDL_DisplayModeShim mode;
    bool have = sdl_display_mode(&mode);
    switch (nIndex)
    {
    case SM_CXSCREEN: case SM_CXFULLSCREEN: return have ? mode.w : 1920;
    case SM_CYSCREEN: case SM_CYFULLSCREEN: return have ? mode.h : 1080;
    case SM_CXDLGFRAME: case SM_CYDLGFRAME: return 3;
    case SM_CYCAPTION: return 19;
    default: return 0;
    }
}
int GetClientRect(void *hwnd, void *lpRect)
{
    RECT *r = (RECT *)lpRect;
    int w = 0, h = 0;
    sdl_window_size(hwnd, &w, &h);
    r->left = 0; r->top = 0; r->right = w; r->bottom = h;
    return TRUE;
}
int GetWindowRect(void *hwnd, void *lpRect)
{
    RECT *r = (RECT *)lpRect;
    int x = 0, y = 0, w = 0, h = 0;
    sdl_window_pos(hwnd, &x, &y);
    sdl_window_size(hwnd, &w, &h);
    r->left = x; r->top = y; r->right = x + w; r->bottom = y + h;
    return TRUE;
}
int ClientToScreen(void *hwnd, void *lpPoint)
{
    POINT *p = (POINT *)lpPoint;
    int x = 0, y = 0;
    sdl_window_pos(hwnd, &x, &y);
    p->x += x; p->y += y;
    return TRUE;
}
int ShowWindow(void *hwnd, int nCmdShow)
{
    if (!hwnd) return FALSE;
    typedef void (*PFN)(void *);
    const char *name = NULL;
    switch (nCmdShow)
    {
    case 0: name = "SDL_HideWindow"; break;      // SW_HIDE
    case 5: name = "SDL_ShowWindow"; break;      // SW_SHOW
    case 1: name = "SDL_ShowWindow"; break;      // SW_SHOWNORMAL
    case 3: name = "SDL_MaximizeWindow"; break;  // SW_SHOWMAXIMIZED
    case 6: name = "SDL_MinimizeWindow"; break;  // SW_MINIMIZE
    case 9: name = "SDL_RestoreWindow"; break;   // SW_RESTORE
    default: name = "SDL_ShowWindow"; break;
    }
    PFN fn = (PFN)sdl_sym(name);
    if (fn) fn(hwnd);
    if (nCmdShow == 5 || nCmdShow == 1)
    {
        PFN raise = (PFN)sdl_sym("SDL_RaiseWindow");
        if (raise) raise(hwnd);
    }
    return TRUE;
}
int IsWindow(void *hwnd) { return hwnd != NULL ? TRUE : FALSE; }
int PeekMessageA(void *lpMsg, void *hwnd, unsigned int wMsgFilterMin, unsigned int wMsgFilterMax, unsigned int wRemoveMsg)
{
    (void)hwnd; (void)wMsgFilterMin; (void)wMsgFilterMax; (void)wRemoveMsg;
    if (lpMsg) memset(lpMsg, 0, sizeof(MSG));
    return FALSE;
}
int PeekMessageW(void *lpMsg, void *hwnd, unsigned int a, unsigned int b, unsigned int c) { return PeekMessageA(lpMsg, hwnd, a, b, c); }
int TranslateMessage(const void *lpMsg) { (void)lpMsg; return TRUE; }
long DispatchMessageA(const void *lpMsg) { (void)lpMsg; return 0; }
long DispatchMessageW(const void *lpMsg) { (void)lpMsg; return 0; }
void PostQuitMessage(int nExitCode)
{
    (void)nExitCode;
    typedef int (*PFN_PushEvent)(void *);
    PFN_PushEvent fn = (PFN_PushEvent)sdl_sym("SDL_PushEvent");
    if (fn)
    {
        unsigned char ev[64];
        memset(ev, 0, sizeof(ev));
        *(unsigned int *)ev = 0x100; // SDL_QUIT
        fn(ev);
    }
}
void *GetModuleHandleA(const char *lpModuleName)
{
    (void)lpModuleName;
    return (void *)(uintptr_t)1; // sentinel: GetProcAddress special-cases user32 names
}
void *GetModuleHandleW(const void *lpModuleName)
{
    (void)lpModuleName;
    return (void *)(uintptr_t)1;
}
void *LoadLibraryA(const char *lpLibFileName)
{
    if (lpLibFileName && strstr(lpLibFileName, "user32"))
        return (void *)(uintptr_t)1;
    if (lpLibFileName && strstr(lpLibFileName, "d3d9"))
        return dlopen("libdxvk_d3d9.so", RTLD_NOW | RTLD_GLOBAL);
    return lpLibFileName ? dlopen(lpLibFileName, RTLD_NOW | RTLD_GLOBAL) : NULL;
}
void *LoadLibraryW(const void *lpLibFileName)
{
    if (!lpLibFileName) return NULL;
    const wchar_t *w = (const wchar_t *)lpLibFileName;
    char buf[512];
    size_t i = 0;
    for (; w[i] && i < sizeof(buf) - 1; ++i) buf[i] = (char)(w[i] & 0xFF);
    buf[i] = 0;
    return LoadLibraryA(buf);
}
void *MonitorFromWindow(void *hwnd, unsigned long dwFlags)
{
    (void)hwnd; (void)dwFlags;
    return (void *)(uintptr_t)1; // primary monitor sentinel (matches DXUT_PRIMARY_MONITOR convention)
}
void *MonitorFromRect(const void *lprcScreenCoords, unsigned long dwFlags)
{
    (void)lprcScreenCoords; (void)dwFlags;
    return (void *)(uintptr_t)1;
}
void *GetProcAddress(void *hModule, const char *lpProcName)
{
    if (!hModule || !lpProcName) return NULL;
    if (hModule == (void *)(uintptr_t)1)
    {
        if (strcmp(lpProcName, "MonitorFromWindow") == 0) return (void *)&MonitorFromWindow;
        if (strcmp(lpProcName, "MonitorFromRect") == 0) return (void *)&MonitorFromRect;
        if (strcmp(lpProcName, "GetMonitorInfoA") == 0) return (void *)&GetMonitorInfoA;
        if (strcmp(lpProcName, "GetMonitorInfoW") == 0) return (void *)&GetMonitorInfoW;
        return NULL;
    }
    return dlsym(hModule, lpProcName);
}


int EnumDisplayMonitors(HDC hdc, const void *lprcClip, MONITORENUMPROC lpfnEnum, long dwData)
{
    (void)hdc; (void)lprcClip;
    if (!lpfnEnum) return FALSE;
    SDL_DisplayModeShim mode;
    RECT rc;
    rc.left = rc.top = 0;
    if (sdl_display_mode(&mode)) { rc.right = mode.w; rc.bottom = mode.h; }
    else { rc.right = 1920; rc.bottom = 1080; }
    return lpfnEnum((HMONITOR)(uintptr_t)1, NULL, &rc, dwData);
}
int GetMonitorInfoA(HMONITOR hMonitor, MONITORINFO *lpmi)
{
    (void)hMonitor;
    if (!lpmi || lpmi->cbSize < sizeof(MONITORINFO)) return FALSE;
    SDL_DisplayModeShim mode;
    RECT rc;
    rc.left = rc.top = 0;
    if (sdl_display_mode(&mode)) { rc.right = mode.w; rc.bottom = mode.h; }
    else { rc.right = 1920; rc.bottom = 1080; }
    lpmi->rcMonitor = rc;
    lpmi->rcWork = rc;
    lpmi->dwFlags = 1; // MONITORINFOF_PRIMARY
    if (lpmi->cbSize >= sizeof(MONITORINFOEXA))
    {
        MONITORINFOEXA *ex = (MONITORINFOEXA *)lpmi;
        strcpy(ex->szDevice, "\\\\.\\DISPLAY1");
    }
    return TRUE;
}
int GetMonitorInfoW(HMONITOR hMonitor, MONITORINFO *lpmi)
{
    if (!GetMonitorInfoA(hMonitor, lpmi)) return FALSE;
    if (lpmi->cbSize >= sizeof(MONITORINFOEXW))
    {
        MONITORINFOEXW *ex = (MONITORINFOEXW *)lpmi;
        const char *src = "\\\\.\\DISPLAY1";
        for (int i = 0; i < 32; ++i) ex->szDevice[i] = (unsigned short)(unsigned char)src[i];
    }
    return TRUE;
}
int DXUTGetMonitorInfo(HMONITOR hMonitor, MONITORINFO *lpMonitorInfo)
{
    return GetMonitorInfoA(hMonitor, lpMonitorInfo);
}
void DXUTGetDesktopResolution(unsigned int AdapterOrdinal, unsigned int *pWidth, unsigned int *pHeight)
{
    (void)AdapterOrdinal;
    SDL_DisplayModeShim mode;
    if (sdl_display_mode(&mode)) { *pWidth = (unsigned int)mode.w; *pHeight = (unsigned int)mode.h; }
    else { *pWidth = 1920; *pHeight = 1080; }
}
int EnumDisplaySettingsA(const char *lpszDeviceName, unsigned long iModeNum, DEVMODEA *lpDevMode)
{
    (void)lpszDeviceName;
    if (!lpDevMode) return FALSE;
    if (iModeNum != (unsigned long)-1 && iModeNum != 0) return FALSE; // ENUM_CURRENT_SETTINGS or mode 0: primary current mode
    SDL_DisplayModeShim mode;
    memset(lpDevMode, 0, sizeof(DEVMODEA));
    lpDevMode->dmSize = sizeof(DEVMODEA);
    if (sdl_display_mode(&mode))
    {
        lpDevMode->dmPelsWidth = (unsigned long)mode.w;
        lpDevMode->dmPelsHeight = (unsigned long)mode.h;
        lpDevMode->dmDisplayFrequency = (unsigned long)mode.refresh_rate;
    }
    lpDevMode->dmBitsPerPel = 32;
    return TRUE;
}
int EnumDisplaySettingsW(const void *lpszDeviceName, unsigned long iModeNum, DEVMODEW *lpDevMode)
{
    (void)lpszDeviceName;
    if (!lpDevMode) return FALSE;
    if (iModeNum != (unsigned long)-1 && iModeNum != 0) return FALSE;
    SDL_DisplayModeShim mode;
    memset(lpDevMode, 0, sizeof(DEVMODEW));
    lpDevMode->dmSize = sizeof(DEVMODEW);
    if (sdl_display_mode(&mode))
    {
        lpDevMode->dmPelsWidth = (unsigned long)mode.w;
        lpDevMode->dmPelsHeight = (unsigned long)mode.h;
        lpDevMode->dmDisplayFrequency = (unsigned long)mode.refresh_rate;
    }
    lpDevMode->dmBitsPerPel = 32;
    return TRUE;
}
int ChangeDisplaySettingsExA(const char *lpszDeviceName, DEVMODEA *lpDevMode, void *hwnd, unsigned long dwflags, void *lpParam)
{
    (void)lpszDeviceName; (void)dwflags; (void)lpParam;
    typedef int (*PFN_SetWindowFullscreen)(void *, unsigned int);
    PFN_SetWindowFullscreen fn = (PFN_SetWindowFullscreen)sdl_sym("SDL_SetWindowFullscreen");
    if (!fn || !hwnd) return 0; // DISP_CHANGE_SUCCESSFUL
    fn(hwnd, lpDevMode ? 1u /*SDL_WINDOW_FULLSCREEN*/ : 0u);
    return 0;
}
int ChangeDisplaySettingsExW(const void *lpszDeviceName, DEVMODEW *lpDevMode, void *hwnd, unsigned long dwflags, void *lpParam)
{
    return ChangeDisplaySettingsExA(NULL, (DEVMODEA *)lpDevMode, hwnd, dwflags, lpParam);
}
int GetWindowTextLengthA(void *hwnd)
{
    typedef const char *(*PFN_GetWindowTitle)(void *);
    PFN_GetWindowTitle fn = (PFN_GetWindowTitle)sdl_sym("SDL_GetWindowTitle");
    const char *t = (fn && hwnd) ? fn(hwnd) : NULL;
    return t ? (int)strlen(t) : 0;
}
int GetWindowTextLengthW(void *hwnd) { return GetWindowTextLengthA(hwnd); }
int GetWindowTextA(void *hwnd, char *lpString, int nMaxCount)
{
    if (!lpString || nMaxCount <= 0) return 0;
    typedef const char *(*PFN_GetWindowTitle)(void *);
    PFN_GetWindowTitle fn = (PFN_GetWindowTitle)sdl_sym("SDL_GetWindowTitle");
    const char *t = (fn && hwnd) ? fn(hwnd) : "";
    strncpy(lpString, t, (size_t)nMaxCount - 1);
    lpString[nMaxCount - 1] = 0;
    return (int)strlen(lpString);
}
static int utf8_to_utf16(const char *src, int srcLen, unsigned short *dst, int dstLen)
{
    int inBytes = srcLen < 0 ? (int)strlen(src) + 1 : srcLen;
    int out = 0;
    int i = 0;
    while (i < inBytes)
    {
        unsigned char c = (unsigned char)src[i];
        unsigned int cp;
        int adv;
        if (c < 0x80) { cp = c; adv = 1; }
        else if ((c & 0xE0) == 0xC0 && i + 1 < inBytes) { cp = ((c & 0x1F) << 6) | (src[i + 1] & 0x3F); adv = 2; }
        else if ((c & 0xF0) == 0xE0 && i + 2 < inBytes) { cp = ((c & 0x0F) << 12) | ((src[i + 1] & 0x3F) << 6) | (src[i + 2] & 0x3F); adv = 3; }
        else if ((c & 0xF8) == 0xF0 && i + 3 < inBytes) { cp = ((c & 0x07) << 18) | ((src[i + 1] & 0x3F) << 12) | ((src[i + 2] & 0x3F) << 6) | (src[i + 3] & 0x3F); adv = 4; }
        else { cp = c; adv = 1; }
        i += adv;
        if (dst)
        {
            if (cp >= 0x10000)
            {
                if (out + 1 < dstLen) { dst[out++] = (unsigned short)(0xD800 + ((cp - 0x10000) >> 10)); }
                if (out < dstLen) dst[out++] = (unsigned short)(0xDC00 + ((cp - 0x10000) & 0x3FF));
            }
            else if (out < dstLen) dst[out++] = (unsigned short)cp;
        }
        else out += (cp >= 0x10000) ? 2 : 1;
        if (cp == 0) break;
    }
    return out;
}
static int utf16_to_utf8(const unsigned short *src, int srcLen, char *dst, int dstLen)
{
    int inChars = srcLen < 0 ? 0 : srcLen;
    if (srcLen < 0) { while (src[inChars]) inChars++; inChars++; }
    int out = 0;
    int i = 0;
    while (i < inChars)
    {
        unsigned int cp = src[i++];
        if (cp >= 0xD800 && cp <= 0xDBFF && i < inChars)
        {
            unsigned int lo = src[i];
            if (lo >= 0xDC00 && lo <= 0xDFFF) { cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00); i++; }
        }
        char tmp[4];
        int n;
        if (cp < 0x80) { tmp[0] = (char)cp; n = 1; }
        else if (cp < 0x800) { tmp[0] = (char)(0xC0 | (cp >> 6)); tmp[1] = (char)(0x80 | (cp & 0x3F)); n = 2; }
        else if (cp < 0x10000) { tmp[0] = (char)(0xE0 | (cp >> 12)); tmp[1] = (char)(0x80 | ((cp >> 6) & 0x3F)); tmp[2] = (char)(0x80 | (cp & 0x3F)); n = 3; }
        else { tmp[0] = (char)(0xF0 | (cp >> 18)); tmp[1] = (char)(0x80 | ((cp >> 12) & 0x3F)); tmp[2] = (char)(0x80 | ((cp >> 6) & 0x3F)); tmp[3] = (char)(0x80 | (cp & 0x3F)); n = 4; }
        if (dst) { for (int k = 0; k < n && out < dstLen; ++k) dst[out++] = tmp[k]; }
        else out += n;
        if (cp == 0) break;
    }
    return out;
}
int MultiByteToWideChar(unsigned int CodePage, unsigned long dwFlags, const char *lpMultiByteStr, int cbMultiByte, void *lpWideCharStr, int cchWideChar)
{
    (void)CodePage; (void)dwFlags;
    if (!lpMultiByteStr) return 0;
    unsigned short *dst = (unsigned short *)lpWideCharStr;
    int need = utf8_to_utf16(lpMultiByteStr, cbMultiByte, NULL, 0);
    if (!dst || cchWideChar == 0) return need;
    int written = utf8_to_utf16(lpMultiByteStr, cbMultiByte, dst, cchWideChar);
    if (written > cchWideChar) written = cchWideChar;
    if (written < cchWideChar) dst[written] = 0;
    return written;
}
int WideCharToMultiByte(unsigned int CodePage, unsigned long dwFlags, const void *lpWideCharStr, int cchWideChar, char *lpMultiByteStr, int cbMultiByte, const char *lpDefaultChar, void *lpUsedDefaultChar)
{
    (void)CodePage; (void)dwFlags; (void)lpDefaultChar; (void)lpUsedDefaultChar;
    if (!lpWideCharStr) return 0;
    const unsigned short *src = (const unsigned short *)lpWideCharStr;
    int need = utf16_to_utf8(src, cchWideChar, NULL, 0);
    if (!lpMultiByteStr || cbMultiByte == 0) return need;
    int written = utf16_to_utf8(src, cchWideChar, lpMultiByteStr, cbMultiByte);
    if (written > cbMultiByte) written = cbMultiByte;
    if (written < cbMultiByte) lpMultiByteStr[written] = 0;
    return written;
}
int GetWindowTextW(void *hwnd, void *lpString, int nMaxCount)
{
    if (!lpString || nMaxCount <= 0) return 0;
    char buf[1024];
    GetWindowTextA(hwnd, buf, sizeof(buf));
    return MultiByteToWideChar(0, 0, buf, -1, lpString, nMaxCount);
}
#ifndef STRSAFE_E_INSUFFICIENT_BUFFER
#define STRSAFE_E_INSUFFICIENT_BUFFER ((HRESULT)0x8007007AL)
#endif
long StringCchCopyA(char *pszDest, size_t cchDest, const char *pszSrc)
{
    if (!pszDest || cchDest == 0 || !pszSrc) return E_INVALIDARG;
    size_t len = strlen(pszSrc);
    if (len >= cchDest) { strncpy(pszDest, pszSrc, cchDest - 1); pszDest[cchDest - 1] = 0; return STRSAFE_E_INSUFFICIENT_BUFFER; }
    strcpy(pszDest, pszSrc);
    return S_OK;
}
long StringCchCatA(char *pszDest, size_t cchDest, const char *pszSrc)
{
    if (!pszDest || cchDest == 0 || !pszSrc) return E_INVALIDARG;
    size_t cur = strlen(pszDest);
    if (cur >= cchDest) return STRSAFE_E_INSUFFICIENT_BUFFER;
    return StringCchCopyA(pszDest + cur, cchDest - cur, pszSrc);
}
long StringCchPrintfA(char *pszDest, size_t cchDest, const char *pszFormat, ...)
{
    if (!pszDest || cchDest == 0 || !pszFormat) return E_INVALIDARG;
    va_list ap;
    va_start(ap, pszFormat);
    int n = vsnprintf(pszDest, cchDest, pszFormat, ap);
    va_end(ap);
    if (n < 0) { pszDest[0] = 0; return E_FAIL; }
    return (size_t)n >= cchDest ? STRSAFE_E_INSUFFICIENT_BUFFER : S_OK;
}
long StringCchCopyW(void *pszDest, size_t cchDest, const void *pszSrc)
{
    wchar_t *d = (wchar_t *)pszDest;
    const wchar_t *s = (const wchar_t *)pszSrc;
    if (!d || cchDest == 0 || !s) return E_INVALIDARG;
    size_t len = wcslen(s);
    if (len >= cchDest) { wcsncpy(d, s, cchDest - 1); d[cchDest - 1] = 0; return STRSAFE_E_INSUFFICIENT_BUFFER; }
    wcscpy(d, s);
    return S_OK;
}
long StringCchCatW(void *pszDest, size_t cchDest, const void *pszSrc)
{
    wchar_t *d = (wchar_t *)pszDest;
    if (!d || cchDest == 0 || !pszSrc) return E_INVALIDARG;
    size_t cur = wcslen(d);
    if (cur >= cchDest) return STRSAFE_E_INSUFFICIENT_BUFFER;
    return StringCchCopyW(d + cur, cchDest - cur, pszSrc);
}
long StringCchPrintfW(void *pszDest, size_t cchDest, const void *pszFormat, ...)
{
    wchar_t *d = (wchar_t *)pszDest;
    const wchar_t *f = (const wchar_t *)pszFormat;
    if (!d || cchDest == 0 || !f) return E_INVALIDARG;
    va_list ap;
    va_start(ap, pszFormat);
    int n = vswprintf(d, cchDest, f, ap);
    va_end(ap);
    if (n < 0) { d[0] = 0; return E_FAIL; }
    return (size_t)n >= cchDest ? STRSAFE_E_INSUFFICIENT_BUFFER : S_OK;
}

// CryPak.cpp (LINUX) references this launcher-provided base directory:
// AdjustFileName prepends it to every relative path. It must be the
// ABSOLUTE install root (cwd): with "" paths become "/game/..." (missing),
// with "." a second AdjustFileName pass double-prefixes "./game/game/...".
// Absolute paths short-circuit that logic (isAbsolutePath). Initialized
// from getcwd() at library load, before any CryPak use.
static char g_fopenwrapper_basedir_buf[4096] = "";
const char *fopenwrapper_basedir = g_fopenwrapper_basedir_buf;
__attribute__((constructor)) static void init_fopenwrapper_basedir()
{
    if (!getcwd(g_fopenwrapper_basedir_buf, sizeof(g_fopenwrapper_basedir_buf)))
        strcpy(g_fopenwrapper_basedir_buf, ".");
}

unsigned long SetThreadExecutionState(unsigned long esFlags)
{
    (void)esFlags;
    return 0; // previous state (ES_CONTINUOUS unset) - no power management on Linux server/desktop: no-op is correct
}
int IsIconic(void *hwnd)
{
    typedef unsigned int (*PFN_GetWindowFlags)(void *);
    PFN_GetWindowFlags fn = (PFN_GetWindowFlags)sdl_sym("SDL_GetWindowFlags");
    if (!fn || !hwnd) return FALSE;
    return (fn(hwnd) & 0x00000040 /* SDL_WINDOW_MINIMIZED */) ? TRUE : FALSE;
}
int GetWindowPlacement(void *hwnd, WINDOWPLACEMENT *lpwndpl)
{
    if (!lpwndpl) return FALSE;
    lpwndpl->length = sizeof(WINDOWPLACEMENT);
    lpwndpl->flags = 0;
    typedef unsigned int (*PFN_GetWindowFlags)(void *);
    PFN_GetWindowFlags fn = (PFN_GetWindowFlags)sdl_sym("SDL_GetWindowFlags");
    unsigned int fl = fn ? fn(hwnd) : 0;
    lpwndpl->showCmd = (fl & 0x00000040) ? 2 /*SW_MINIMIZE*/ : (fl & 0x00000080 /*SDL_WINDOW_MAXIMIZED*/) ? 3 /*SW_SHOWMAXIMIZED*/ : 1 /*SW_SHOWNORMAL*/;
    lpwndpl->ptMinPosition.x = lpwndpl->ptMinPosition.y = 0;
    lpwndpl->ptMaxPosition.x = lpwndpl->ptMaxPosition.y = 0;
    GetWindowRect(hwnd, &lpwndpl->rcNormalPosition);
    return TRUE;
}
int SetWindowPlacement(void *hwnd, const WINDOWPLACEMENT *lpwndpl)
{
    if (!hwnd || !lpwndpl) return FALSE;
    RECT r = lpwndpl->rcNormalPosition;
    SetWindowPos(hwnd, NULL, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
    if (lpwndpl->flags & WPF_RESTORETOMAXIMIZED)
    {
        typedef void (*PFN)(void *);
        PFN fn = (PFN)sdl_sym("SDL_MaximizeWindow");
        if (fn) fn(hwnd);
    }
    return TRUE;
}
int _wtoi(const void *str) { return (int)wcstol((const wchar_t *)str, NULL, 10); }
int _wcsnicmp(const void *s1, const void *s2, size_t n) { return wcsncasecmp((const wchar_t *)s1, (const wchar_t *)s2, n); }
void *GetDesktopWindow(void) { return (void *)(uintptr_t)1; }
int lstrlenW(const void *lpString) { return lpString ? (int)wcslen((const wchar_t *)lpString) : 0; }
int lstrlenA(const char *lpString) { return lpString ? (int)strlen(lpString) : 0; }
int IsZoomed(void *hwnd)
{
    typedef unsigned int (*PFN_GetWindowFlags)(void *);
    PFN_GetWindowFlags fn = (PFN_GetWindowFlags)sdl_sym("SDL_GetWindowFlags");
    return (fn && hwnd && (fn(hwnd) & 0x00000080 /*SDL_WINDOW_MAXIMIZED*/)) ? TRUE : FALSE;
}
int IsWindowVisible(void *hwnd)
{
    typedef unsigned int (*PFN_GetWindowFlags)(void *);
    PFN_GetWindowFlags fn = (PFN_GetWindowFlags)sdl_sym("SDL_GetWindowFlags");
    if (!fn || !hwnd) return FALSE;
    return (fn(hwnd) & 0x00000008 /*SDL_WINDOW_HIDDEN*/) ? FALSE : TRUE;
}
wchar_t *GetCommandLineW(void)
{
    static wchar_t buf[8192];
    const char *a = GetCommandLineA();
    MultiByteToWideChar(0, 0, a, -1, buf, 8192);
    return buf;
}
wchar_t **CommandLineToArgvW(const wchar_t *lpCmdLine, int *pNumArgs)
{
    const wchar_t *s = (const wchar_t *)lpCmdLine;
    if (!s || !pNumArgs) return NULL;
    // count args (quote-aware)
    int count = 0;
    {
        const wchar_t *p = s;
        bool inq = false;
        bool token = false;
        for (; *p; ++p)
        {
            if (*p == L'"') { inq = !inq; token = true; }
            else if (!inq && (*p == L' ' || *p == L'\t')) { if (token) { count++; token = false; } }
            else token = true;
        }
        if (token) count++;
    }
    wchar_t **argv = (wchar_t **)malloc(sizeof(wchar_t *) * (count + 1));
    if (!argv) return NULL;
    int idx = 0;
    const wchar_t *p = s;
    while (*p && idx < count)
    {
        while (*p == L' ' || *p == L'\t') p++;
        if (!*p) break;
        wchar_t buf[4096];
        int n = 0;
        bool inq = false;
        for (; *p; ++p)
        {
            if (*p == L'"') { inq = !inq; continue; }
            if (!inq && (*p == L' ' || *p == L'\t')) break;
            if (n < 4095) buf[n++] = *p;
        }
        buf[n] = 0;
        argv[idx++] = wcsdup(buf);
    }
    argv[idx] = NULL;
    *pNumArgs = idx;
    return argv;
}
int AdjustWindowRect(void *lpRect, unsigned long dwStyle, int bMenu)
{
    (void)bMenu;
    RECT *r = (RECT *)lpRect;
    if (!r) return FALSE;
    if (dwStyle & WS_POPUP) return TRUE;
    r->left -= 3; r->right += 3;
    r->top -= 22; r->bottom += 3;
    return TRUE;
}

HMONITOR DXUTMonitorFromWindow(HWND hwnd, DWORD dwFlags)
{
    (void)hwnd; (void)dwFlags;
    return (HMONITOR)(uintptr_t)1; // primary monitor (DXUT_PRIMARY_MONITOR sentinel value used by DXUT itself)
}
short CryGetAsyncKeyState(int vKey)
{
    // Win32 virtual-key polling used by renderer/input paths. Map the
    // common mouse buttons and keyboard keys through SDL state queried
    // via dlsym (no-op returning 0 when SDL has no video initialized).
    typedef unsigned int (*PFN_GetMouseState)(int *, int *);
    typedef const unsigned char *(*PFN_GetKeyboardState)(int *);
    if (vKey == 1 || vKey == 2 || vKey == 4) // VK_LBUTTON / VK_RBUTTON / VK_MBUTTON
    {
        PFN_GetMouseState fn = (PFN_GetMouseState)sdl_sym("SDL_GetMouseState");
        if (!fn) return 0;
        unsigned int buttons = fn(NULL, NULL);
        unsigned int bit = vKey == 1 ? 1u : vKey == 2 ? 4u : 2u; // SDL_BUTTON_LEFT/MIDDLE/RIGHT masks 1/2/4 -> L/M/R = 1/4/2 below corrected
        bit = vKey == 1 ? 1u : vKey == 2 ? 4u : 2u;
        return (buttons & bit) ? (short)0x8000 : 0;
    }
    PFN_GetKeyboardState kfn = (PFN_GetKeyboardState)sdl_sym("SDL_GetKeyboardState");
    if (!kfn) return 0;
    const unsigned char *keys = kfn(NULL);
    if (!keys) return 0;
    int scancode = -1;
    switch (vKey)
    {
    case 8: scancode = 42; break;   // VK_BACK -> SDL_SCANCODE_BACKSPACE
    case 9: scancode = 43; break;   // VK_TAB
    case 13: scancode = 40; break;  // VK_RETURN
    case 27: scancode = 41; break;  // VK_ESCAPE
    case 32: scancode = 44; break;  // VK_SPACE
    case 37: scancode = 80; break;  // VK_LEFT
    case 38: scancode = 82; break;  // VK_UP
    case 39: scancode = 79; break;  // VK_RIGHT
    case 40: scancode = 81; break;  // VK_DOWN
    default:
        if (vKey >= 'A' && vKey <= 'Z') scancode = 4 + (vKey - 'A'); // SDL_SCANCODE_A..Z = 4..29
        else if (vKey >= '0' && vKey <= '9') scancode = 30 + (vKey - '0'); // SDL_SCANCODE_1..0 = 30..39 (0 at 39 handled: '0'->39 via formula 30+digit gives 40 for '9'... adjust below)
        break;
    }
    if (vKey >= '0' && vKey <= '9') scancode = (vKey == '0') ? 39 : 30 + (vKey - '1');
    return (scancode >= 0 && keys[scancode]) ? (short)0x8000 : 0;
}
