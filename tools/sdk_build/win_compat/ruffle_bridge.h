#pragma once
// C ABI of the Ruffle bridge (tools/sdk_build/ruffle_bridge).
// Layouts must match the Rust #[repr(C)] types exactly.
#include <stdint.h>
#include <stddef.h>

struct RfValue
{
    uint32_t kind; // 0 undefined, 1 null, 2 bool, 3 number, 4 string (bridge-owned temp)
    double num;
    uint8_t boolean;
    const char* str;
};

struct RfVertex
{
    float x, y, u, v;
    uint8_t r, g, b, a;
};

struct RfDraw
{
    uint32_t kind; // 0 draw, 1 mask_begin, 2 mask_end, 3 mask_disable
    float matrix[6]; // a b c d tx ty (tx/ty stage px)
    float mult[4];
    float add[4];
    float alpha;
    uint32_t blend; // GFx BlendType value; 0xFFFF = mask-submission shape draw
    uint32_t texture_id; // 0 = vertex color, >0 = bitmap id
    uint32_t vertex_offset;
    uint32_t vertex_count;
    uint32_t index_offset;
    uint32_t index_count;
    float tex_matrix[6]; // bitmap matrix (uv = TM * pos_px), row-major
};

#define RF_OP_DRAW 0u
#define RF_OP_MASK_BEGIN 1u
#define RF_OP_MASK_END 2u
#define RF_OP_MASK_DISABLE 3u

typedef void (*RfFsCb)(void* userdata, const char* command, const char* args);
typedef int (*RfEiCb)(void* userdata, const char* method, const RfValue* args, uint32_t nargs, RfValue* out);
typedef int (*RfFetchCb)(size_t userdata, const char* url, uint8_t** out_ptr, size_t* out_len);
typedef int (*RfLocalizeCb)(size_t userdata, const char* key, uint8_t** out_ptr, size_t* out_len);

extern "C" {
void* ruffle_create(const uint8_t* swf, size_t len, const char* url, uint32_t vp_w, uint32_t vp_h, RfFsCb fs, RfEiCb ei, void* userdata, RfFetchCb fetch_cb, size_t fetch_ud, RfLocalizeCb localize_cb, size_t localize_ud);
int ruffle_decode_jpeg(const uint8_t* data, size_t len, uint8_t** out_ptr, size_t* out_len, uint32_t* out_w, uint32_t* out_h);
void ruffle_free_bytes(uint8_t* ptr, size_t len);
void ruffle_destroy(void* h);
int ruffle_movie_info(const uint8_t* swf, size_t len, float* out_w, float* out_h, float* out_fps, uint32_t* out_version);
int ruffle_tick(void* h, double dt_seconds);
void ruffle_set_viewport(void* h, uint32_t w, uint32_t hgt);
void ruffle_frame_clear(void* h, uint8_t* out_rgba4);
uint32_t ruffle_frame_draw_count(void* h);
const RfDraw* ruffle_frame_draw(void* h, uint32_t idx);
uint32_t ruffle_frame_vertices(void* h, const RfVertex** out_ptr);
uint32_t ruffle_frame_indices(void* h, const uint32_t** out_ptr);
const uint8_t* ruffle_bitmap_pixels(void* h, uint32_t texture_id, uint32_t* out_w, uint32_t* out_h);
int ruffle_invoke(void* h, const char* path, const RfValue* args, uint32_t nargs, RfValue* out);
int ruffle_set_var(void* h, const char* path, const RfValue* value);
int ruffle_get_var(void* h, const char* path, RfValue* out);
int ruffle_is_available(void* h, const char* path);
void ruffle_event(void* h, uint32_t kind, double x, double y, uint32_t code, uint32_t ch, uint32_t modifiers);
void ruffle_set_background(void* h, uint8_t r, uint8_t g, uint8_t b, uint8_t a);
}
