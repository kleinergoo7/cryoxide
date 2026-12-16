# CryENGINE2 SDK native build (Linux primary, Windows secondary).
#
# This replaces the script-driven build (build_sdk_linux.sh +
# scripts/build_tus.py) with a unified target-based CMake build while
# preserving the exact module/source inventory and compiler flags of
# the working script build. See MODERNIZATION.md for phase status.
#
# Linux:  cmake --preset linux-gcc-release && cmake --build --preset linux-gcc-release
# Windows (MSVC/Clang-CL): cmake --preset windows-msvc-release (see presets)
cmake_minimum_required(VERSION 3.20)
project(cryengine2-sdk CXX C)

option(CRY_ASAN "Build with AddressSanitizer (default ON for shader-parser TUs/exe, as before)" OFF)
option(CRY_CLANG_TIDY "Run clang-tidy if available (Phase 2)" OFF)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS ON)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

find_program(CCACHE_PROGRAM ccache)
if(CCACHE_PROGRAM AND NOT DEFINED CMAKE_CXX_COMPILER_LAUNCHER)
  set(CMAKE_CXX_COMPILER_LAUNCHER ${CCACHE_PROGRAM})
  set(CMAKE_C_COMPILER_LAUNCHER ${CCACHE_PROGRAM})
endif()

# --- Paths (override with -D or environment, same names as the scripts) ---
if(DEFINED ENV{SDK_CODE})
  set(SDK_CODE_DEFAULT $ENV{SDK_CODE})
else()
  set(SDK_CODE_DEFAULT "/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code")
endif()
set(SDK_CODE "${SDK_CODE_DEFAULT}" CACHE PATH "Patched CryENGINE2 SDK Main/Code tree")
set(SDK_SHIM_DIR "${CMAKE_CURRENT_SOURCE_DIR}/shims" CACHE PATH "Linux shim include/source dir")
set(DXVK_BUILD_DIR "$ENV{DXVK_BUILD_DIR}" CACHE PATH "DXVK native build tree (Linux renderer runtime)")
set(VKD3D_BUILD_DIR "$ENV{VKD3D_BUILD_DIR}" CACHE PATH "vkd3d build tree (libvkd3d-shader)")
if(NOT RUFFLE_BRIDGE_A)
  set(RUFFLE_BRIDGE_A "$ENV{RUFFLE_BRIDGE_A}")
endif()
if(NOT RUFFLE_BRIDGE_A)
  set(RUFFLE_BRIDGE_A "${CMAKE_CURRENT_SOURCE_DIR}/ruffle_bridge/target/release/libruffle_bridge.a")
endif()
set(RUFFLE_BRIDGE_A "${RUFFLE_BRIDGE_A}" CACHE FILEPATH "Prebuilt Ruffle bridge static archive" FORCE)

function(E out module)
  set(${out} "${SDK_CODE}/CryEngine/${module}" PARENT_SCOPE)
endfunction()

if(UNIX)
  # Phase 5: SDL3 is the shared window/input backend. Prefer its CMake
  # package config; fall back to pkg-config where the distro ships only
  # the .pc file.
  find_package(SDL3 CONFIG QUIET)
  if(NOT SDL3_FOUND)
    find_package(PkgConfig REQUIRED)
    pkg_check_modules(SDL3 REQUIRED IMPORTED_TARGET sdl3)
    add_library(SDL3::SDL3 ALIAS PkgConfig::SDL3)
  endif()
  find_package(ZLIB REQUIRED)
  find_package(EXPAT REQUIRED)
  find_package(OpenAL REQUIRED) # Phase 7.2: OpenAL Soft backend
  find_package(Freetype REQUIRED)
  find_package(Threads REQUIRED)
endif()

# --- Common compile setup (mirrors build_tus.py FLAGS) ---
add_library(cry_common_config INTERFACE)
if(UNIX)
  target_compile_options(cry_common_config INTERFACE
    -std=gnu++20 -fpermissive -fPIC -O1)
  target_compile_definitions(cry_common_config INTERFACE
    _RELEASE NULL_RENDERER _RENDERER LINUX LINUX64 _CPU_X86 _CPU_SSE)
  set(CRY_BASE_INCLUDES
    ${SDK_SHIM_DIR} ${SDK_CODE}
    ${SDK_CODE}/CryEngine/CryCommon
    ${SDK_CODE}/CryEngine/CrySystem
    ${SDK_CODE}/CryEngine/CryPhysics)
elseif(WIN32)
  target_compile_options(cry_common_config INTERFACE
    -std=gnu++20 -fpermissive -O1)
  target_compile_definitions(cry_common_config INTERFACE
    _RELEASE NDEBUG WIN32 _WINDOWS _WIN32_WINNT=0x0601
    _CPU_AMD64 _CPU_SSE EXCLUDE_GPU_PARTICLE_PHYSICS)
  set(CRY_BASE_INCLUDES
    ${CMAKE_CURRENT_SOURCE_DIR}/win_compat ${SDK_CODE}
    ${SDK_CODE}/CryEngine/CryCommon
    ${SDK_CODE}/CryEngine/CrySystem
    ${SDK_CODE}/CryEngine/CryPhysics)
