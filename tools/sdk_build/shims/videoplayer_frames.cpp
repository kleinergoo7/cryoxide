// Frame-sequence IVideoPlayer for the Linux SDK client.
//
// Upstream defines EXCLUDE_CRI_SDK on Linux (CRenderer::CreateVideoPlayer-
// Instance returns 0), so the frontend background movie (Localized/Video/
// bg.sfd, MPEG-1 720x488) never plays and the start menu loses its animated
// backdrop. This shim implements the same IVideoPlayer surface the menu code
// uses (Load/Start/Stop/Pause/SetViewport/Render/GetStatus/GetWidth/...), but
// reads pre-decoded frames produced by tools/extract_menu_bg_frames.py:
//
//   <video path> + ".frames/meta.txt"   "fps_num fps_den width height count"
//   <video path> + ".frames/frame%05d.bgra"   raw BGRA, width*height*4 bytes
//
// Frames are uploaded to one D3D9 texture (FontCreateTexture +
// CTexture::GetByID -> LockData) and drawn with IRenderer::Draw2dImage into
// the stored viewport rect. No proprietary middleware is involved: the .sfd
// container holds plain MPEG-1 video, decoded offline by ffmpeg.

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <string>
#include <vector>

#include "DriverD3D.h"
#include "VideoPlayerInstance.h"
#include "ruffle_bridge.h"

class CVideoPlayerFrames : public IVideoPlayer
{
public:
    CVideoPlayerFrames()
        : m_playing(false), m_started(false), m_paused(false),
          m_loop(false), m_perFrameUpdates(false),
          m_width(0), m_height(0), m_fpsNum(30), m_fpsDen(1), m_frameCount(0),
          m_texId(-1), m_cachedFrame(0x7fffffff), m_uploadedFrame(-1),
          m_cacheBase(-1), m_jpeg(false),
          m_vpX(0), m_vpY(0), m_vpW(0), m_vpH(0),
          m_startSeconds(0.0)
    {
    }
    virtual ~CVideoPlayerFrames() {}

    virtual void Release() { delete this; }

    virtual bool Load(const char* pFilePath, unsigned int options, int /*audioCh*/, int /*voiceCh*/, bool /*useSubtitles*/)
    {
        m_path = pFilePath ? pFilePath : "";
        if (getenv("GFX_DEBUG"))
            fprintf(stderr, "[video] Load '%s' options=%u\n", m_path.c_str(), options);
        m_loop = (options & LOOP_PLAYBACK) != 0;
        m_framesDir = m_path + ".frames";
        // A movie without decoded frames is accepted but reports FINISHED so
        // the frontend state machine advances past it (retail behaves the
        // same for missing video files). Render() draws nothing in that case.
        ReadMeta();
        if (getenv("GFX_DEBUG"))
            fprintf(stderr, "[video]   meta %ux%u frames=%u fps=%u/%u (dir '%s')\n", m_width, m_height, m_frameCount, m_fpsNum, m_fpsDen, m_framesDir.c_str());
        // Still open the source through the pak to honour the VFS when present.
        if (gEnv && gEnv->pCryPak)
        {
            FILE* f = gEnv->pCryPak->FOpen(m_path.c_str(), "rb");
            if (f)
            {
                unsigned char hdr[16] = { 0 };
                size_t got = fread(hdr, 1, sizeof(hdr), f);
                gEnv->pCryPak->FClose(f);
                (void)got;
            }
        }
        return true;
    }

