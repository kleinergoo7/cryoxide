// DXT decompressor for the mingw Windows build: the SDK ships only a
// MSVC-mangled nvDXTlib for x64, so nvDXTdecompress is implemented here
// on top of the in-tree Squish decompressor (already linked into
// CryRenderD3D9). Contract mirrors the NVDXT library: read a full DDS
// stream (magic + header + mip levels) through the read callback and
// produce PF_RGBA mip images in the container.
#include <windows.h>
#ifndef MAKEFOURCC
#define MAKEFOURCC(ch0, ch1, ch2, ch3) ((DWORD)(BYTE)(ch0) | ((DWORD)(BYTE)(ch1) << 8) | ((DWORD)(BYTE)(ch2) << 16) | ((DWORD)(BYTE)(ch3) << 24))
#endif
#include "dxtlib.h"
#include "../Squish/squish.h"
#include <vector>
#include <string.h>

namespace nvDDS {

struct DDSHeader128
{
    DWORD dwSize;
    DWORD dwFlags;
    DWORD dwHeight;
    DWORD dwWidth;
    DWORD dwPitchOrLinearSize;
    DWORD dwDepth;
    DWORD dwMipMapCount;
    DWORD dwReserved1[11];
    DDS_PIXELFORMAT ddpfPixelFormat;
    DWORD dwCaps;
    DWORD dwCaps2;
    DWORD dwCaps3;
    DWORD dwCaps4;
    DWORD dwReserved2;
};

NV_ERROR_CODE nvDXTdecompress(nvImageContainer& imageData, nvPixelFormat pf, int readMIPMapCount, DXTReadCallback fileReadRoutine, void* userData)
{
    if (pf != PF_RGBA)
        return NV_UNKNOWN_CONVERSION;
    if (!fileReadRoutine)
        return NV_INPUT_POINTER_ZERO;

    char magic[4];
    if (fileReadRoutine(magic, 4, userData) != NV_OK)
        return NV_FAIL;
    if (memcmp(magic, "DDS ", 4) != 0)
        return NV_FAIL;

    DDSHeader128 hdr;
    memset(&hdr, 0, sizeof(hdr));
    if (fileReadRoutine(&hdr, sizeof(hdr), userData) != NV_OK)
        return NV_FAIL;

    const DWORD fourcc = hdr.ddpfPixelFormat.dwFourCC;
    int blockSize = 0;
    int flags = 0;
    if (fourcc == MAKEFOURCC('D', 'X', 'T', '1'))
    {
        blockSize = 8;
        flags = squish::kDxt1;
    }
    else if (fourcc == MAKEFOURCC('D', 'X', 'T', '3') || fourcc == MAKEFOURCC('D', 'X', 'T', '2'))
    {
        blockSize = 16;
        flags = squish::kDxt3;
    }
    else if (fourcc == MAKEFOURCC('D', 'X', 'T', '5') || fourcc == MAKEFOURCC('D', 'X', 'T', '4'))
    {
        blockSize = 16;
        flags = squish::kDxt5;
    }
    else
    {
        return NV_UNKNOWN_CONVERSION;
    }

    const size_t width = hdr.dwWidth;
    const size_t height = hdr.dwHeight;
    if (!width || !height)
        return NV_FAIL;
    const int mipCount = readMIPMapCount > 0 ? readMIPMapCount : 1;

    if (imageData.rgbaMIPImage.numMIPMaps() < (size_t)mipCount)
        imageData.rgbaMIPImage.resize(mipCount);

    for (int level = 0; level < mipCount; ++level)
    {
        size_t w = width >> level;
        size_t h = height >> level;
        if (w < 1) w = 1;
        if (h < 1) h = 1;
        const size_t blocksX = (w + 3) / 4;
        const size_t blocksY = (h + 3) / 4;
        const size_t dataSize = blocksX * blocksY * (size_t)blockSize;

        std::vector<unsigned char> blocks(dataSize);
        if (fileReadRoutine(&blocks[0], dataSize, userData) != NV_OK)
            return NV_FAIL;

        RGBAImage& mip = imageData.rgbaMIPImage[level];
        if (mip.width() != w || mip.height() != h)
            mip.realloc(w, h);
        squish::DecompressImage((squish::u8*)mip.pixels(), (int)w, (int)h, &blocks[0], flags);
    }

    imageData.width = width;
    imageData.height = height;
    imageData.nPlanes = 4;
    imageData.bCompressed = true;
    imageData.actualMipMapCount = mipCount;
    return NV_OK;
}

} // namespace nvDDS