endif()
# NOTE: includes are added per-target (BASE first, then extras) to match
# the script build's -I order exactly; cry_common_config carries only
# compile options/definitions.
if(CRY_ASAN)
  target_compile_options(cry_common_config INTERFACE -fsanitize=address)
  target_link_options(cry_common_config INTERFACE -fsanitize=address)
endif()
if(CMAKE_CXX_COMPILER_ID STREQUAL "Clang")
  # 32-bit-era SDK code casts pointers to uint32 in places; GCC accepts
  # under -fpermissive, Clang errors by default.
  target_compile_options(cry_common_config INTERFACE
    -Wno-int-to-pointer-cast -Wno-pointer-to-int-cast -Wno-tautological-compare
    -Wno-non-pod-varargs) # Phase 1 parity; sites fixed incrementally (Phase 6)
endif()

# --- Root objects: crymem (malloc-backed allocator shim), WinBase (Linux
# Win32 API shim), CryCommon. On the script build these link into
# CrySystem/CrysisClient; crymem goes first in every module link. ---
if(WIN32)
  set(CRYMEM_SRC ${SDK_SHIM_DIR}/crymem_win.cpp)
else()
  set(CRYMEM_SRC ${SDK_SHIM_DIR}/crymem.cpp)
endif()
add_library(cry_root OBJECT
  ${CRYMEM_SRC}
  ${SDK_CODE}/CryEngine/CryCommon/CryCommon.cpp)
if(UNIX)
  target_sources(cry_root PRIVATE ${SDK_SHIM_DIR}/WinBase.cpp)
endif()
target_link_libraries(cry_root PRIVATE cry_common_config)
target_include_directories(cry_root PRIVATE ${CRY_BASE_INCLUDES})
if(UNIX)
  file(WRITE "${CMAKE_BINARY_DIR}/force/cry_root.h" "#include \"winbase.h\"\n")
  target_compile_options(cry_root PRIVATE -include ${CMAKE_BINARY_DIR}/force/cry_root.h)
endif()
set_source_files_properties(${SDK_SHIM_DIR}/crymem.cpp ${SDK_SHIM_DIR}/WinBase.cpp
  PROPERTIES COMPILE_DEFINITIONS "")

# --- Module source inventory (ported 1:1 from build_tus.py CONFIGS) ---
# cry_add_module(<target> <src_dir> <exclude1;exclude2...> [FORCE_INCLUDE f] [PRE_INCLUDE p...] [SKIP_SUBDIRS d...] [EXTRA_INCLUDES ...])
function(cry_add_module target src_dir excludes)
  cmake_parse_arguments(ARG "" "FORCE_INCLUDE" "PRE_INCLUDE;SKIP_SUBDIRS;EXTRA_INCLUDES" ${ARGN})
  file(GLOB_RECURSE _srcs CONFIGURE_DEPENDS "${src_dir}/*.cpp")
  set(_filtered "")
  foreach(_f IN LISTS _srcs)
    get_filename_component(_base "${_f}" NAME_WE)
    if(_base STREQUAL "StdAfx" OR _base MATCHES "_PRX$")
      continue()
    endif()
    list(FIND excludes "${_base}" _ex)
    if(NOT _ex EQUAL -1)
      continue()
    endif()
    file(RELATIVE_PATH _rel "${src_dir}" "${_f}")
    set(_skip FALSE)
    foreach(_d IN LISTS ARG_SKIP_SUBDIRS)
      if(_rel MATCHES "^${_d}/")
        set(_skip TRUE)
      endif()
    endforeach()
    if(_skip)
      continue()
    endif()
    list(APPEND _filtered "${_f}")
  endforeach()
  # matrixnm.cpp relies on implicit template instantiations -O1 removes.
  foreach(_f IN LISTS _filtered)
    get_filename_component(_bn "${_f}" NAME)
    if(_bn STREQUAL "matrixnm.cpp")
      set_source_files_properties("${_f}" PROPERTIES COMPILE_OPTIONS "-O0")
    endif()
  endforeach()
  add_library(${target} OBJECT ${_filtered})
  target_link_libraries(${target} PRIVATE cry_common_config)
  target_include_directories(${target} PRIVATE ${CRY_BASE_INCLUDES} ${ARG_EXTRA_INCLUDES})
  # One umbrella force-include header per target (CMake dedupes repeated
  # -include options, which would merge into a single multi-file -include).
  set(_umbrella "${CMAKE_BINARY_DIR}/force/${target}.h")
  file(MAKE_DIRECTORY "${CMAKE_BINARY_DIR}/force")
  set(_ucontent "")
  if(UNIX)
    string(APPEND _ucontent "#include \"winbase.h\"\n")
  elseif(WIN32)
    string(APPEND _ucontent "#include \"${CMAKE_CURRENT_SOURCE_DIR}/win_compat/sal_force.h\"\n")
  endif()
  foreach(_pre IN LISTS ARG_PRE_INCLUDE)
    string(APPEND _ucontent "#include \"${_pre}\"\n")
  endforeach()
  if(ARG_FORCE_INCLUDE)
    string(APPEND _ucontent "#include \"${ARG_FORCE_INCLUDE}\"\n")
  endif()
  if(EXISTS "${_umbrella}")
    file(READ "${_umbrella}" _uexisting)
  endif()
  if(NOT _uexisting STREQUAL _ucontent)
    file(WRITE "${_umbrella}" "${_ucontent}")
  endif()
  target_compile_options(${target} PRIVATE -include ${_umbrella})