    virtual EPlaybackStatus GetStatus() const
    {
        if (!m_frameCount)
            return PBS_FINISHED;
        if (!m_started)
            return m_frameCount ? PBS_PLAYING : PBS_STOPPED; // auto-starts on first Render
        if (!m_loop && CurrentFrame() >= (int)m_frameCount - 1)
            return PBS_FINISHED;
        if (m_paused)
            return PBS_PAUSED;
        return m_playing ? PBS_PLAYING : PBS_STOPPED;
    }
    virtual bool Start()
    {
        if (!m_started)
        {
            m_started = true;
            m_startSeconds = Now();
        }
        m_playing = true;
        m_paused = false;
        return true;
    }
    virtual bool Stop()
    {
        m_playing = false;
        return true;
    }
    virtual bool Pause(bool pause)
    {
        m_paused = pause;
        return true;
    }
    virtual bool SetViewport(int x0, int y0, int width, int height)
    {
        m_vpX = x0;
        m_vpY = y0;
        m_vpW = width;
        m_vpH = height;
        return true;
    }
    virtual bool Render()
    {
        if (!m_started)
            Start(); // CRI starts playback from Render as well
        if (!m_playing || m_paused || !m_frameCount || m_width <= 0 || m_height <= 0)
            return true;
        int idx = CurrentFrame();
        if (idx < 0)
            idx = 0;
        if (!LoadFrame(idx))
            return false;
        if (m_vpW <= 0 || m_vpH <= 0)
        {
            m_vpW = m_width;
            m_vpH = m_height;
        }
        if (idx != m_uploadedFrame)
        {
            if (m_texId < 0)
            {
                m_texId = gcpRendD3D->FontCreateTexture(m_width, m_height, &m_frameData[0]);
                if (m_texId < 0)
                    return false;
            }
            else
            {
                CTexture* pTex = CTexture::GetByID(m_texId);
                if (pTex)
                {
                    int pitch = 0;
                    byte* pDst = pTex->LockData(pitch);
                    if (pDst)
                    {
                        for (int y = 0; y < m_height; ++y)
                            memcpy(pDst + y * pitch, &m_frameData[(size_t)y * m_width * 4], (size_t)m_width * 4);
                        pTex->UnlockData();
                    }
                }
            }
            m_uploadedFrame = idx;
        }
        gcpRendD3D->Draw2dImage((float)m_vpX, (float)m_vpY, (float)m_vpW, (float)m_vpH, m_texId, 0, 0, 1, 1);
        if (getenv("GFX_DEBUG"))
        {
            static int lastIdx = -1;
            if (idx != lastIdx)
            {
                lastIdx = idx;
                fprintf(stderr, "[video]   draw frame %d vp=%d,%d %dx%d\n", idx, m_vpX, m_vpY, m_vpW, m_vpH);
            }
        }
        return true;
    }
    virtual void GetSubtitle(int, char*, size_t) {}
    virtual void EnablePerFrameUpdate(bool enable) { m_perFrameUpdates = enable; }
    virtual bool IsPerFrameUpdateEnabled() const { return m_perFrameUpdates; }
    virtual int GetWidth() const { return m_width; }
    virtual int GetHeight() const { return m_height; }

private:
    double Now() const
    {
        if (gEnv && gEnv->pTimer)
            return gEnv->pTimer->GetAsyncTime().GetSeconds();
        return 0.0;
    }
    int CurrentFrame() const
    {
        if (!m_frameCount)
            return 0;
        double elapsed = Now() - m_startSeconds;
        if (elapsed < 0.0)
            elapsed = 0.0;
        double fps = (double)m_fpsNum / (double)(m_fpsDen ? m_fpsDen : 1);
        int idx = (int)(elapsed * fps);
        if (m_loop)
            idx %= (int)m_frameCount;
        else if (idx >= (int)m_frameCount)
            idx = (int)m_frameCount - 1;
        return idx;
    }
    bool ReadMeta()
    {
        FILE* f = gEnv && gEnv->pCryPak ? gEnv->pCryPak->FOpen((m_framesDir + "/meta.txt").c_str(), "rb") : 0;
        if (!f)
            return false;
        char line[256] = { 0 };
        if (!fgets(line, sizeof(line), f))
        {
            gEnv->pCryPak->FClose(f);
            return false;
        }
        gEnv->pCryPak->FClose(f);
        unsigned num = 30, den = 1, w = 0, hh = 0, count = 0;
        char fmt[16] = { 0 };
        if (sscanf(line, "%u %u %u %u %u %15s", &num, &den, &w, &hh, &count, fmt) < 5)
            return false;
        m_jpeg = (strcmp(fmt, "jpg") == 0);
        m_fpsNum = num;
        m_fpsDen = den ? den : 1;
        m_width = (int)w;
        m_height = (int)hh;
        m_frameCount = count;
        return m_frameCount > 0;
    }
    bool LoadFrame(int idx)
    {
        if (idx == m_cachedFrame && !m_frameData.empty())
            return true;
        const int kCache = 4;
        if (idx >= m_cacheBase && idx < m_cacheBase + (int)m_cache.size())
        {
            m_frameData = m_cache[idx - m_cacheBase];
            m_cachedFrame = idx;
            return true;
        }
        // Sequential read-ahead: fill the cache from idx onward.
        size_t want = (size_t)m_width * m_height * 4;
        m_cache.clear();
        m_cacheBase = idx;
        for (int i = 0; i < kCache && idx + i < (int)m_frameCount; ++i)
        {
            char name[512];
            snprintf(name, sizeof(name), m_jpeg ? "%s/frame%05d.jpg" : "%s/frame%05d.bgra", m_framesDir.c_str(), idx + i);
            FILE* f = gEnv && gEnv->pCryPak ? gEnv->pCryPak->FOpen(name, "rb") : 0;
            if (!f)
                break;
            std::vector<unsigned char> buf;
            if (m_jpeg)
            {
                unsigned char tmp[65536];
                size_t got = 0, n;
                while ((n = fread(tmp, 1, sizeof(tmp), f)) > 0)
                    buf.insert(buf.end(), tmp, tmp + n);
                (void)got;
            }
            else
            {
                buf.resize(want);
                if (fread(&buf[0], 1, want, f) != want)
                {
                    gEnv->pCryPak->FClose(f);
                    break;
                }
            }
            gEnv->pCryPak->FClose(f);
            if (m_jpeg)
            {
                uint8_t* out = 0;
                size_t outLen = 0;
                uint32_t dw = 0, dh = 0;
                if (!ruffle_decode_jpeg(&buf[0], buf.size(), &out, &outLen, &dw, &dh))
                    break;
                buf.assign(out, out + outLen);
                ruffle_free_bytes(out, outLen);
            }
            if (buf.size() != want)
                break;
            m_cache.push_back(std::vector<unsigned char>());
            m_cache.back().swap(buf);
        }
        if (m_cache.empty())
            return false;
        m_frameData = m_cache[0];
        m_cachedFrame = idx;
        return true;
    }

    std::string m_path;
    std::string m_framesDir;
    bool m_playing, m_started, m_paused, m_loop, m_perFrameUpdates;
    int m_width, m_height;
    unsigned m_fpsNum, m_fpsDen, m_frameCount;
    int m_texId;
    int m_cachedFrame;     // frame currently in m_frameData
    int m_uploadedFrame;   // frame currently uploaded to m_texId
    std::vector<unsigned char> m_frameData;
    // Small read-ahead cache: consecutive frames read sequentially from
    // disk once, so playback never re-reads or seeks per render call.
    std::vector<std::vector<unsigned char> > m_cache;
    int m_cacheBase;
    bool m_jpeg;
    int m_vpX, m_vpY, m_vpW, m_vpH;
    double m_startSeconds;
};

IVideoPlayer* CreateVideoPlayerFramesInstance()
{
    return new CVideoPlayerFrames;
}
