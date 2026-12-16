#define eCryModule eCryM_Physics
#include <CryModuleDefs.h>
#include <platform.h>
#include "CryHeaders.h"
#include <cstdio>
int main(){
    std::printf("Timing=%08X MeshPhysics=%08X MtlName=%08X MAX_SUB=%d\n",
        (unsigned)ChunkType_Timing, (unsigned)ChunkType_MeshPhysicsData,
        (unsigned)ChunkType_MtlName, MAX_SUB_MATERIALS);
    std::printf("sizeof TIMING=%zu MTL_NAME=%zu MESH_PHYSICS=%zu\n",
        sizeof(TIMING_CHUNK_DESC_0918), sizeof(MTL_NAME_CHUNK_DESC_0800),
        sizeof(MESH_PHYSICS_DATA_CHUNK_DESC_0800));
    std::printf("iszero(0.0f)=%d iszero(1e-9f)=%d iszero(1.5f)=%d\n", iszero(0.0f), iszero(1e-9f), iszero(1.5f));
    return 0;
}