endfunction()

E(E_ANIM CryAnimation)
E(E_AI CryAISystem)
E(E_ENTITY CryEntitySystem)
E(E_SOUND CrySoundSystem)
E(E_SCRIPT CryScriptSystem)
E(E_NET CryNetwork)
E(E_SYS CrySystem)
E(E_ACTION CryAction)
E(E_FONT CryFont)
E(E_INPUT CryInput)
E(E_MOVIE CryMovie)
E(E_3D Cry3DEngine)
E(E_PHYS CryPhysics)
E(E_COMMON RenderDll/Common)
E(E_XRNULL RenderDll/XRenderNULL)
E(E_RENDERDLL RenderDll)
E(E_XR9 RenderDll/XRenderD3D9)

cry_add_module(obj_anim ${E_ANIM} "ModelData;CharacterInstanceFull"
  EXTRA_INCLUDES ${E_ANIM})
cry_add_module(obj_ai ${E_AI} ""
  PRE_INCLUDE IEntity.h IRenderer.h EXTRA_INCLUDES ${E_AI} ${E_3D})
cry_add_module(obj_entity ${E_ENTITY} ""
  EXTRA_INCLUDES ${E_ENTITY} ${E_3D} ${E_ANIM} ${E_ACTION} ${E_AI} ${E_NET} ${E_SCRIPT} ${E_SCRIPT}/Lua)
cry_add_module(obj_sound ${E_SOUND} "AtgUtil;AtgAudio;AtgApp;MusicSystem;MusicCVars"
  PRE_INCLUDE ISound.h EXTRA_INCLUDES ${E_SOUND} ${E_SOUND}/FmodEx/inc)
cry_add_module(obj_script ${E_SCRIPT} ""
  FORCE_INCLUDE CryScriptStdAfx.h EXTRA_INCLUDES ${E_SCRIPT} ${E_SCRIPT}/Lua)
cry_add_module(obj_net ${E_NET} ""
  FORCE_INCLUDE CryNetStdAfx.h PRE_INCLUDE gamespy_linux.h
  EXTRA_INCLUDES ${E_NET} ${SDK_CODE}/SDKs ${SDK_CODE}/SDKs/Speex/include)
cry_add_module(obj_sys ${E_SYS} "UniKeyManager;CryMemoryManager2;ProtectionManager"
  EXTRA_INCLUDES ${E_SYS} ${SDK_CODE}/SDKs/Scaleform/Include)
cry_add_module(obj_action ${E_ACTION} ""
  FORCE_INCLUDE CryActionStdAfx.h
  EXTRA_INCLUDES ${E_3D} ${E_ACTION} ${E_ANIM} ${E_AI} ${E_ENTITY} ${E_NET} ${E_SCRIPT}
    ${E_SCRIPT}/Lua ${E_SOUND} ${SDK_CODE}/SDKs/Scaleform/Include)
cry_add_module(obj_font ${E_FONT} ""
  EXTRA_INCLUDES ${E_FONT} ${E_FONT}/FreeType2/include)
cry_add_module(obj_input ${E_INPUT} "LinuxInput"
  EXTRA_INCLUDES ${E_INPUT})
cry_add_module(obj_movie ${E_MOVIE} ""
  EXTRA_INCLUDES ${E_MOVIE})
cry_add_module(obj_3d ${E_3D} ""
  FORCE_INCLUDE Cry3DStdAfx.h
  EXTRA_INCLUDES ${E_3D} ${E_ACTION} ${E_ANIM} ${E_ENTITY} ${E_NET} ${E_SCRIPT} ${E_SCRIPT}/Lua)
cry_add_module(obj_phys ${E_PHYS} ""
  EXTRA_INCLUDES ${E_PHYS})
cry_add_module(obj_game ${SDK_CODE}/Crysis/GameDll "Parachute"
  FORCE_INCLUDE GameStdAfx.h
  EXTRA_INCLUDES ${E_3D} ${E_ACTION} ${E_ANIM} ${E_AISystem} ${E_ENTITY} ${E_NET} ${E_SCRIPT}
    ${E_SCRIPT}/Lua ${E_SOUND} ${E_SOUND}/FmodEx/inc
    ${SDK_CODE}/Crysis/GameDll ${SDK_CODE}/SDKs/Scaleform/Include ${SDK_CODE}/SDKs/DXSDK/Include)

# NOTE: CryMemoryManager.o is excluded from the CrySystem shared link
# (pool allocator is unsafe before CrySystem static init; crymem wins).
set_source_files_properties(${E_SYS}/CryMemoryManager.cpp PROPERTIES HEADER_FILE_ONLY TRUE)

