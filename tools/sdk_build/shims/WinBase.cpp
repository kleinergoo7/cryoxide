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
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return false;
    counter->QuadPart = (LONGLONG)ts.tv_sec * 10000000LL + ts.tv_nsec / 100LL;
    return true;
}
bool QueryPerformanceFrequency(LARGE_INTEGER *frequency)
{
    frequency->QuadPart = 10000000LL; // matches QPC units above (100ns)
    return true;
}

static void sleep_ms(unsigned int ms)
{
    struct timespec req, rem;
    req.tv_sec = ms / 1000;
    req.tv_nsec = (long)(ms % 1000) * 1000000L;
    while (nanosleep(&req, &rem) != 0 && errno == EINTR) req = rem;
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
    return fnmatch(pattern, name, 0) == 0;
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

// CryPak.cpp (LINUX) references this launcher-provided base directory.
const char *fopenwrapper_basedir = "";
