//! Deterministic authoritative simulation core.
//!
//! Design rules (see `ARCHITECTURE.md`):
//! - No rendering, audio, UI, or Bevy types in this crate.
//! - Simulation advances only in fixed ticks (`FixedClock`).
//! - All randomness comes from the seeded integer `Rng` (SplitMix64).
//! - State is serializable to a versioned, checksummed byte snapshot and
//!   comparable via `snapshot::diff` for differential testing.
//! - Every state transition of interest is emitted as a telemetry
//!   `Event` so intermediate trajectories (not just final states) can
//!   be compared between runs/reconstructions.

pub mod ai;
pub mod analysis;
pub mod bai;
pub mod cal;
pub mod anim;
pub mod audio;
pub mod camera;
pub mod combat;
pub mod config;
pub mod cpu;
pub mod cgf;
pub mod cvar;
pub mod dds;
pub mod device;
pub mod flow;
pub mod fsb;
pub mod hash;
pub mod heightmap;
pub mod inflate;
pub mod inventory;
pub mod level;
pub mod math;
pub mod mtl;
pub mod ogg;
pub mod pak;
pub mod physics;
pub mod render_state;
pub mod rng;
pub mod scenario;
pub mod sim;
pub mod snapshot;
pub mod swapchain;
pub mod telemetry;
pub mod terrain;
pub mod vehicle;
pub mod wav;

pub use ai::{perceive, AiAgent, AiConfig, AiState, NavGrid};
pub use bai::{
    parse_areas, parse_road_paths, AreasFile, BaiArea, BaiError, RoadPath, RoadPathsFile,
    RoadPoint,
};
pub use anim::{AnimConfig, AnimSample, ProceduralAnim};
pub use cal::{parse_cal, CalFile};
pub use audio::{attenuation, cue_for_event, pan_for, AudioCue, CueKind};
pub use camera::{CameraConfig, CameraFrame, CameraRecorder, CameraRig, CameraStepInput};
pub use combat::{raycast, Pickup, PickupKind, RayHit, RayHitKind};
pub use config::{ConfigError, EngineConfig};
pub use cpu::{detect_cpu_features, CpuFeatures, CpuVendor, CpuidLeaves};
pub use cgf::{
    parse_cgf, caf_track_bone_indices, evaluate_pose, rest_local_matrices, skinned_positions,
    BoneRecord,
    BoneRecordsInfo,
    CafRotationKey, CafTrack, ChrRestBone, CgfChunk, CgfError, CgfFile,
    ChunkDInfo, ChunkDRecord, GlobalRangeInfo, MaterialInfo, MeshGroup, MeshInfo, PhysicsChunkInfo, TimingInfo,
    SkeletonBone, SkinList, SkinWeights, SourceInfo, VertexStream, CHUNK_BONE_NAMES,
    CHUNK_BONE_RECORDS,
    CHUNK_CAF_TRACK, CHUNK_CHR_BONE_NAMES, CHUNK_CHR_BONE_RECORDS, CHUNK_D, CHUNK_GLOBAL_RANGE,
    CHUNK_PHYSICS, CHUNK_SKIN_LIST,
    CHUNK_EXPORTER_INFO, CHUNK_MATERIAL_NAME, CHUNK_MESH, CHUNK_MESH_INFO, CHUNK_OBJECT_NAME,
    CHUNK_SOURCE_INFO, CHUNK_STREAM, STREAM_INDICES, STREAM_NORMALS, STREAM_POSITIONS,
    STREAM_TANGENTS, STREAM_UVS,
};
pub use cvar::{
    check_keys_in_default, flag_names, parse_group_name, parse_group_text, verify_group,
    CVar, CVarError, CVarGroup, CVarRegistry, CVarValue, GroupId, GroupReport, VerifyMode,
};
pub use dds::{
    decode_block, decode_dxt, decode_level, level_byte_offset, level_dimensions, parse_dds,
    DdsError, DdsHeader, DecodedImage,
};
pub use device::{
    device_error_message, fallback_driver_types, plan_device_creation, select_adapter,
    AdapterInfo, DeviceCreationPlan, DeviceError, DeviceSettings, DriverType,
};
pub use physics::{PhysicsBackend, PhysicsConfig, RigidBody, SimplePhysicsBackend};
pub use swapchain::{
    build_backbuffer_desc, build_swapchain_desc, convert_format, convert_payload,
    factory_init_result, normalize_resolution, resolution_unchanged, BackBufferDesc,
    CurrentResolution, DisplaySettings, NormalizedResolution, ResolutionRequest,
    SwapChainDescPlan,
};
pub use heightmap::{
    height_at, parse_after_b_nodes, parse_heightmap_header, parse_heightmap_sections, AfterBNode,
    HeightmapError, HeightmapHeader, HeightmapSections, SectionRecord,
};
pub use inventory::{AbilityKind, InventoryStack, ItemKind};
pub use level::{
    parse_level_data, parse_level_info, parse_mission, EnvironmentElement, LevelDataInfo,
    LevelError, LevelInfo, MissionInfo, MissionRef, SurfaceType, VegetationGroupRef,
};
pub use pak::{PakArchive, PakEntry, PakError};
pub use sim::{
    BallSocketJoint, DistanceJoint, Entity, EntityId, HingeJoint, InputFrame, ItemUseOutcome,
    Simulation, SimError, SpringJoint, Vegetation, VegetationKind, WaterRegion,
};
pub use vehicle::{Vehicle, VehicleConfig, VehicleInput};
pub use snapshot::{Snapshot, SnapshotError};
pub use mtl::{parse_mtl, Material, MtlError, TextureRef};
pub use terrain::Heightfield;
pub use fsb::{
    decode_ima, decode_mp2_frames, decode_pcm16, parse_fsb, FsbError, FsbFile, FsbSample, Mp2Band,
    Mp2Frame,
};
pub use ogg::{parse_ogg, OggError, OggFile, OggPageInfo, VorbisInfo};
pub use wav::{parse_wav, WavData, WavError};