# --- In-tree C libraries (build_clibs.py / build_gsrest.py) as objects ---
# cry_add_cobjects(<prefix> <out_var> <include_dir> <srcs...>)
function(cry_add_cobjects target out_var incdir)
  set(_objs "")
  set(_tgts "")
  foreach(_f IN LISTS ARGN)
    get_filename_component(_bn "${_f}" NAME_WE)
    string(SHA1 _hash "${_f}")
    string(SUBSTRING "${_hash}" 0 8 _hash)
    set(_tgt "${target}_${_bn}_${_hash}")
    add_library(${_tgt} OBJECT "${_f}")
    target_compile_options(${_tgt} PRIVATE -std=gnu99 -fPIC -O1 -D_RELEASE)
    if(UNIX)
      target_compile_definitions(${_tgt} PRIVATE LINUX LINUX64)
    endif()
    target_include_directories(${_tgt} PRIVATE ${SDK_SHIM_DIR} ${incdir})
    list(APPEND _objs $<TARGET_OBJECTS:${_tgt}>)
    list(APPEND _tgts ${_tgt})
  endforeach()
  set(${out_var} "${_objs}" PARENT_SCOPE)
  set(${out_var}_targets "${_tgts}" PARENT_SCOPE)
endfunction()

set(GS ${SDK_CODE}/SDKs/GameSpy)
# Phase 3: Expat is provided by the system/vcpkg package (EXPAT::EXPAT),
# not the bundled 1.95.2 sources under Tools/CryXML/XML/Expat.
cry_add_cobjects(clib md5_objs ${GS} ${GS}/md5c.c)
set(BIGDIGITS_SRC
  ${SDK_CODE}/SDKs/BigDigits/bigd.c ${SDK_CODE}/SDKs/BigDigits/bigdigits.c
  ${SDK_CODE}/SDKs/BigDigits/bigdRand.c ${SDK_CODE}/SDKs/BigDigits/spBigdigits.c
  ${SDK_CODE}/SDKs/BigDigits/spRandom.c)
cry_add_cobjects(clib bigdigits_objs ${SDK_CODE}/SDKs/BigDigits ${BIGDIGITS_SRC})
cry_add_cobjects(clib luaext_objs ${E_SCRIPT}/Lua
  ${E_SCRIPT}/LuaLib/lbitlib.c ${E_SCRIPT}/vectorlib.c)
file(GLOB LUA_SRC ${E_SCRIPT}/Lua/*.c)
cry_add_cobjects(clib lua_objs ${E_SCRIPT}/Lua ${LUA_SRC})
if(UNIX)
  foreach(_t IN LISTS lua_objs_targets)
    target_compile_definitions(${_t} PRIVATE LUA_USE_POSIX)
  endforeach()
endif()
file(GLOB SPEEX_SRC ${SDK_CODE}/SDKs/Speex/libspeex/*.c)
cry_add_cobjects(clib speex_objs ${SDK_CODE}/SDKs/Speex/include ${SPEEX_SRC})
foreach(_t IN LISTS speex_objs_targets)
  target_compile_definitions(${_t} PRIVATE HAVE_CONFIG_H)
  target_include_directories(${_t} PRIVATE ${SDK_SHIM_DIR}/speexcfg ${SDK_SHIM_DIR}/speex)
endforeach()
# Phase 3: FreeType is provided by the system/vcpkg package
# (Freetype::Freetype); the bundled 2.1.10 sources under CryFont/FreeType2
# are retained for reference only.
foreach(_t IN LISTS freetype_objs_targets)
  get_target_property(_srcs ${_t} SOURCES)
  foreach(_s IN LISTS _srcs)
    if(_s MATCHES "ftgzip\\.c$")
      target_compile_definitions(${_t} PRIVATE FT_CONFIG_OPTION_GZIP FT_CONFIG_OPTION_SYSTEM_ZLIB)
    endif()
  endforeach()
endforeach()
file(GLOB GS_COMMON_SRC ${GS}/common/*.c ${GS}/serverbrowsing/*.c ${GS}/natneg/*.c
  ${GS}/qr2/*.c ${GS}/gcdkey/*.c ${GS}/chat/*.c ${GS}/ghttp/*.c
  ${GS}/darray.c ${GS}/hashtable.c ${GS}/nonport.c)
list(REMOVE_ITEM GS_COMMON_SRC ${GS}/common/gsTestMain.c)
cry_add_cobjects(clib gamespy_objs ${GS} ${GS_COMMON_SRC})
foreach(_t IN LISTS gamespy_objs_targets)
  target_include_directories(${_t} PRIVATE ${SDK_CODE}/CryEngine/CryCommon)
  if(UNIX)
    target_compile_definitions(${_t} PRIVATE _LINUX=1)
  endif()
endforeach()
set(GSREST_DIRS gp pt sake sc gt2 pr webservices gstats voice2 pinger)
set(GSREST_SRC "")
foreach(_d IN LISTS GSREST_DIRS)
  file(GLOB_RECURSE _ds ${GS}/${_d}/*.c)
  list(APPEND GSREST_SRC ${_ds})
endforeach()
list(FILTER GSREST_SRC EXCLUDE REGEX "test")
list(FILTER GSREST_SRC EXCLUDE REGEX "Test")
list(FILTER GSREST_SRC EXCLUDE REGEX "stress")
list(FILTER GSREST_SRC EXCLUDE REGEX "bench")
list(FILTER GSREST_SRC EXCLUDE REGEX "gvSpeex\\.c$")
# Platform voice backends + gvMain (no default hardware on Linux; the
# script build fails these too and links CryNetwork without them).
foreach(_bad IN ITEMS gvDirectSound gvOSXAudio gvPS2Eyetoy gvPS2Audio
    gvPS2Headset gvPS2Spu2 gvPSPAudio gvGSM gvLogitechPS2Codecs gvMain)
  list(FILTER GSREST_SRC EXCLUDE REGEX "/${_bad}\\.c$")
endforeach()
cry_add_cobjects(clib gsrest_objs ${GS} ${GSREST_SRC})
if(UNIX)
  foreach(_t IN LISTS gsrest_objs_targets)
    target_compile_definitions(${_t} PRIVATE _LINUX=1)
  endforeach()
endif()

# NULL-renderer modules (dedicated server): RenderDll/Common + XRenderNULL
cry_add_module(obj_nullown ${E_XRNULL} ""
  FORCE_INCLUDE NullRendererStdAfx.h
  EXTRA_INCLUDES ${E_COMMON} ${E_XRNULL} ${E_RENDERDLL})
cry_add_module(obj_null ${E_COMMON} "FFT_SSE"
  FORCE_INCLUDE null_renderer_prelude.h
  EXTRA_INCLUDES ${E_COMMON} ${E_XRNULL} ${E_RENDERDLL}
    ${E_COMMON}/Textures/Image/NVDXT)
add_library(obj_jmemsrc OBJECT ${E_COMMON}/Textures/Image/Jmemsrc.c)
target_include_directories(obj_jmemsrc PRIVATE ${E_COMMON}/Textures/Image/jpeg6)
target_compile_options(obj_jmemsrc PRIVATE -std=gnu99 -fPIC -O1)
target_compile_definitions(obj_jmemsrc PRIVATE _RELEASE LINUX LINUX64)

# Manual special TUs (build_sdk_linux.sh): MusicCVars, gvSpeex, PasswordReminder, Jmemsrc
add_library(obj_musiccvars OBJECT ${E_SOUND}/MusicSystem/MusicCVars.cpp)
target_link_libraries(obj_musiccvars PRIVATE cry_common_config)
file(WRITE "${CMAKE_BINARY_DIR}/force/musiccvars.h"
  "#include \"winbase.h\"\n#include \"CrySysStdAfx.h\"\n#include \"ISystem.h\"\n#include \"IConsole.h\"\n")
target_compile_options(obj_musiccvars PRIVATE
  -include ${CMAKE_BINARY_DIR}/force/musiccvars.h
  -I${SDK_SHIM_DIR} -I${E_SOUND})
target_include_directories(obj_musiccvars PRIVATE ${CRY_BASE_INCLUDES})
add_library(obj_gvspeex OBJECT ${GS}/voice2/gvSpeex.c)
target_compile_options(obj_gvspeex PRIVATE -std=gnu99 -fPIC -O1 -D_RELEASE)
target_compile_definitions(obj_gvspeex PRIVATE LINUX LINUX64)
if(UNIX)
  target_compile_definitions(obj_gvspeex PRIVATE _LINUX=1)
endif()
target_include_directories(obj_gvspeex PRIVATE
  ${SDK_SHIM_DIR} ${SDK_SHIM_DIR}/speexcfg ${SDK_CODE}/SDKs
  ${SDK_CODE}/SDKs/Speex/include ${SDK_CODE}/SDKs/Speex/include/speex
  ${SDK_CODE}/SDKs/Speex/libspeex)
add_library(obj_passwordreminder OBJECT ${GS}/pr/PasswordReminder.cpp)
target_link_libraries(obj_passwordreminder PRIVATE cry_common_config)
file(WRITE "${CMAKE_BINARY_DIR}/force/passwordreminder.h"
  "#include \"winbase.h\"\n#include \"gamespy_linux.h\"\n#include \"CryNetStdAfx.h\"\n")
target_compile_options(obj_passwordreminder PRIVATE
  -include ${CMAKE_BINARY_DIR}/force/passwordreminder.h)
target_include_directories(obj_passwordreminder PRIVATE ${CRY_BASE_INCLUDES} ${GS} ${SDK_CODE}/SDKs ${E_NET} ${SDK_SHIM_DIR}/pr_stdafx)

# --- Shared module libraries (circular deps, as in relink_all.py) ---
set(CRY_MODULES CrySystem CryPhysics CryNetwork CryScriptSystem CryEntitySystem
  CryFont CryInput CryMovie CryAnimation CryAISystem Cry3DEngine CryAction
  CrySoundSystem CryGame)

set(CRY_OBJMAP
  CrySystem=obj_sys CryPhysics=obj_phys CryNetwork=obj_net
  CryScriptSystem=obj_script CryEntitySystem=obj_entity
  CryFont=obj_font CryInput=obj_input CryMovie=obj_movie
  CryAnimation=obj_anim CryAISystem=obj_ai Cry3DEngine=obj_3d
  CryAction=obj_action CrySoundSystem=obj_sound CryGame=obj_game)
foreach(_m IN LISTS CRY_MODULES)
  list(FIND CRY_OBJMAP "${_m}=obj_dummy" _idx)
  string(REGEX REPLACE "^[^=]+=" "" _obj "${_m}=x") # placeholder, replaced below
  foreach(_pair IN LISTS CRY_OBJMAP)
    string(REGEX MATCH "^${_m}=(.*)$" _mm "${_pair}")
    if(CMAKE_MATCH_1)
      set(_obj "${CMAKE_MATCH_1}")
    endif()
  endforeach()
  add_library(${_m} SHARED
    $<TARGET_OBJECTS:cry_root>
    $<TARGET_OBJECTS:${_obj}>)
  set_target_properties(${_m} PROPERTIES OUTPUT_NAME ${_m})
  target_link_libraries(${_m} PRIVATE cry_common_config)
  if(UNIX)
    target_link_options(${_m} PRIVATE
      -Wl,--allow-multiple-definition -Wl,-Bsymbolic -Wl,--no-as-needed)
  endif()
endforeach()

# Per-module extra objects/libs (relink_all.py parity)
target_sources(CrySystem PRIVATE
  ${SDK_SHIM_DIR}/gfx_shim.cpp ${md5_objs})
if(NOT EXISTS "${RUFFLE_BRIDGE_A}")
  message(FATAL_ERROR "Ruffle bridge archive not found: ${RUFFLE_BRIDGE_A} (build it in tools/sdk_build/ruffle_bridge first)")
endif()
target_link_libraries(CrySystem PRIVATE "${RUFFLE_BRIDGE_A}")
target_include_directories(CrySystem PRIVATE ${CRY_BASE_INCLUDES} ${SDK_CODE}/SDKs/Scaleform/Include)
if(UNIX)
  file(WRITE "${CMAKE_BINARY_DIR}/force/crysystem.h" "#include \"winbase.h\"\n")
  target_compile_options(CrySystem PRIVATE -include ${CMAKE_BINARY_DIR}/force/crysystem.h)
  target_link_libraries(CrySystem PRIVATE ZLIB::ZLIB EXPAT::EXPAT Threads::Threads ${CMAKE_DL_LIBS} ncurses)
endif()
target_sources(CryNetwork PRIVATE ${gamespy_objs} ${gsrest_objs} ${bigdigits_objs} ${speex_objs}
  $<TARGET_OBJECTS:obj_gvspeex> $<TARGET_OBJECTS:obj_passwordreminder>)
target_sources(CryScriptSystem PRIVATE ${lua_objs} ${luaext_objs})
if(UNIX)
  target_link_libraries(CryScriptSystem PRIVATE m)
endif()
target_sources(CryFont PRIVATE ${freetype_objs})
if(UNIX)
  target_link_libraries(CryFont PRIVATE ZLIB::ZLIB Freetype::Freetype)
endif()
if(UNIX)
  target_sources(CryInput PRIVATE ${SDK_SHIM_DIR}/linuxinput_stub.cpp)
  target_include_directories(CryInput PRIVATE ${CRY_BASE_INCLUDES} ${E_INPUT})
  file(WRITE "${CMAKE_BINARY_DIR}/force/cryinput_stub.h" "#include \"winbase.h\"\n")
  target_compile_options(CryInput PRIVATE -include ${CMAKE_BINARY_DIR}/force/cryinput_stub.h)
endif()
target_sources(CrySoundSystem PRIVATE $<TARGET_OBJECTS:obj_musiccvars>)
if(UNIX)
  # Phase 7.2: OpenAL Soft device foundation (device enumeration/init).
  target_link_libraries(CrySoundSystem PRIVATE OpenAL::OpenAL)
endif()
# CrySystem itself excludes CryMemoryManager*.o (see note above): the
# obj_sys glob includes CryMemoryManager.cpp; drop it at link time by
# excluding the object via target property (object list filtering).
set_target_properties(obj_sys PROPERTIES
  CXX_VISIBILITY_PRESET default)

# Circular module links: CMake forbids cyclic SHARED target deps, so
# (like relink_all.py) link by name with --no-as-needed; DT_NEEDED is
# recorded for every module and resolved at load time. Build ordering
# is via the OBJECT libraries, which are acyclic. Empty placeholder
# SONAME libs (in placeholder/, searched after the real binary dir)
# let early module links succeed before siblings are built.
set(_placeholders "")
foreach(_m IN LISTS CRY_MODULES)
  list(APPEND _placeholders ${CMAKE_BINARY_DIR}/placeholder/lib${_m}.so)
endforeach()
add_custom_command(
  OUTPUT ${_placeholders}
  COMMAND ${CMAKE_COMMAND} -E make_directory ${CMAKE_BINARY_DIR}/placeholder
  COMMAND ${CMAKE_SOURCE_DIR}/cmake/make_placeholders.sh ${CMAKE_BINARY_DIR}/placeholder ${CRY_MODULES}
  COMMENT "Creating placeholder module libs for circular links"
  VERBATIM)
add_custom_target(cry_placeholders DEPENDS ${_placeholders})
function(cry_link_modules tgt)
  set(_libs "")
  foreach(_o IN LISTS CRY_MODULES)
    if(NOT _o STREQUAL ${tgt})
      list(APPEND _libs "-l${_o}")
    endif()
  endforeach()
  foreach(_o IN LISTS ARGN)
    list(APPEND _libs "-l${_o}")
  endforeach()
  # Placeholder dir first: ld must bind DT_NEEDED to the stable
  # placeholders, never to a sibling lib being (re)linked in parallel.
  target_link_directories(${tgt} PRIVATE ${CMAKE_BINARY_DIR}/placeholder ${CMAKE_BINARY_DIR})
  if(UNIX)
    target_link_options(${tgt} PRIVATE -Wl,--no-as-needed ${_libs})
  else()
    target_link_libraries(${tgt} PRIVATE ${_libs})
  endif()
  add_dependencies(${tgt} cry_placeholders)
endfunction()
foreach(_m IN LISTS CRY_MODULES)
  cry_link_modules(${_m})
endforeach()

# --- Renderer (DXVK native D3D9 on Linux) ---
if(UNIX)
  cry_add_module(obj_common9 ${E_COMMON} "FFT_SSE"
    FORCE_INCLUDE d3d9_prelude.h
    EXTRA_INCLUDES ${SDK_SHIM_DIR}/d3d9shim ${SDK_CODE}/SDKs/DXSDK/Include
      ${E_COMMON} ${E_XRNULL} ${E_RENDERDLL} ${E_3D} ${E_FONT}
      ${E_COMMON}/Textures/Image/NVDXT)
  cry_add_module(obj_xrender9 ${E_XR9} ""
    FORCE_INCLUDE d3d9_prelude.h SKIP_SUBDIRS DXPS OpenGL
    EXTRA_INCLUDES ${SDK_SHIM_DIR}/d3d9shim ${SDK_CODE}/SDKs/DXSDK/Include
      ${E_COMMON} ${E_XR9} ${E_RENDERDLL} ${E_3D} ${E_FONT})
  foreach(_t obj_common9 obj_xrender9)
    target_compile_definitions(${_t} PRIVATE DIRECT3D9 _RENDERER)
    target_compile_options(${_t} PRIVATE -UNULL_RENDERER)
  endforeach()
  # ASAN shader-parser TUs (unconditional in the script build; latent UAF).
  set_source_files_properties(
    ${E_COMMON}/Shaders/ParserBin.cpp
    ${E_COMMON}/Shaders/ShaderFXParseBin.cpp
    ${E_COMMON}/Shaders/ShaderCore.cpp
    ${E_COMMON}/Shaders/ShaderScript.cpp
    ${E_COMMON}/Shaders/Parser.cpp
    PROPERTIES COMPILE_OPTIONS "-O0;-g;-fsanitize=address;-fno-omit-frame-pointer")
  add_library(cryrenderd3d9 SHARED
    $<TARGET_OBJECTS:obj_common9> $<TARGET_OBJECTS:obj_xrender9>
    ${SDK_SHIM_DIR}/d3dx9_compat.cpp ${SDK_SHIM_DIR}/videoplayer_frames.cpp)
  set_target_properties(cryrenderd3d9 PROPERTIES OUTPUT_NAME cryrenderd3d9 PREFIX "")
  target_include_directories(cryrenderd3d9 PRIVATE ${CRY_BASE_INCLUDES}
    ${SDK_SHIM_DIR}/d3d9shim ${SDK_CODE}/SDKs/DXSDK/Include
    ${E_COMMON} ${E_XR9} ${E_RENDERDLL} ${E_3D} ${E_FONT})
  file(WRITE "${CMAKE_BINARY_DIR}/force/renderer_extra.h"
    "#include \"winbase.h\"\n#include \"d3d9_prelude.h\"\n")
  target_compile_options(cryrenderd3d9 PRIVATE -include ${CMAKE_BINARY_DIR}/force/renderer_extra.h)
  target_compile_definitions(cryrenderd3d9 PRIVATE DIRECT3D9 _RENDERER)
  target_compile_options(cryrenderd3d9 PRIVATE -UNULL_RENDERER)
  target_link_libraries(cryrenderd3d9 PRIVATE cry_common_config
    ${CMAKE_DL_LIBS} ZLIB::ZLIB SDL3::SDL3 Threads::Threads)
  target_link_options(cryrenderd3d9 PRIVATE
    -fsanitize=address -Wl,--allow-multiple-definition -Wl,-Bsymbolic -Wl,--no-as-needed)
  if(DXVK_BUILD_DIR)
    target_link_directories(cryrenderd3d9 PRIVATE ${DXVK_BUILD_DIR}/src/d3d9)
    target_link_libraries(cryrenderd3d9 PRIVATE dxvk_d3d9)
    target_link_options(cryrenderd3d9 PRIVATE
      -Wl,-rpath,${DXVK_BUILD_DIR}/src/d3d9)
  endif()
  if(VKD3D_BUILD_DIR)
    target_include_directories(cryrenderd3d9 PRIVATE ${VKD3D_BUILD_DIR}/include)
    target_link_directories(cryrenderd3d9 PRIVATE ${VKD3D_BUILD_DIR}/.libs)
    target_link_libraries(cryrenderd3d9 PRIVATE vkd3d-shader)
    target_link_options(cryrenderd3d9 PRIVATE
      -Wl,-rpath,${VKD3D_BUILD_DIR}/.libs)
  endif()
  cry_link_modules(cryrenderd3d9)
endif()

# --- NULL renderer (dedicated server) ---
add_library(XRenderNULL SHARED
  $<TARGET_OBJECTS:obj_nullown> $<TARGET_OBJECTS:obj_null>
  $<TARGET_OBJECTS:obj_jmemsrc>)
set_target_properties(XRenderNULL PROPERTIES OUTPUT_NAME XRenderNULL)
target_link_libraries(XRenderNULL PRIVATE cry_common_config)
if(UNIX)
  target_link_options(XRenderNULL PRIVATE
    -Wl,--allow-multiple-definition -Wl,-Bsymbolic -Wl,--no-as-needed)
  target_link_libraries(XRenderNULL PRIVATE ZLIB::ZLIB)
endif()
cry_link_modules(XRenderNULL)
if(UNIX)
  add_custom_command(TARGET XRenderNULL POST_BUILD
    COMMAND ln -sf libXRenderNULL.so cryrendernull.so
    COMMAND_EXPAND_LISTS
    WORKING_DIRECTORY ${CMAKE_BINARY_DIR})
endif()

# --- Dedicated server executable (parity with build_sdk_linux.sh) ---
if(UNIX)
  add_executable(CrysisDedicatedServer
    ${SDK_CODE}/Crysis/DedicatedLauncher/Main.cpp
    ${SDK_SHIM_DIR}/dedicated_driver.cpp
    $<TARGET_OBJECTS:cry_root>)
  target_include_directories(CrysisDedicatedServer PRIVATE
    ${CRY_BASE_INCLUDES} ${SDK_CODE}/Crysis/DedicatedLauncher)
  target_link_libraries(CrysisDedicatedServer PRIVATE cry_common_config)
  file(WRITE "${CMAKE_BINARY_DIR}/force/dedicated.h"
    "#include \"winbase.h\"\n#include \"dedicated_shim.h\"\n")
  target_compile_options(CrysisDedicatedServer PRIVATE -include ${CMAKE_BINARY_DIR}/force/dedicated.h)
  target_link_libraries(CrysisDedicatedServer PRIVATE
    -Wl,--allow-multiple-definition ${CMAKE_DL_LIBS} Threads::Threads)
endif()

# --- Client executable (Linux) ---
if(UNIX)
  add_library(clientinput_obj OBJECT ${E_INPUT}/LinuxInput.cpp)
  target_link_libraries(clientinput_obj PRIVATE cry_common_config SDL3::SDL3)
  target_include_directories(clientinput_obj PRIVATE ${CRY_BASE_INCLUDES} ${E_INPUT})
  file(WRITE "${CMAKE_BINARY_DIR}/force/clientinput.h" "#include \"winbase.h\"\n")
  target_compile_options(clientinput_obj PRIVATE -include ${CMAKE_BINARY_DIR}/force/clientinput.h)
  add_library(CryInputClient SHARED
    $<TARGET_OBJECTS:cry_root> $<TARGET_OBJECTS:obj_input> $<TARGET_OBJECTS:clientinput_obj>)
  set_target_properties(CryInputClient PROPERTIES
    OUTPUT_NAME CryInput LIBRARY_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/clientinput)
  target_link_libraries(CryInputClient PRIVATE SDL3::SDL3 ${CMAKE_DL_LIBS})
  target_link_options(CryInputClient PRIVATE
    -Wl,--allow-multiple-definition -Wl,-Bsymbolic -Wl,--no-as-needed)
  cry_link_modules(CryInputClient CryInput)

  add_executable(CrysisClient
    ${SDK_SHIM_DIR}/client_main.cpp ${SDK_SHIM_DIR}/client_driver.cpp
    $<TARGET_OBJECTS:cry_root>)
  target_include_directories(CrysisClient PRIVATE ${CRY_BASE_INCLUDES} ${SDK_CODE}/Crysis/DedicatedLauncher)
  target_link_libraries(CrysisClient PRIVATE cry_common_config SDL3::SDL3 ${CMAKE_DL_LIBS}
    -Wl,--allow-multiple-definition -Wl,--export-dynamic)
  file(WRITE "${CMAKE_BINARY_DIR}/force/crysisclient.h" "#include \"winbase.h\"\n")
  target_compile_options(CrysisClient PRIVATE -include ${CMAKE_BINARY_DIR}/force/crysisclient.h)
  target_compile_options(CrysisClient PRIVATE -fsanitize=address -g)
  target_link_options(CrysisClient PRIVATE -fsanitize=address)
endif()

message(STATUS "CryENGINE2 SDK build configured (SDK_CODE=${SDK_CODE})")
