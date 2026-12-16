// Ruffle-backed GFx shim bridge.
//
// Exposes a small C ABI used by the CryENGINE2 Scaleform glue
// (shims/gfx_shim.cpp): create a Ruffle player from SWF bytes, tick and
// render it into a resolved draw list (triangles + texture ids +
// transforms/color transforms/blend/mask ops in stage pixel space),
// call ActionScript by path, get/set variables by path, inject
// mouse/keyboard events, and forward fscommand / ExternalInterface
// callbacks to C++ synchronously on the calling (engine main) thread.
//
// Rendering model: the recording RenderBackend tessellates shapes at
// registration (ruffle_render::tessellator), stores bitmaps as RGBA,
// and at submit_frame resolves the CommandList into a flat op list
// that the C++ side replays through GFx::Renderer (the engine's
// GRendererXRender -> SF_* -> D3D9/DXVK path). Gradient fills are
// baked to per-vertex colors in v1 (banding on large gradients is a
// known fidelity gap; bitmap/solid fills are exact). Filters and
// Stage3D are unsupported (reported as such to the core).

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::sync::{Arc, Mutex};

use ruffle_core::backend::ui::FontDefinition;
use ruffle_core::events::{KeyDescriptor, LogicalKey, MouseButton, NamedKey, PhysicalKey, PlayerEvent};
use ruffle_core::external::{ExternalInterfaceProvider, FsCommandProvider, Value as ExtValue};
use ruffle_core::tag_utils::SwfMovieData;
use ruffle_core::display_object::TDisplayObjectContainer;
use ruffle_core::context::UpdateContext;
use ruffle_core::display_object::TDisplayObject as _;
use ruffle_core::PlayerBuilder;
use ruffle_core::backend::log::LogBackend;

struct BridgeLog;
impl LogBackend for BridgeLog {
    fn avm_trace(&self, message: &str) {
        if std::env::var_os("RUFFLE_DEBUG").is_some() {
            eprintln!("[ruffle-avm] {message}");
        }
    }
    fn avm_warning(&self, message: &str) {
        eprintln!("[ruffle-avm-warn] {message}");
    }
}

fn init_tracing_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let debug = std::env::var_os("RUFFLE_DEBUG").is_some();
        let level = if debug {
            tracing_core::Level::DEBUG
        } else {
            tracing_core::Level::ERROR
        };
        let _ = tracing_subscriber::fmt()
            .with_max_level(level)
            .with_writer(std::io::stderr)
            .with_target(false)
            .try_init();
    });
}
use ruffle_core::backend::navigator::{
    ErrorResponse, NavigationMethod, NavigatorBackend, OwnedFuture, Request, SuccessResponse,
};
use ruffle_core::loader::Error as LoaderError;
use ruffle_core::socket::{ConnectionState, SocketAction, SocketHandle};
use std::borrow::Cow;
use std::time::Duration;
use encoding_rs::Encoding;
use ruffle_render::backend::{
    Context3D, Context3DProfile, RenderBackend, ShapeHandle, ShapeHandleImpl, ViewportDimensions,
};
use ruffle_render::bitmap::{Bitmap, BitmapFormat, BitmapHandle, BitmapHandleImpl, BitmapInfo, PixelRegion};
use ruffle_render::commands::{Command, CommandList, RenderBlendMode};
use ruffle_render::error::Error as RenderError;
use ruffle_render::filters::Filter;
use ruffle_render::pixel_bender::{PixelBenderShader, PixelBenderShaderHandle};
use ruffle_render::pixel_bender_support::PixelBenderShaderArgument;
use ruffle_render::quality::StageQuality;
use ruffle_render::shape_utils::DistilledShape;
use ruffle_render::tessellator::{DrawType, Mesh, ShapeTessellator, Vertex as TessVertex};
use ruffle_render::transform::Transform;
use swf::Color as SwfColor;

// ---------------------------------------------------------------------------
// Shared recording state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default, Debug)]
#[repr(C)]
pub struct RfVertex {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Clone, Default)]
#[derive(Debug)]
struct SubDraw {
    vertices: Vec<RfVertex>,
    indices: Vec<u32>,
    texture_id: u32, // 0 = vertex-color fill, >0 = bitmap id
    tex_matrix: [f32; 6],
}

#[derive(Debug)]
struct ShapeData {
    draws: Vec<SubDraw>,
}

#[derive(Debug)]
struct MyShapeHandle(Arc<ShapeData>);
impl ShapeHandleImpl for MyShapeHandle {}

#[derive(Debug)]
struct MyBitmapHandle;
impl BitmapHandleImpl for MyBitmapHandle {}

struct BitmapData {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

// Resolved op kinds emitted to C++.
pub const RF_OP_DRAW: u32 = 0;
pub const RF_OP_MASK_BEGIN: u32 = 1; // clear stencil, following draws write mask
pub const RF_OP_MASK_END: u32 = 2; // following draws are stencil-tested
pub const RF_OP_MASK_DISABLE: u32 = 3;

#[derive(Clone)]
#[repr(C)]
pub struct RfDraw {
    pub kind: u32,
    pub matrix: [f32; 6], // a b c d tx ty (tx/ty in stage pixels)
    pub mult: [f32; 4],
    pub add: [f32; 4],
    pub alpha: f32,
    pub blend: u32, // swf BlendMode discriminant (mapped in C++)
    pub texture_id: u32,
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub index_offset: u32,
    pub index_count: u32,
    pub tex_matrix: [f32; 6], // bitmap matrix (uv = TM * pos_px), row-major; identity when none
}

impl Default for RfDraw {
    fn default() -> Self {
        RfDraw {
            kind: 0,
            matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            mult: [1.0; 4],
            add: [0.0; 4],
            alpha: 1.0,
            blend: 0,
            texture_id: 0,
            vertex_offset: 0,
            vertex_count: 0,
            index_offset: 0,
            index_count: 0,
            tex_matrix: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        }
    }
}

struct Shared {
    shapes: HashMap<usize, Arc<ShapeData>>,
    bitmaps: HashMap<usize, Arc<Mutex<BitmapData>>>,
    bitmap_ids: HashMap<usize, u32>,
    next_tex_id: u32,
    viewport_w: u32,
    viewport_h: u32,
    frame_vertices: Vec<RfVertex>,
    frame_indices: Vec<u32>,
    frame_draws: Vec<RfDraw>,
    clear: [u8; 4],
}

impl Shared {
    fn new() -> Self {
        Shared {
            shapes: HashMap::new(),
            bitmaps: HashMap::new(),
            bitmap_ids: HashMap::new(),
            next_tex_id: 1,
            viewport_w: 0,
            viewport_h: 0,
            frame_vertices: Vec::new(),
            frame_indices: Vec::new(),
            frame_draws: Vec::new(),
            clear: [0, 0, 0, 0],
        }
    }

    fn bitmap_dims(&self, tex_id: u32) -> Option<(u32, u32)> {
        for (key, data) in &self.bitmaps {
            if self.bitmap_ids.get(key) == Some(&tex_id) {
                let d = data.lock().unwrap();
                return Some((d.w, d.h));
            }
        }
        None
    }

    fn tex_id_for(&mut self, handle: &BitmapHandle) -> u32 {
        let key = Arc::as_ptr(&handle.0) as *const () as usize;
        if let Some(id) = self.bitmap_ids.get(&key) {
            return *id;
        }
        let id = self.next_tex_id;
        self.next_tex_id += 1;
        self.bitmap_ids.insert(key, id);
        id
    }
}

type SharedRef = Arc<Mutex<Shared>>;

// ---------------------------------------------------------------------------
// Bitmap conversion helpers
// ---------------------------------------------------------------------------

/// Decode a companion texture file (DDS BC1/BC2/BC3 or uncompressed
/// 32bpp, as used by Scaleform external textures) to straight-alpha RGBA.
fn decode_image_bytes(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if data.len() < 128 || &data[0..4] != b"DDS " {
        return None;
    }
    let u32le = |off: usize| -> u32 {
        u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
    };
    let height = u32le(12);
    let width = u32le(16);
    let fourcc = &data[84..88];
    let bit_count = u32le(88);
    let masks = [u32le(92), u32le(96), u32le(100), u32le(104)];
    if width == 0 || height == 0 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let mut out = vec![0u8; w * h * 4];
    let mut data_off = 128usize;
    if fourcc == b"DX10" {
        // DX10 header: dxgiFormat at 128; map the common BC formats.
        let dxgi = u32le(128) as u16;
        data_off = 148;
        let kind = match dxgi {
            71 | 72 => b"BC1\x00",
            74 => b"BC2\x00",
            77 => b"BC3\x00",
            _ => return None,
        };
        return decode_bc(kind, data, data_off, w, h, &mut out).map(|_| (width, height, out));
    }
    if fourcc == b"DXT1" || fourcc == b"DXT3" || fourcc == b"DXT5" {
        return decode_bc(fourcc, data, data_off, w, h, &mut out).map(|_| (width, height, out));
    }
    if fourcc == b"\x00\x00\x00\x00" && bit_count == 32 {
        // Uncompressed BGRA/RGBA via channel masks.
        let shift = |mask: u32| -> (u32, u32) {
            if mask == 0 {
                return (0, 0);
            }
            let s = mask.trailing_zeros();
            let bits = mask.count_ones();
            (s, bits)
        };
        let (rs, rb) = shift(masks[0]);
        let (gs, gb) = shift(masks[1]);
        let (bs, bb) = shift(masks[2]);
        let (as_, ab) = shift(masks[3]);
        let chan = |px: u32, shift: u32, bits: u32| -> u8 {
            if bits == 0 {
                255
            } else {
                let v = (px >> shift) & ((1u32 << bits) - 1);
                (v * 255 / ((1u32 << bits) - 1)) as u8
            }
        };
        if data.len() < data_off + w * h * 4 {
            return None;
        }
        for i in 0..w * h {
            let px = u32::from_le_bytes([
                data[data_off + i * 4],
                data[data_off + i * 4 + 1],
                data[data_off + i * 4 + 2],
                data[data_off + i * 4 + 3],
            ]);
            out[i * 4] = chan(px, rs, rb);
            out[i * 4 + 1] = chan(px, gs, gb);
            out[i * 4 + 2] = chan(px, bs, bb);
            out[i * 4 + 3] = chan(px, as_, ab);
        }
        return Some((width, height, out));
    }
    None
}

fn decode_bc(fourcc: &[u8], data: &[u8], off: usize, w: usize, h: usize, out: &mut [u8]) -> Option<()> {
    let rgb565 = |v: u16| -> (u8, u8, u8) {
        let r = ((v >> 11) & 31) as u32;
        let g = ((v >> 5) & 63) as u32;
        let b = (v & 31) as u32;
        ((r * 255 / 31) as u8, (g * 255 / 63) as u8, (b * 255 / 31) as u8)
    };
    let block_bytes = if fourcc == b"DXT1" || fourcc == b"BC1\x00" { 8 } else { 16 };
    let mut pos = off;
    let mut y = 0usize;
    while y < h {
        let mut x = 0usize;
        while x < w {
            if pos + block_bytes > data.len() && !(fourcc == b"DXT1" || fourcc == b"BC1\x00") {
                return None;
            }
            // Alpha block (BC2/BC3); BC2 explicit, BC3 interpolated.
            let mut alphas = [255u8; 16];
            let mut color_off = pos;
            if fourcc == b"DXT3" || fourcc == b"BC2\x00" {
                if pos + 8 > data.len() {
                    return None;
                }
                for i in 0..16 {
                    let byte = data[pos + i / 2];
                    let a = if i % 2 == 0 { byte & 0xF } else { byte >> 4 };
                    alphas[i] = (a * 17) as u8;
                }
                color_off = pos + 8;
            } else if fourcc == b"DXT5" || fourcc == b"BC3\x00" {
                if pos + 8 > data.len() {
                    return None;
                }
                let a0 = data[pos] as i32;
                let a1 = data[pos + 1] as i32;
                let mut table = [0i32; 8];
                table[0] = a0;
                table[1] = a1;
                if a0 > a1 {
                    for i in 1..7 {
                        table[1 + i] = ((7 - i as i32) * a0 + i as i32 * a1) / 7;
                    }
                } else {
                    for i in 1..5 {
                        table[1 + i] = ((5 - i as i32) * a0 + i as i32 * a1) / 5;
                    }
                    table[6] = 0;
                    table[7] = 255;
                }
                let mut bits: u64 = 0;
                for i in 0..6 {
                    bits |= (data[pos + 2 + i] as u64) << (8 * i);
                }
                for i in 0..16 {
                    alphas[i] = table[((bits >> (3 * i)) & 7) as usize] as u8;
                }
                color_off = pos + 8;
            }
            if color_off + 8 > data.len() {
                return None;
            }
            let c0 = u16::from_le_bytes([data[color_off], data[color_off + 1]]);
            let c1 = u16::from_le_bytes([data[color_off + 2], data[color_off + 3]]);
            let (r0, g0, b0) = rgb565(c0);
            let (r1, g1, b1) = rgb565(c1);
            let mut palette = [(0u8, 0u8, 0u8, 255u8); 4];
            palette[0] = (r0, g0, b0, 255);
            palette[1] = (r1, g1, b1, 255);
            if c0 > c1 || !(fourcc == b"DXT1" || fourcc == b"BC1\x00") {
                palette[2] = (
                    ((2 * r0 as u32 + r1 as u32) / 3) as u8,
                    ((2 * g0 as u32 + g1 as u32) / 3) as u8,
                    ((2 * b0 as u32 + b1 as u32) / 3) as u8,
                    255,
                );
                palette[3] = (
                    ((r0 as u32 + 2 * r1 as u32) / 3) as u8,
                    ((g0 as u32 + 2 * g1 as u32) / 3) as u8,
                    ((b0 as u32 + 2 * b1 as u32) / 3) as u8,
                    255,
                );
            } else {
                palette[2] = (
                    ((r0 as u32 + r1 as u32) / 2) as u8,
                    ((g0 as u32 + g1 as u32) / 2) as u8,
                    ((b0 as u32 + b1 as u32) / 2) as u8,
                    255,
                );
                palette[3] = (0, 0, 0, 0);
            }
            let idx_bits = u32::from_le_bytes([
                data[color_off + 4],
                data[color_off + 5],
                data[color_off + 6],
                data[color_off + 7],
            ]);
            for i in 0..16 {
                let px = x + (i % 4);
                let py = y + (i / 4);
                if px >= w || py >= h {
                    continue;
                }
                let sel = ((idx_bits >> (2 * i)) & 3) as usize;
                let (r, g, b, a) = palette[sel];
                let o = (py * w + px) * 4;
                out[o] = r;
                out[o + 1] = g;
                out[o + 2] = b;
                out[o + 3] = if fourcc == b"DXT1" || fourcc == b"BC1\x00" { a } else { alphas[i] };
            }
            pos += block_bytes;
            x += 4;
        }
        y += 4;
    }
    Some(())
}

fn bitmap_to_rgba(bmp: &Bitmap) -> (u32, u32, Vec<u8>) {
    let (w, h) = (bmp.width(), bmp.height());
    let mut out = vec![0u8; (w * h * 4) as usize];
    match bmp.format() {
        BitmapFormat::Rgba => {
            // Premultiplied alpha -> straight alpha for D3D9/GFx textures.
            for i in 0..(w * h) as usize {
                let (r, g, b, a) = (
                    bmp.data()[i * 4] as u32,
                    bmp.data()[i * 4 + 1] as u32,
                    bmp.data()[i * 4 + 2] as u32,
                    bmp.data()[i * 4 + 3] as u32,
                );
                if a == 0 {
                    continue;
                } else if a == 255 {
                    out[i * 4] = r as u8;
                    out[i * 4 + 1] = g as u8;
                    out[i * 4 + 2] = b as u8;
                    out[i * 4 + 3] = 255;
                } else {
                    out[i * 4] = ((r * 255 + a / 2) / a).min(255) as u8;
                    out[i * 4 + 1] = ((g * 255 + a / 2) / a).min(255) as u8;
                    out[i * 4 + 2] = ((b * 255 + a / 2) / a).min(255) as u8;
                    out[i * 4 + 3] = a as u8;
                }
            }
        }
        BitmapFormat::Rgb => {
            for i in 0..(w * h) as usize {
                out[i * 4] = bmp.data()[i * 3];
                out[i * 4 + 1] = bmp.data()[i * 3 + 1];
                out[i * 4 + 2] = bmp.data()[i * 3 + 2];
                out[i * 4 + 3] = 255;
            }
        }
        _ => {
            // YUV/video formats unsupported in v1: opaque black.
            for i in 0..(w * h) as usize {
                out[i * 4 + 3] = 255;
            }
        }
    }
    (w, h, out)
}

// ---------------------------------------------------------------------------
// Recording render backend
// ---------------------------------------------------------------------------

/// BitmapSource wrapper supplying externally-resolved bitmap sizes.
struct SizedBitmapSource<'a> {
    inner: &'a dyn ruffle_render::bitmap::BitmapSource,
    sizes: HashMap<u16, (u32, u32)>,
}

impl ruffle_render::bitmap::BitmapSource for SizedBitmapSource<'_> {
    fn bitmap_size(&self, id: u16) -> Option<ruffle_render::bitmap::BitmapSize> {
        self.sizes
            .get(&id)
            .map(|(w, h)| ruffle_render::bitmap::BitmapSize { width: *w, height: *h })
            .or_else(|| self.inner.bitmap_size(id))
    }
    fn bitmap_handle(
        &self,
        id: u16,
        renderer: &mut dyn ruffle_render::backend::RenderBackend,
    ) -> Option<BitmapHandle> {
        self.inner.bitmap_handle(id, renderer)
    }
}

struct RecordingBackend {
    shared: SharedRef,
    tess: ShapeTessellator,
    fetch_cb: Option<RfFetchCb>,
    fetch_ud: usize,
    localize_cb: Option<RfLocalizeCb>,
    localize_ud: usize,
    ext_cache: HashMap<String, BitmapHandle>,
}

impl RecordingBackend {
    fn tessellate_to_shape_data(
        &mut self,
        mesh: &Mesh,
        source: &dyn ruffle_render::bitmap::BitmapSource,
    ) -> ShapeData {
        let mut data = ShapeData { draws: Vec::new() };
        for draw in &mesh.draws {
            if draw.indices.is_empty() {
                continue;
            }
            let mut tex_matrix: [f32; 6] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
            let (mut verts, mut tex_id): (Vec<RfVertex>, u32) = match &draw.draw_type {
                DrawType::Color => (
                    draw.vertices
                        .iter()
                        .map(|v| RfVertex {
                            x: v.x,
                            y: v.y,
                            u: 0.0,
                            v: 0.0,
                            r: v.color.r,
                            g: v.color.g,
                            b: v.color.b,
                            a: v.color.a,
                        })
                        .collect(),
                    0,
                ),
                DrawType::Gradient { matrix, gradient } => {
                    let grad = &mesh.gradients[*gradient];
                    let inv = invert3x3(matrix);
                    (
                        draw.vertices
                            .iter()
                            .map(|v| {
                                let c = sample_gradient(grad, &inv, v.x, v.y);
                                RfVertex {
                                    x: v.x,
                                    y: v.y,
                                    u: 0.0,
                                    v: 0.0,
                                    r: c[0],
                                    g: c[1],
                                    b: c[2],
                                    a: c[3],
                                }
                            })
                            .collect(),
                        0,
                    )
                }
                DrawType::Bitmap(bmp) => {
                    let tex_id = match source.bitmap_handle(bmp.bitmap_id, self as &mut dyn RenderBackend) {
                        Some(handle) => {
                            let mut sh = self.shared.lock().unwrap();
                            sh.tex_id_for(&handle)
                        }
                        None => 0,
                    };
                    let m = &bmp.matrix;
                    // Shim texgen computes uv = tex_matrix * pos_px / texSize
                    // (engine GRendererXRender divides by texture size), so
                    // fold the texture size into the matrix rows here.
                    let (tw, th) = source
                        .bitmap_size(bmp.bitmap_id)
                        .map(|sz| (sz.width as f32, sz.height as f32))
                        .unwrap_or((1.0, 1.0));
                    tex_matrix = [
                        m[0][0] * tw, m[0][1] * tw, m[0][2] * tw,
                        m[1][0] * th, m[1][1] * th, m[1][2] * th,
                    ];
                    (
                        draw.vertices
                            .iter()
                            .map(|v| {
                                let u = m[0][0] * v.x + m[0][1] * v.y + m[0][2];
                                let vv = m[1][0] * v.x + m[1][1] * v.y + m[1][2];
                                RfVertex {
                                    x: v.x,
                                    y: v.y,
                                    u,
                                    v: vv,
                                    r: v.color.r,
                                    g: v.color.g,
                                    b: v.color.b,
                                    a: v.color.a,
                                }
                            })
                            .collect(),
                        tex_id,
                    )
                }
            };
            // Gradient/bitmap vertex colors from the tessellator are only
            // meaningful for Color draws; keep them (they're WHITE there).
            data.draws.push(SubDraw {
                vertices: std::mem::take(&mut verts),
                indices: draw.indices.clone(),
                texture_id: tex_id,
                tex_matrix,
            });
        }
        data
    }
}

fn invert3x3(m: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    // m is stored as [[a,d,0],[b,e,0],[c,f,1]] (column-major-ish affine).
    // Convert to row-major affine A = [[a,b,c],[d,e,f],[0,0,1]], invert, then
    // return in same storage convention (only used by sample_gradient).
    let a = m[0][0] as f64;
    let b = m[1][0] as f64;
    let c = m[2][0] as f64;
    let d = m[0][1] as f64;
    let e = m[1][1] as f64;
    let f = m[2][1] as f64;
    let det = a * e - b * d;
    if det.abs() < 1e-12 {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    }
    let ia = e / det;
    let ib = -b / det;
    let id = -d / det;
    let ie = a / det;
    let ic = -(ia * c + ib * f);
    let if_ = -(id * c + ie * f);
    [[ia as f32, id as f32, 0.0], [ib as f32, ie as f32, 0.0], [ic as f32, if_ as f32, 1.0]]
}

fn sample_gradient(grad: &ruffle_render::tessellator::Gradient, inv: &[[f32; 3]; 3], x: f32, y: f32) -> [u8; 4] {
    let gx = inv[0][0] * x + inv[0][1] * y + inv[0][2];
    let gy = inv[1][0] * x + inv[1][1] * y + inv[1][2];
    let mut t = match grad.gradient_type {
        ruffle_render::shape_utils::GradientType::Linear => gx,
        ruffle_render::shape_utils::GradientType::Radial | ruffle_render::shape_utils::GradientType::Focal => {
            // Gradient space: circle of radius 1 centered at origin maps
            // radius 0..1 to the outer record edge in SWF radial gradients
            // (matrix carries the 1/2 scale in practice via shape bounds);
            // use length in gradient space, approximating focal=0.
            (gx * gx + gy * gy).sqrt()
        }
    };
    // SWF gradient coordinates: x in [0,1] across the gradient shape.
    t = match grad.repeat_mode {
        swf::GradientSpread::Pad => t.clamp(0.0, 1.0),
        swf::GradientSpread::Repeat => t.fract(),
        swf::GradientSpread::Reflect => {
            let m = t.fract();
            if m < 0.0 { 1.0 + m } else if m > 0.5 { 1.0 - m } else { m }
        }
    };
    let recs = &grad.records;
    if recs.is_empty() {
        return [255, 255, 255, 255];
    }
    let pos = t * 255.0;
    let mut a = recs[0];
    let mut b = recs[recs.len() - 1];
    for w in recs.windows(2) {
        if pos >= w[0].ratio as f32 && pos <= w[1].ratio as f32 {
            a = w[0];
            b = w[1];
            break;
        }
    }
    let span = (b.ratio as f32 - a.ratio as f32).max(1.0);
    let f = ((pos - a.ratio as f32) / span).clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
    [lerp(a.color.r, b.color.r), lerp(a.color.g, b.color.g), lerp(a.color.b, b.color.b), lerp(a.color.a, b.color.a)]
}

impl RenderBackend for RecordingBackend {
    fn viewport_dimensions(&self) -> ViewportDimensions {
        let sh = self.shared.lock().unwrap();
        ViewportDimensions {
            width: sh.viewport_w,
            height: sh.viewport_h,
            scale_factor: 1.0,
        }
    }

    fn set_viewport_dimensions(&mut self, dimensions: ViewportDimensions) {
        let mut sh = self.shared.lock().unwrap();
        sh.viewport_w = dimensions.width;
        sh.viewport_h = dimensions.height;
    }

    fn register_shape(
        &mut self,
        shape: DistilledShape,
        bitmap_source: &dyn ruffle_render::bitmap::BitmapSource,
    ) -> ShapeHandle {
        // Pre-resolve bitmap fills the source cannot size (Scaleform
        // external/imported textures): bitmap_handle triggers the fork's
        // register_external_bitmap hook; record real sizes so the
        // tessellator does not drop those fills.
        let mut ext_sizes: HashMap<u16, (u32, u32)> = HashMap::new();
        if std::env::var_os("RUFFLE_DEBUG").is_some() {
            static SHAPE_LOG: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = SHAPE_LOG.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if shape.paths.iter().any(|p| matches!(p, ruffle_render::shape_utils::DrawPath::Fill { style, .. } if matches!(&**style, swf::FillStyle::Bitmap { .. }))) {
                let desc: Vec<String> = shape.paths.iter().map(|p| match p {
                    ruffle_render::shape_utils::DrawPath::Fill { style, .. } => format!("Fill({:?})", std::mem::discriminant(&**style)),
                    ruffle_render::shape_utils::DrawPath::Stroke { .. } => "Stroke".to_string(),
                }).collect();
                eprintln!("[ruffle] register_shape #{} id={} paths={}", n, shape.id, desc.join(","));
            }
        }
        for path in &shape.paths {
            if let ruffle_render::shape_utils::DrawPath::Fill { style, .. } = path {
                if let swf::FillStyle::Bitmap { id, .. } = &**style {
                    if std::env::var_os("RUFFLE_DEBUG").is_some() {
                        eprintln!("[ruffle] shape fill bitmap id={} size={:?}", id, bitmap_source.bitmap_size(*id).map(|s| (s.width, s.height)));
                    }
                    if bitmap_source.bitmap_size(*id).is_none() {
                        if let Some(handle) = bitmap_source.bitmap_handle(*id, self) {
                            let dims = {
                                let mut sh = self.shared.lock().unwrap();
                                let tex_id = sh.tex_id_for(&handle);
                                sh.bitmap_dims(tex_id)
                            };
                            if let Some((w, h)) = dims {
                                ext_sizes.insert(*id, (w, h));
                            }
                        }
                    }
                }
            }
        }
        let sized;
        let eff_source: &dyn ruffle_render::bitmap::BitmapSource = if ext_sizes.is_empty() {
            bitmap_source
        } else {
            sized = SizedBitmapSource { inner: bitmap_source, sizes: ext_sizes };
            &sized
        };
        let mesh = self.tess.tessellate_shape(shape, eff_source);
        let data = self.tessellate_to_shape_data(&mesh, eff_source);
        let arc = Arc::new(data);
        let mut sh = self.shared.lock().unwrap();
        sh.shapes.insert(Arc::as_ptr(&arc) as usize, arc.clone());
        ShapeHandle(Arc::new(MyShapeHandle(arc)))
    }

    fn render_offscreen(
        &mut self,
        _handle: BitmapHandle,
        _commands: CommandList,
        _quality: StageQuality,
        _bounds: PixelRegion,
    ) -> Option<Box<dyn ruffle_render::bitmap::SyncHandle>> {
        None
    }

    fn submit_frame(
        &mut self,
        clear: SwfColor,
        commands: CommandList,
        _cache_entries: Vec<ruffle_render::backend::BitmapCacheEntry>,
    ) {
        let mut sh = self.shared.lock().unwrap();
        sh.clear = [clear.r, clear.g, clear.b, clear.a];
        sh.frame_vertices.clear();
        sh.frame_indices.clear();
        sh.frame_draws.clear();
        resolve_commands(&mut sh, &commands, MaskState::Normal);
    }

    fn create_empty_texture(
        &mut self,
        width: std::num::NonZeroU32,
        height: std::num::NonZeroU32,
    ) -> Result<BitmapHandle, RenderError> {
        Ok(self.store_bitmap(width.get(), height.get(), vec![0u8; (width.get() * height.get() * 4) as usize]))
    }

    fn register_external_bitmap(&mut self, name: &str) -> Result<Option<BitmapHandle>, RenderError> {
        // Scaleform external textures: companion image files named after
        // the import asset (e.g. Menus_StartMenu_Texture2.dds), resolved
        // through the same host fetch (engine VFS) as SWF imports.
        if let Some(h) = self.ext_cache.get(name) {
            return Ok(Some(h.clone()));
        }
        let candidates = [
            format!("Libs/UI/{name}.dds"),
            format!("{name}.dds"),
            format!("Libs/UI/{name}.png"),
            format!("{name}.png"),
            format!("Libs/UI/{name}.jpg"),
            format!("{name}.jpg"),
            format!("Libs/UI/{name}"),
            name.to_string(),
        ];
        for cand in &candidates {
            if let Some(bytes) = self.fetch_host_bytes(cand) {
                if let Some((w, h, rgba)) = decode_image_bytes(&bytes) {
                    let handle = self.store_bitmap(w, h, rgba);
                    self.ext_cache.insert(name.to_string(), handle.clone());
                    if std::env::var_os("RUFFLE_DEBUG").is_some() {
                        eprintln!("[ruffle] external bitmap '{name}' from '{cand}' {w}x{h}");
                    }
                    return Ok(Some(handle));
                }
            }
        }
        if std::env::var_os("RUFFLE_DEBUG").is_some() {
            eprintln!("[ruffle] external bitmap '{name}' NOT FOUND");
        }
        Ok(None)
    }

    fn localize_label(&mut self, key: &str) -> Option<String> {
        let cb = self.localize_cb?;
        let c_key = CString::new(key).ok()?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len: usize = 0;
        let ok = unsafe { cb(self.localize_ud, c_key.as_ptr(), &mut ptr, &mut len) };
        if ok != 0 && !ptr.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
            unsafe { free(ptr as *mut c_void) };
            Some(String::from_utf8_lossy(&bytes).into_owned())
        } else {
            None
        }
    }

    fn register_bitmap(&mut self, bitmap: Bitmap) -> Result<BitmapHandle, RenderError> {
        if std::env::var_os("RUFFLE_DEBUG").is_some() { eprintln!("[ruffle] register_bitmap {}x{}", bitmap.width(), bitmap.height()); }
        let (w, h, rgba) = bitmap_to_rgba(&bitmap);
        Ok(self.store_bitmap(w, h, rgba))
    }

    fn update_texture(
        &mut self,
        handle: &BitmapHandle,
        bitmap: Bitmap,
        region: PixelRegion,
    ) -> Result<(), RenderError> {
        let (w, h, rgba) = bitmap_to_rgba(&bitmap);
        let mut sh = self.shared.lock().unwrap();
        let key = Arc::as_ptr(&handle.0) as *const () as usize;
        if let Some(existing) = sh.bitmaps.get(&key) {
            let mut data = existing.lock().unwrap();
            if region.x_min == 0 && region.y_min == 0 && w == data.w && h == data.h {
                data.rgba = rgba;
                data.w = w;
                data.h = h;
            } else {
                // Partial update: bitmap data is the full source image;
                // copy the region out of it into the destination.
                let rw = (region.x_max - region.x_min) as usize;
                let rh = (region.y_max - region.y_min) as usize;
                for row in 0..rh {
                    let src = ((region.y_min as usize + row) * w as usize + region.x_min as usize) * 4;
                    let dst = ((region.y_min as usize + row) * data.w as usize + region.x_min as usize) * 4;
                    let len = rw * 4;
                    if src + len <= rgba.len() && dst + len <= data.rgba.len() {
                        data.rgba[dst..dst + len].copy_from_slice(&rgba[src..src + len]);
                    }
                }
            }
        } else {
            sh.bitmaps.insert(key, Arc::new(Mutex::new(BitmapData { w, h, rgba })));
        }
        Ok(())
    }

    fn create_context3d(&mut self, _profile: Context3DProfile) -> Result<Box<dyn Context3D>, RenderError> {
        Err(RenderError::Unimplemented("Stage3D unsupported in GFx bridge".into()))
    }

    fn debug_info(&self) -> std::borrow::Cow<'static, str> {
        "ruffle_bridge recording backend".into()
    }

    fn name(&self) -> &'static str {
        "ruffle_bridge"
    }

    fn set_quality(&mut self, _quality: StageQuality) {}

    fn compile_pixelbender_shader(
        &mut self,
        _shader: PixelBenderShader,
    ) -> Result<PixelBenderShaderHandle, RenderError> {
        Err(RenderError::Unimplemented("PixelBender unsupported in GFx bridge".into()))
    }

    fn run_pixelbender_shader(
        &mut self,
        _handle: PixelBenderShaderHandle,
        _arguments: &[PixelBenderShaderArgument],
        _target: &ruffle_render::backend::PixelBenderTarget,
    ) -> Result<ruffle_render::backend::PixelBenderOutput, RenderError> {
        Err(RenderError::Unimplemented("PixelBender unsupported in GFx bridge".into()))
    }

    fn resolve_sync_handle(
        &mut self,
        _handle: Box<dyn ruffle_render::bitmap::SyncHandle>,
        _with_rgba: ruffle_render::bitmap::RgbaBufRead,
    ) -> Result<(), RenderError> {
        Ok(())
    }
}

impl RecordingBackend {
    fn fetch_host_bytes(&self, url: &str) -> Option<Vec<u8>> {
        match self.fetch_cb {
            Some(cb) => {
                let c_url = CString::new(url).ok()?;
                let mut ptr: *mut u8 = std::ptr::null_mut();
                let mut len: usize = 0;
                let ok = unsafe { cb(self.fetch_ud, c_url.as_ptr(), &mut ptr, &mut len) };
                if ok != 0 && !ptr.is_null() {
                    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
                    unsafe { free(ptr as *mut c_void) };
                    Some(bytes)
                } else {
                    None
                }
            }
            None => std::fs::read(url).ok(),
        }
    }

    fn store_bitmap(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> BitmapHandle {
        let mut sh = self.shared.lock().unwrap();
        let handle = BitmapHandle(Arc::new(MyBitmapHandle));
        let key = Arc::as_ptr(&handle.0) as *const () as usize;
        sh.bitmaps.insert(key, Arc::new(Mutex::new(BitmapData { w, h, rgba })));
        sh.tex_id_for(&handle);
        handle
    }
}

#[derive(Clone, Copy, PartialEq)]
enum MaskState {
    Normal,
    Writing, // inside mask submission: draws go to stencil
    Test,    // mask active: draws stencil-tested (normal replay, state on renderer)
}

fn matrix6(m: &ruffle_render::matrix::Matrix) -> [f32; 6] {
    [m.a, m.b, m.c, m.d, m.tx.to_pixels() as f32, m.ty.to_pixels() as f32]
}

fn blend_id(mode: &RenderBlendMode) -> u32 {
    match mode {
        RenderBlendMode::Builtin(b) => blend_from_swf(*b),
        RenderBlendMode::Shader(_) => 1, // Normal fallback
    }
}

fn blend_from_swf(b: swf::BlendMode) -> u32 {
    // Values mirror GFx::Renderer::BlendType ordering used by the C++ side:
    // 0 none,1 normal,2 layer,3 multiply,4 screen,5 lighten,6 darken,
    // 7 difference,8 add,9 subtract,10 invert,11 alpha,12 erase,13 overlay,14 hardlight.
    match b {
        swf::BlendMode::Normal => 1,
        swf::BlendMode::Layer => 2,
        swf::BlendMode::Multiply => 3,
        swf::BlendMode::Screen => 4,
        swf::BlendMode::Lighten => 5,
        swf::BlendMode::Darken => 6,
        swf::BlendMode::Difference => 7,
        swf::BlendMode::Add => 8,
        swf::BlendMode::Subtract => 9,
        swf::BlendMode::Invert => 10,
        swf::BlendMode::Alpha => 11,
        swf::BlendMode::Erase => 12,
        swf::BlendMode::Overlay => 13,
        swf::BlendMode::HardLight => 14,
        _ => 1,
    }
}

fn resolve_commands(sh: &mut Shared, commands: &CommandList, mut mask_state: MaskState) {
    // Mask-submission state is threaded through nested lists by the caller;
    // simple local tracking mirrors CommandHandler push/activate/pop.
    let mut saved_states: Vec<MaskState> = Vec::new();
    for cmd in &commands.commands {
        match cmd {
            Command::RenderShape { shape, transform } => {
                let my = (shape.0.as_ref() as &dyn std::any::Any).downcast_ref::<MyShapeHandle>();
                if let Some(my) = my {
                    let arc = my.0.clone();
                    emit_shape(sh, &arc, transform, mask_state);
                }
            }
            Command::RenderBitmap { bitmap, transform, region, .. } => {
                let tex_id = sh.tex_id_for(bitmap);
                emit_bitmap_quad(sh, tex_id, transform, *region, mask_state);
            }
            Command::RenderStage3D { .. } => {}
            Command::DrawRect { color, matrix } => {
                emit_unit_quad(sh, *color, matrix, mask_state);
            }
            Command::DrawLine { color, matrix } | Command::DrawLineRect { color, matrix } => {
                emit_unit_quad(sh, *color, matrix, mask_state);
            }
            Command::PushMask => {
                sh.frame_draws.push(RfDraw { kind: RF_OP_MASK_BEGIN, ..Default::default() });
                saved_states.push(mask_state);
                mask_state = MaskState::Writing;
            }
            Command::ActivateMask => {
                sh.frame_draws.push(RfDraw { kind: RF_OP_MASK_END, ..Default::default() });
                mask_state = MaskState::Test;
            }
            Command::DeactivateMask => {
                mask_state = MaskState::Writing;
            }
            Command::PopMask => {
                sh.frame_draws.push(RfDraw { kind: RF_OP_MASK_DISABLE, ..Default::default() });
                mask_state = saved_states.pop().unwrap_or(MaskState::Normal);
            }
            Command::RenderAlphaMask { maskee_commands, mask_commands } => {
                sh.frame_draws.push(RfDraw { kind: RF_OP_MASK_BEGIN, ..Default::default() });
                resolve_commands(sh, mask_commands, MaskState::Writing);
                sh.frame_draws.push(RfDraw { kind: RF_OP_MASK_END, ..Default::default() });
                resolve_commands(sh, maskee_commands, MaskState::Test);
                sh.frame_draws.push(RfDraw { kind: RF_OP_MASK_DISABLE, ..Default::default() });
            }
            Command::Blend(inner, mode) => {
                let saved = mask_state;
                // Blend boundary: replay nested commands with blend applied.
                // Encode by temporarily stamping blend onto draws added below:
                // simplest faithful approach: resolve then patch blend ids.
                let start = sh.frame_draws.len();
                resolve_commands(sh, inner, mask_state);
                let id = blend_id(mode);
                for d in &mut sh.frame_draws[start..] {
                    // Never overwrite the 0xFFFF mask-submission sentinel:
                    // those draws write stencil only and must stay marked.
                    if (d.kind == RF_OP_DRAW || d.kind == RF_OP_MASK_BEGIN) && d.blend != 0xFFFF {
                        d.blend = id;
                    }
                }
                mask_state = saved;
            }
        }
    }
}

fn emit_shape(sh: &mut Shared, shape: &ShapeData, transform: &Transform, mask_state: MaskState) {
    let m = matrix6(&transform.matrix);
    let mult = transform.color_transform.mult_rgba_normalized();
    let add = transform.color_transform.add_rgba_normalized();
    for sub in &shape.draws {
        let voff = sh.frame_vertices.len() as u32;
        let ioff = sh.frame_indices.len() as u32;
        sh.frame_vertices.extend_from_slice(&sub.vertices);
        sh.frame_indices.extend_from_slice(&sub.indices);
        sh.frame_draws.push(RfDraw {
            kind: if mask_state == MaskState::Writing { RF_OP_MASK_BEGIN + 100 } else { RF_OP_DRAW },
            matrix: m,
            mult,
            add,
            alpha: 1.0,
            blend: 0,
            texture_id: sub.texture_id,
            tex_matrix: sub.tex_matrix,
            vertex_offset: voff,
            vertex_count: sub.vertices.len() as u32,
            index_offset: ioff,
            index_count: sub.indices.len() as u32,
        });
        // Mask-submission draws reuse kind DRAW with blend=0xFFFF sentinel
        // translated by the C++ side into stencil-write draws; keep the
        // public kinds clean by rewriting here:
        if mask_state == MaskState::Writing {
            let last = sh.frame_draws.len() - 1;
            sh.frame_draws[last].kind = RF_OP_DRAW;
            sh.frame_draws[last].blend = 0xFFFF;
        }
    }
}

fn emit_bitmap_quad(
    sh: &mut Shared,
    tex_id: u32,
    transform: &Transform,
    region: PixelRegion,
    mask_state: MaskState,
) {
    // Region is in bitmap pixels; transform maps bitmap pixel space to stage.
    let (x0, y0) = (region.x_min as f32, region.y_min as f32);
    let (x1, y1) = (region.x_max as f32, region.y_max as f32);
    let m = matrix6(&transform.matrix);
    let mult = transform.color_transform.mult_rgba_normalized();
    let add = transform.color_transform.add_rgba_normalized();
    let (bw, bh) = sh
        .bitmaps
        .iter()
        .find(|(_, _)| true)
        .map(|_| (0.0f32, 0.0f32))
        .unwrap_or((0.0, 0.0));
    let _ = (bw, bh);
    // UVs normalized by bitmap size when known via texture registry lookup by id.
    let (mut uw, mut uh) = (1.0f32, 1.0f32);
    for (key, data) in &sh.bitmaps {
        if sh.bitmap_ids.get(key) == Some(&tex_id) {
            let d = data.lock().unwrap();
            uw = d.w as f32;
            uh = d.h as f32;
            break;
        }
    }
    if uw == 0.0 { uw = 1.0; }
    if uh == 0.0 { uh = 1.0; }
    let white = [255u8, 255, 255, 255];
    let verts = [
        RfVertex { x: x0, y: y0, u: x0 / uw, v: y0 / uh, r: white[0], g: white[1], b: white[2], a: white[3] },
        RfVertex { x: x1, y: y0, u: x1 / uw, v: y0 / uh, r: white[0], g: white[1], b: white[2], a: white[3] },
        RfVertex { x: x0, y: y1, u: x0 / uw, v: y1 / uh, r: white[0], g: white[1], b: white[2], a: white[3] },
        RfVertex { x: x1, y: y1, u: x1 / uw, v: y1 / uh, r: white[0], g: white[1], b: white[2], a: white[3] },
    ];
    let voff = sh.frame_vertices.len() as u32;
    let ioff = sh.frame_indices.len() as u32;
    sh.frame_vertices.extend_from_slice(&verts);
    sh.frame_indices.extend_from_slice(&[0, 1, 2, 1, 3, 2]);
    sh.frame_draws.push(RfDraw {
        kind: RF_OP_DRAW,
        matrix: m,
        mult,
        add,
        alpha: 1.0,
        blend: if mask_state == MaskState::Writing { 0xFFFF } else { 0 },
        texture_id: tex_id,
        tex_matrix: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        vertex_offset: voff,
        vertex_count: 4,
        index_offset: ioff,
        index_count: 6,
    });
}

fn emit_unit_quad(sh: &mut Shared, color: SwfColor, matrix: &ruffle_render::matrix::Matrix, mask_state: MaskState) {
    let m = matrix6(matrix);
    let verts = [
        RfVertex { x: 0.0, y: 0.0, u: 0.0, v: 0.0, r: color.r, g: color.g, b: color.b, a: color.a },
        RfVertex { x: 1.0, y: 0.0, u: 0.0, v: 0.0, r: color.r, g: color.g, b: color.b, a: color.a },
        RfVertex { x: 0.0, y: 1.0, u: 0.0, v: 0.0, r: color.r, g: color.g, b: color.b, a: color.a },
        RfVertex { x: 1.0, y: 1.0, u: 0.0, v: 0.0, r: color.r, g: color.g, b: color.b, a: color.a },
    ];
    let voff = sh.frame_vertices.len() as u32;
    let ioff = sh.frame_indices.len() as u32;
    sh.frame_vertices.extend_from_slice(&verts);
    sh.frame_indices.extend_from_slice(&[0, 1, 2, 1, 3, 2]);
    sh.frame_draws.push(RfDraw {
        kind: RF_OP_DRAW,
        matrix: m,
        alpha: 1.0,
        blend: if mask_state == MaskState::Writing { 0xFFFF } else { 0 },
        texture_id: 0,
        vertex_offset: voff,
        vertex_count: 4,
        index_offset: ioff,
        index_count: 6,
        ..Default::default()
    });
}

// ---------------------------------------------------------------------------
// Host callbacks (fscommand / ExternalInterface)
// ---------------------------------------------------------------------------

pub type RfFsCb = extern "C" fn(userdata: *mut c_void, command: *const c_char, args: *const c_char);
pub type RfEiCb = extern "C" fn(
    userdata: *mut c_void,
    method: *const c_char,
    args: *const RfValue,
    nargs: u32,
    out: *mut RfValue,
) -> i32;

#[repr(C)]
#[derive(Clone)]
pub struct RfValue {
    pub kind: u32, // 0 undefined, 1 null, 2 bool, 3 number, 4 string (owned by bridge temp)
    pub num: f64,
    pub boolean: u8,
    pub str: *const c_char,
}

impl RfValue {
    fn undefined() -> Self {
        RfValue { kind: 0, num: 0.0, boolean: 0, str: std::ptr::null() }
    }
}

struct FsProvider {
    cb: Option<RfFsCb>,
    userdata: usize,
    // fscommand handlers in the engine call back into the movie (Invoke),
    // which locks the player; the callback must therefore run *outside*
    // the player lock. Queue here, deliver in ruffle_tick after the tick.
    queue: Arc<Mutex<Vec<(CString, CString)>>>,
}

impl FsCommandProvider for FsProvider {
    fn on_fs_command(&self, command: &str, args: &str) -> bool {
        if self.cb.is_none() {
            return false;
        }
        if let (Ok(c), Ok(a)) = (CString::new(command), CString::new(args)) {
            self.queue.lock().unwrap().push((c, a));
            return true;
        }
        false
    }
}

struct EiProvider {
    cb: Option<RfEiCb>,
    userdata: usize,
    // Temp storage for strings converted to RfValue during a call.
    temps: Arc<Mutex<Vec<CString>>>,
}

impl ExternalInterfaceProvider for EiProvider {
    fn call_method(&self, _context: &mut UpdateContext<'_>, name: &str, args: &[ExtValue]) -> ExtValue {
        let Some(cb) = self.cb else { return ExtValue::Undefined };
        let mut rf_args: Vec<RfValue> = Vec::new();
        let mut temps: Vec<CString> = Vec::new();
        for a in args {
            rf_args.push(ext_to_rf(a, &mut temps));
        }
        let mut out = RfValue::undefined();
        let mut stored = self.temps.lock().unwrap();
        stored.clear();
        stored.extend(temps.into_iter());
        let cname = CString::new(name).unwrap_or_default();
        let handled = cb(
            self.userdata as *mut c_void,
            cname.as_ptr(),
            rf_args.as_ptr(),
            rf_args.len() as u32,
            &mut out,
        );
        if handled == 0 {
            return ExtValue::Undefined;
        }
        rf_to_ext(&out)
    }

    fn on_callback_available(&self, _name: &str) {}

    fn get_id(&self) -> Option<String> {
        None
    }
}

fn ext_to_rf(v: &ExtValue, temps: &mut Vec<CString>) -> RfValue {
    match v {
        ExtValue::Undefined => RfValue::undefined(),
        ExtValue::Null => RfValue { kind: 1, ..RfValue::undefined() },
        ExtValue::Bool(b) => RfValue { kind: 2, boolean: *b as u8, ..RfValue::undefined() },
        ExtValue::Number(n) => RfValue { kind: 3, num: *n, ..RfValue::undefined() },
        ExtValue::String(s) => {
            let cs = CString::new(s.as_str()).unwrap_or_default();
            // SAFETY: pointer stays valid while `temps` (moved into the
            // provider temp store for the duration of the C++ call) lives;
            // the caller must not retain it beyond the callback.
            let ptr = cs.as_ptr();
            temps.push(cs);
            RfValue { kind: 4, str: ptr, ..RfValue::undefined() }
        }
        _ => RfValue::undefined(), // Object/List: lossy in v1 (GFxValue has no object type either)
    }
}

fn rf_to_ext(v: &RfValue) -> ExtValue {
    match v.kind {
        1 => ExtValue::Null,
        2 => ExtValue::Bool(v.boolean != 0),
        3 => ExtValue::Number(v.num),
        4 => {
            if v.str.is_null() {
                ExtValue::String(String::new())
            } else {
                let s = unsafe { CStr::from_ptr(v.str) }.to_string_lossy().into_owned();
                ExtValue::String(s)
            }
        }
        _ => ExtValue::Undefined,
    }
}

// ---------------------------------------------------------------------------
// Player handle + C ABI
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Navigator: services ImportAssets2 / loadMovie fetches.
//
// Ruffle's default NullNavigatorBackend spawns futures onto a private
// LocalPool that ruffle_core never pumps, so an ImportAssets2 import
// (every Crysis movie imports HUD_Font_LocFont.swf) wedges preload at
// `awaiting_import` forever and the movie never draws. This navigator
// queues spawned futures for the bridge to pump between ticks (the
// futures lock the player, so they must not run under tick's lock), and
// fetches bytes through a host callback (the engine VFS via gfx_shim),
// falling back to the local filesystem when no callback is registered.
// ---------------------------------------------------------------------------

/// Host fetch callback: fill *out_ptr (malloc'd) / *out_len with the file
/// bytes for `url`; return 1 on success, 0 on failure.
/// Host localize callback: resolve "@key" to display text (malloc'd UTF-8
/// in *out_ptr). Returns 1 on success.
pub type RfLocalizeCb = unsafe extern "C" fn(
    userdata: usize,
    key: *const c_char,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32;

pub type RfFetchCb = unsafe extern "C" fn(
    userdata: usize,
    url: *const c_char,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32;

extern "C" {
    fn free(ptr: *mut c_void);
}

struct BytesResponse {
    url: String,
    body: Vec<u8>,
}

impl SuccessResponse for BytesResponse {
    fn url(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.url)
    }
    fn set_url(&mut self, url: String) {
        self.url = url;
    }
    fn body(self: Box<Self>) -> OwnedFuture<Vec<u8>, LoaderError> {
        let body = self.body;
        Box::pin(async move { Ok(body) })
    }
    fn text_encoding(&self) -> Option<&'static Encoding> {
        None
    }
    fn status(&self) -> u16 {
        200
    }
    fn redirected(&self) -> bool {
        false
    }
    fn next_chunk(&mut self) -> OwnedFuture<Option<Vec<u8>>, LoaderError> {
        let body = std::mem::take(&mut self.body);
        Box::pin(async move { Ok(Some(body)) })
    }
    fn expected_length(&self) -> Result<Option<u64>, LoaderError> {
        Ok(Some(self.body.len() as u64))
    }
}

pub struct BridgeNavigator {
    fetch_cb: Option<RfFetchCb>,
    fetch_ud: usize,
    queue: Arc<Mutex<Vec<OwnedFuture<(), LoaderError>>>>,
}

impl NavigatorBackend for BridgeNavigator {
    fn navigate_to_url(
        &self,
        _url: &str,
        _target: &str,
        _vars_method: Option<(NavigationMethod, indexmap::IndexMap<String, String>)>,
    ) {
    }

    fn fetch(&self, request: Request) -> OwnedFuture<Box<dyn SuccessResponse>, ErrorResponse> {
        let url = request.url().to_string();
        let fetched: Result<Vec<u8>, String> = match self.fetch_cb {
            Some(cb) => {
                let c_url = CString::new(url.clone()).unwrap_or_else(|_| CString::new("").unwrap());
                let mut ptr: *mut u8 = std::ptr::null_mut();
                let mut len: usize = 0;
                let ok = unsafe { cb(self.fetch_ud, c_url.as_ptr(), &mut ptr, &mut len) };
                if ok != 0 && !ptr.is_null() {
                    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
                    unsafe { free(ptr as *mut c_void) };
                    Ok(bytes)
                } else {
                    Err(format!("host fetch failed for {url}"))
                }
            }
            None => std::fs::read(&url).map_err(|e| e.to_string()),
        };
        match fetched {
            Ok(body) => {
                let resp: Box<dyn SuccessResponse> = Box::new(BytesResponse { url, body });
                Box::pin(async move { Ok(resp) })
            }
            Err(e) => Box::pin(async move {
                Err(ErrorResponse {
                    url,
                    error: LoaderError::FetchError(e),
                })
            }),
        }
    }

    fn resolve_url(&self, url: &str) -> Result<url::Url, url::ParseError> {
        ruffle_core::backend::navigator::resolve_url_with_relative_base_path(
            self,
            std::path::PathBuf::from("."),
            url,
        )
    }

    fn spawn_future(&mut self, future: OwnedFuture<(), LoaderError>) {
        self.queue.lock().unwrap().push(future);
    }

    fn pre_process_url(&self, url: url::Url) -> url::Url {
        url
    }

    fn connect_socket(
        &mut self,
        _host: String,
        _port: u16,
        _timeout: Duration,
        handle: SocketHandle,
        _receiver: async_channel::Receiver<Vec<u8>>,
        sender: async_channel::Sender<SocketAction>,
    ) {
        let _ = sender.try_send(SocketAction::Connect(handle, ConnectionState::Failed));
    }
}

pub struct RfPlayer {
    player: Arc<std::sync::Mutex<ruffle_core::Player>>,
    shared: SharedRef,
    ei_temps: Arc<Mutex<Vec<CString>>>,
    // Sticky SetVariable queue: path -> value (applied when target appears).
    pending_vars: Vec<(String, ExtValue)>,
    // Deferred fscommand delivery (see FsProvider).
    fs_queue: Arc<Mutex<Vec<(CString, CString)>>>,
    fs_cb: Option<RfFsCb>,
    fs_ud: usize,
    nav_queue: Arc<Mutex<Vec<OwnedFuture<(), LoaderError>>>>,
}

fn cstr_to_string(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }
}

/// Create a player for SWF bytes. Returns null on parse failure.
#[no_mangle]
pub unsafe extern "C" fn ruffle_create(
    swf_bytes: *const u8,
    len: usize,
    url: *const c_char,
    vp_w: u32,
    vp_h: u32,
    fs_cb: Option<RfFsCb>,
    ei_cb: Option<RfEiCb>,
    userdata: *mut c_void,
    fetch_cb: Option<RfFetchCb>,
    fetch_ud: usize,
    localize_cb: Option<RfLocalizeCb>,
    localize_ud: usize,
) -> *mut RfPlayer {
    let data = std::slice::from_raw_parts(swf_bytes, len);
    let url_s = cstr_to_string(url).unwrap_or_else(|| "movie.swf".to_string());
    let movie = match SwfMovieData::from_data(data, url_s.clone(), None, None) {
        Ok(m) => m,
        Err(_) => return std::ptr::null_mut(),
    };
    let shared: SharedRef = Arc::new(Mutex::new(Shared::new()));
    {
        let mut sh = shared.lock().unwrap();
        sh.viewport_w = vp_w;
        sh.viewport_h = vp_h;
    }
    let backend = RecordingBackend {
        shared: shared.clone(),
        tess: ShapeTessellator::new(),
        fetch_cb,
        fetch_ud,
        localize_cb,
        localize_ud,
        ext_cache: HashMap::new(),
    };
    let ei_temps = Arc::new(Mutex::new(Vec::new()));
    let fs_queue: Arc<Mutex<Vec<(CString, CString)>>> = Arc::new(Mutex::new(Vec::new()));
    let nav_queue: Arc<Mutex<Vec<OwnedFuture<(), LoaderError>>>> = Arc::new(Mutex::new(Vec::new()));
    init_tracing_once();
    let player = PlayerBuilder::new()
        .with_log(BridgeLog)
        // Ruffle defaults to autoplay=false; GFx movies are expected to play
        // immediately (the engine advances the timeline from frame 0).
        .with_autoplay(true)
        // GFx/Scaleform movies are fully resident (the engine hands over the
        // whole file); parse tags synchronously like the Scaleform loader
        // instead of Ruffle's default incremental streaming preload.
        .with_load_behavior(ruffle_core::LoadBehavior::Blocking)
        .with_movie(movie)
        .with_renderer(backend)
        .with_fs_commands(Box::new(FsProvider {
            cb: fs_cb,
            userdata: userdata as usize,
            queue: fs_queue.clone(),
        }))
        .with_navigator(BridgeNavigator {
            fetch_cb,
            fetch_ud,
            queue: nav_queue.clone(),
        })
        .with_external_interface(Box::new(EiProvider {
            cb: ei_cb,
            userdata: userdata as usize,
            temps: ei_temps.clone(),
        }))
        .build();
    {
        let mut lock = player.lock().unwrap();
        lock.set_viewport_dimensions(ViewportDimensions {
            width: vp_w.max(1),
            height: vp_h.max(1),
            scale_factor: 1.0,
        });
    }
    Box::into_raw(Box::new(RfPlayer {
        player,
        shared,
        ei_temps,
        pending_vars: Vec::new(),
        fs_queue,
        fs_cb,
        fs_ud: userdata as usize,
        nav_queue,
    }))
}

/// Decode a JPEG buffer to BGRA (A8R8G8B8 memory order), opaque alpha.
/// Returns 1 on success and stores a bridge-owned buffer in *out_ptr /
/// *out_len (release with ruffle_free_bytes), plus the image size.
#[no_mangle]
pub unsafe extern "C" fn ruffle_decode_jpeg(
    data: *const u8,
    len: usize,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> i32 {
    if data.is_null() || len == 0 || out_ptr.is_null() || out_len.is_null() {
        return 0;
    }
    let bytes = std::slice::from_raw_parts(data, len);
    let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(bytes));
    let pixels = match decoder.decode() {
        Ok(p) => p,
        Err(_) => return 0,
    };
    let (w, h) = match decoder.dimensions() {
        Some((w, h)) => (w as usize, h as usize),
        None => return 0,
    };
    if pixels.len() < w * h * 3 {
        return 0;
    }
    let mut bgra = vec![255u8; w * h * 4];
    for i in 0..w * h {
        bgra[i * 4] = pixels[i * 3 + 2];
        bgra[i * 4 + 1] = pixels[i * 3 + 1];
        bgra[i * 4 + 2] = pixels[i * 3];
    }
    let boxed = bgra.into_boxed_slice();
    *out_len = boxed.len();
    *out_ptr = Box::into_raw(boxed) as *mut u8;
    if !out_w.is_null() {
        *out_w = w as u32;
    }
    if !out_h.is_null() {
        *out_h = h as u32;
    }
    1
}

/// Release a buffer returned by ruffle_decode_jpeg.
#[no_mangle]
pub unsafe extern "C" fn ruffle_free_bytes(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        drop(Box::from_raw(std::slice::from_raw_parts_mut(ptr, len) as *mut [u8]));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_destroy(h: *mut RfPlayer) {
    if !h.is_null() {
        drop(Box::from_raw(h));
    }
}

/// Parse only a SWF header. Returns 1 on success.
#[no_mangle]
pub unsafe extern "C" fn ruffle_movie_info(
    swf_bytes: *const u8,
    len: usize,
    out_w: *mut f32,
    out_h: *mut f32,
    out_fps: *mut f32,
    out_version: *mut u32,
) -> i32 {
    let data = std::slice::from_raw_parts(swf_bytes, len);
    let dbg = std::env::var_os("RUFFLE_DEBUG").is_some();
    let buf = match swf::read::decompress_swf(data) {
        Ok(b) => b,
        Err(e) => {
            if dbg { eprintln!("[ruffle] decompress_swf failed: {e:?}"); }
            return 0;
        }
    };
    match swf::parse_swf(&buf) {
        Ok(swf) => {
            let h = &swf.header;
            if !out_w.is_null() {
                *out_w = h.stage_size().width().to_pixels() as f32;
            }
            if !out_h.is_null() {
                *out_h = h.stage_size().height().to_pixels() as f32;
            }
            if !out_fps.is_null() {
                *out_fps = h.frame_rate().to_f64() as f32;
            }
            if !out_version.is_null() {
                *out_version = h.version() as u32;
            }
            1
        }
        Err(e) => {
            if dbg { eprintln!("[ruffle] parse_swf failed: {e:?}"); }
            0
        }
    }
}

/// Diagnostics: dump root display-list state to stderr.
#[no_mangle]
pub unsafe extern "C" fn ruffle_debug_dump(h: *mut RfPlayer) {
    if h.is_null() {
        return;
    }
    let p = &mut *h;
    let mut lock = p.player.lock().unwrap();
    lock.mutate_with_update_context(|context| {
        let stage = context.stage;
        match stage.root_clip() {
            None => eprintln!("[ruffle] no root clip"),
            Some(root) => {
                let children = match root.as_container() {
                    Some(ruffle_core::display_object::DisplayObjectContainer::Stage(s)) => s.num_children(),
                    Some(ruffle_core::display_object::DisplayObjectContainer::MovieClip(mc)) => mc.num_children(),
                    Some(ruffle_core::display_object::DisplayObjectContainer::Avm1Button(b)) => b.num_children(),
                    Some(ruffle_core::display_object::DisplayObjectContainer::LoaderDisplay(l)) => l.num_children(),
                    None => 0,
                };
                if let Some(mc) = root.as_movie_clip() {
                    eprintln!(
                        "[ruffle] root frame={:?} playing={} children={} loaded={}/{}",
                        mc.current_frame(),
                        mc.playing(),
                        children,
                        mc.loaded_bytes(),
                        mc.total_bytes()
                    );
                } else {
                    eprintln!("[ruffle] root not a movieclip children={}", children);
                }
            }
        }
    });
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_tick(h: *mut RfPlayer, dt_seconds: f64) -> i32 {
    if h.is_null() {
        return 0;
    }
    let p = &mut *h;
    apply_pending_vars(p);
    {
        let mut lock = p.player.lock().unwrap();
        lock.tick(ruffle_core::FloatDuration::from_secs(dt_seconds.max(0.0)));
        lock.render();
    }
    // Deliver queued fscommands outside the player lock: the engine
    // handlers may re-enter the movie (Invoke), which locks the player.
    for _ in 0..16 {
        let pending: Vec<(CString, CString)> =
            p.fs_queue.lock().unwrap().drain(..).collect();
        if pending.is_empty() {
            break;
        }
        if let Some(cb) = p.fs_cb {
            for (c, a) in pending {
                cb(p.fs_ud as *mut c_void, c.as_ptr(), a.as_ptr());
            }
        }
    }
    // Pump navigator futures (asset imports / loadMovie) outside the
    // player lock: they lock the player themselves. Imports unblock
    // preload, so run a few rounds until the queue drains.
    for _ in 0..16 {
        let batch: Vec<_> = p.nav_queue.lock().unwrap().drain(..).collect();
        if batch.is_empty() {
            break;
        }
        let mut pool = futures::executor::LocalPool::new();
        {
            use futures::task::LocalSpawnExt;
            let spawner = pool.spawner();
            for fut in batch {
                let _ = spawner.spawn_local(async move {
                    if let Err(e) = fut.await {
                        eprintln!("[ruffle] navigator future error: {e}");
                    }
                });
            }
        }
        pool.run_until_stalled();
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_set_viewport(h: *mut RfPlayer, w: u32, hgt: u32) {
    if h.is_null() {
        return;
    }
    let p = &mut *h;
    {
        let mut sh = p.shared.lock().unwrap();
        sh.viewport_w = w;
        sh.viewport_h = hgt;
    }
    let mut lock = p.player.lock().unwrap();
    lock.set_viewport_dimensions(ViewportDimensions {
        width: w.max(1),
        height: hgt.max(1),
        scale_factor: 1.0,
    });
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_frame_clear(h: *mut RfPlayer, out_rgba: *mut u8) {
    if h.is_null() || out_rgba.is_null() {
        return;
    }
    let p = &*h;
    let sh = p.shared.lock().unwrap();
    std::slice::from_raw_parts_mut(out_rgba, 4).copy_from_slice(&sh.clear);
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_frame_draw_count(h: *mut RfPlayer) -> u32 {
    if h.is_null() {
        return 0;
    }
    (*h).shared.lock().unwrap().frame_draws.len() as u32
}

/// Borrows the resolved draw at `idx`; valid until the next tick/destroy.
#[no_mangle]
pub unsafe extern "C" fn ruffle_frame_draw(h: *mut RfPlayer, idx: u32) -> *const RfDraw {
    if h.is_null() {
        return std::ptr::null();
    }
    let sh = (*h).shared.lock().unwrap();
    // SAFETY: pointer into the shared frame buffer; taken under lock and
    // immediately copied out by the C++ caller before releasing (the C++
    // side copies the struct fields synchronously in Display()).
    // To keep this sound we leak the lock guard's lifetime by returning a
    // raw pointer whose target is stable until the next tick mutates it.
    let draws = &sh.frame_draws;
    if (idx as usize) < draws.len() {
        &draws[idx as usize] as *const RfDraw
    } else {
        std::ptr::null()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_frame_vertices(h: *mut RfPlayer, out_ptr: *mut *const RfVertex) -> u32 {
    if h.is_null() {
        return 0;
    }
    let sh = (*h).shared.lock().unwrap();
    if !out_ptr.is_null() {
        *out_ptr = sh.frame_vertices.as_ptr();
    }
    sh.frame_vertices.len() as u32
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_frame_indices(h: *mut RfPlayer, out_ptr: *mut *const u32) -> u32 {
    if h.is_null() {
        return 0;
    }
    let sh = (*h).shared.lock().unwrap();
    if !out_ptr.is_null() {
        *out_ptr = sh.frame_indices.as_ptr();
    }
    sh.frame_indices.len() as u32
}

/// Bitmap pixel access by texture id (1-based, assigned at registration).
/// Returns pointer to RGBA8 top-down pixels (valid until update/destroy);
/// writes w/h when non-null. Returns null when unknown.
#[no_mangle]
pub unsafe extern "C" fn ruffle_bitmap_pixels(
    h: *mut RfPlayer,
    texture_id: u32,
    out_w: *mut u32,
    out_h: *mut u32,
) -> *const u8 {
    if h.is_null() {
        return std::ptr::null();
    }
    let sh = (*h).shared.lock().unwrap();
    for (key, data) in &sh.bitmaps {
        if sh.bitmap_ids.get(key) == Some(&texture_id) {
            let d = data.lock().unwrap();
            if !out_w.is_null() {
                *out_w = d.w;
            }
            if !out_h.is_null() {
                *out_h = d.h;
            }
            return d.rgba.as_ptr();
        }
    }
    std::ptr::null()
}

// ---------------------------------------------------------------------------
// ActionScript path access (Invoke / variables)
// ---------------------------------------------------------------------------

fn ext_to_avm1<'gc>(v: &ExtValue, act: &mut ruffle_core::avm1::Activation<'_, 'gc>) -> ruffle_core::avm1::Value<'gc> {
    use ruffle_core::avm1::Value as A1;
    match v {
        ExtValue::Undefined => A1::Undefined,
        ExtValue::Null => A1::Null,
        ExtValue::Bool(b) => A1::Bool(*b),
        ExtValue::Number(n) => A1::Number(*n),
        ExtValue::String(s) => A1::String(ruffle_common::avm_string::AvmString::new_utf8(act.gc(), s.as_str())),
        ExtValue::List(items) => {
            let vals: Vec<A1> = items.iter().map(|it| ext_to_avm1(it, act)).collect();
            A1::Object(ruffle_core::avm1::ArrayBuilder::new(act).with(vals))
        }
        ExtValue::Object(_) => A1::Undefined, // objects are lossy in v1 (GFxValue has no object type)
    }
}

fn avm1_to_ext(v: &ruffle_core::avm1::Value) -> ExtValue {
    use ruffle_core::avm1::Value as A1;
    match v {
        A1::Undefined => ExtValue::Undefined,
        A1::Null => ExtValue::Null,
        A1::Bool(b) => ExtValue::Bool(*b),
        A1::Number(n) => ExtValue::Number(*n),
        A1::String(s) => ExtValue::String(s.to_string()),
        A1::Object(_) | A1::MovieClip(_) => ExtValue::Undefined, // objects/arrays/clips: lossy in v1 (GFxValue has no object type)
    }
}

fn rf_to_avm1<'gc>(v: &RfValue, act: &mut ruffle_core::avm1::Activation<'_, 'gc>) -> ruffle_core::avm1::Value<'gc> {
    ext_to_avm1(&rf_to_ext(v), act)
}

fn avm1_to_rf(v: &ruffle_core::avm1::Value, _temps: &mut Vec<CString>) -> RfValue {
    match avm1_to_ext(v) {
        ExtValue::Undefined => RfValue::undefined(),
        ExtValue::Null => RfValue { kind: 1, ..RfValue::undefined() },
        ExtValue::Bool(b) => RfValue { kind: 2, boolean: b as u8, ..RfValue::undefined() },
        ExtValue::Number(n) => RfValue { kind: 3, num: n, ..RfValue::undefined() },
        ExtValue::String(s) => {
            let cs = CString::new(s).unwrap_or_default();
            let ptr = cs.as_ptr();
            _temps.push(cs);
            RfValue { kind: 4, str: ptr, ..RfValue::undefined() }
        }
        _ => RfValue::undefined(),
    }
}

/// Split a GFx path into (parent_path, leaf). "_root" alone -> ("", "").
fn split_path(path: &str) -> (String, String) {
    match path.rfind(['.', ':']) {
        Some(i) => (path[..i].to_string(), path[i + 1..].to_string()),
        None => (String::new(), path.to_string()),
    }
}

fn apply_pending_vars(p: &mut RfPlayer) {
    if p.pending_vars.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut p.pending_vars);
    let mut remaining = Vec::new();
    for (path, val) in pending {
        let ok = set_var_on_player(p, &path, &val);
        if !ok {
            remaining.push((path, val));
        }
    }
    p.pending_vars = remaining;
}

fn set_var_on_player(p: &RfPlayer, path: &str, val: &ExtValue) -> bool {
    let mut lock = p.player.lock().unwrap();
    let mut result = false;
    lock.mutate_with_update_context(|ctx| {
        let Some(mut act) = ruffle_core::avm1::Activation::try_from_stub(
            ctx,
            ruffle_core::avm1::ActivationIdentifier::root("[GFx SetVariable]"),
        ) else {
            return;
        };
        let root = act.context.stage.root_clip().expect("root clip");
        let (parent_path, leaf) = split_path(path);
        let parent = if parent_path.is_empty() {
            root.object1_or_bare(act.gc())
        } else {
            let wstr = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), parent_path.as_str());
            match act.resolve_target_path(root, root.object1_or_bare(act.gc()), &wstr, true, false) {
                Ok(Some(obj)) => obj,
                _ => return,
            }
        };
        let v = ext_to_avm1(val, &mut act);
        let key = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), leaf.as_str());
        let _ = parent.set(key, v, &mut act);
        result = true;
    });
    result
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_invoke(
    h: *mut RfPlayer,
    path: *const c_char,
    args: *const RfValue,
    nargs: u32,
    out: *mut RfValue,
) -> i32 {
    if h.is_null() {
        return 0;
    }
    let p = &*h;
    let path_s = cstr_to_string(path).unwrap_or_default();
    let rf_args: Vec<RfValue> = if args.is_null() || nargs == 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(args, nargs as usize).to_vec()
    };
    let mut result_ext = ExtValue::Undefined;
    let mut ok = false;
    {
        let mut lock = p.player.lock().unwrap();
        lock.mutate_with_update_context(|ctx| {
            let Some(mut act) = ruffle_core::avm1::Activation::try_from_stub(
                ctx,
                ruffle_core::avm1::ActivationIdentifier::root("[GFx Invoke]"),
            ) else {
                return;
            };
            let root = act.context.stage.root_clip().expect("root clip");
            let (parent_path, leaf) = split_path(&path_s);
            let parent = if parent_path.is_empty() {
                root.object1_or_bare(act.gc())
            } else {
                let wstr = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), parent_path.as_str());
                match act.resolve_target_path(root, root.object1_or_bare(act.gc()), &wstr, true, false) {
                    Ok(Some(obj)) => obj,
                    _ => return,
                }
            };
            let avm_args: Vec<ruffle_core::avm1::Value> =
                rf_args.iter().map(|a| rf_to_avm1(a, &mut act)).collect();
            let leaf_str = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), leaf.as_str());
            match parent.call_method(
                leaf_str,
                &avm_args,
                &mut act,
                ruffle_core::avm1::ExecutionReason::FunctionCall,
            ) {
                Ok(ret) => {
                    result_ext = avm1_to_ext(&ret);
                    ok = true;
                }
                Err(_) => {}
            }
        });
    }
    if ok && !out.is_null() {
        let mut temps = p.ei_temps.lock().unwrap();
        temps.clear();
        *out = avm1_to_rf(&ruffle_core::avm1::Value::Undefined, &mut temps); // placeholder replaced below
        // Convert via ExtValue directly to preserve string ownership in temps.
        *out = match &result_ext {
            ExtValue::Undefined => RfValue::undefined(),
            ExtValue::Null => RfValue { kind: 1, ..RfValue::undefined() },
            ExtValue::Bool(b) => RfValue { kind: 2, boolean: *b as u8, ..RfValue::undefined() },
            ExtValue::Number(n) => RfValue { kind: 3, num: *n, ..RfValue::undefined() },
            ExtValue::String(s) => {
                let cs = CString::new(s.as_str()).unwrap_or_default();
                let ptr = cs.as_ptr();
                temps.push(cs);
                RfValue { kind: 4, str: ptr, ..RfValue::undefined() }
            }
            _ => RfValue::undefined(),
        };
    }
    ok as i32
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_set_var(h: *mut RfPlayer, path: *const c_char, value: *const RfValue) -> i32 {
    if h.is_null() || value.is_null() {
        return 0;
    }
    let p = &mut *h;
    let path_s = cstr_to_string(path).unwrap_or_default();
    let ext = rf_to_ext(&*value);
    if set_var_on_player(p, &path_s, &ext) {
        1
    } else {
        // SV_Sticky semantics: queue until the target clip exists.
        p.pending_vars.push((path_s, ext));
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_get_var(h: *mut RfPlayer, path: *const c_char, out: *mut RfValue) -> i32 {
    if h.is_null() || out.is_null() {
        return 0;
    }
    let p = &*h;
    let path_s = cstr_to_string(path).unwrap_or_default();
    let mut result_ext = ExtValue::Undefined;
    let mut found = false;
    {
        let mut lock = p.player.lock().unwrap();
        lock.mutate_with_update_context(|ctx| {
            let Some(mut act) = ruffle_core::avm1::Activation::try_from_stub(
                ctx,
                ruffle_core::avm1::ActivationIdentifier::root("[GFx GetVariable]"),
            ) else {
                return;
            };
            let root = act.context.stage.root_clip().expect("root clip");
            let (parent_path, leaf) = split_path(&path_s);
            let parent = if parent_path.is_empty() {
                root.object1_or_bare(act.gc())
            } else if parent_path == "_global" {
                act.global_object()
            } else {
                let wstr = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), parent_path.as_str());
                match act.resolve_target_path(root, root.object1_or_bare(act.gc()), &wstr, true, false) {
                    Ok(Some(obj)) => obj,
                    _ => return,
                }
            };
            let key = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), leaf.as_str());
            if let Ok(val) = parent.get(key, &mut act) {
                // Objects (e.g. AS2 Arrays) are lossy in RfValue; coerce them
                // through their AS toString() so debug callers see the values.
                result_ext = match &val {
                    ruffle_core::avm1::Value::Object(_) => match val.coerce_to_string(&mut act) {
                        Ok(text) => ExtValue::String(text.to_string()),
                        Err(_) => ExtValue::Undefined,
                    },
                    _ => avm1_to_ext(&val),
                };
                found = true;
            }
        });
    }
    if found {
        let mut temps = p.ei_temps.lock().unwrap();
        temps.clear();
        *out = match &result_ext {
            ExtValue::Undefined => RfValue::undefined(),
            ExtValue::Null => RfValue { kind: 1, ..RfValue::undefined() },
            ExtValue::Bool(b) => RfValue { kind: 2, boolean: *b as u8, ..RfValue::undefined() },
            ExtValue::Number(n) => RfValue { kind: 3, num: *n, ..RfValue::undefined() },
            ExtValue::String(s) => {
                let cs = CString::new(s.as_str()).unwrap_or_default();
                let ptr = cs.as_ptr();
                temps.push(cs);
                RfValue { kind: 4, str: ptr, ..RfValue::undefined() }
            }
            _ => RfValue::undefined(),
        };
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_is_available(h: *mut RfPlayer, path: *const c_char) -> i32 {
    if h.is_null() {
        return 0;
    }
    let p = &*h;
    let path_s = cstr_to_string(path).unwrap_or_default();
    let mut found = false;
    let mut lock = p.player.lock().unwrap();
    lock.mutate_with_update_context(|ctx| {
        let Some(mut act) = ruffle_core::avm1::Activation::try_from_stub(
            ctx,
            ruffle_core::avm1::ActivationIdentifier::root("[GFx IsAvailable]"),
        ) else {
            return;
        };
        let root = act.context.stage.root_clip().expect("root clip");
        let (parent_path, leaf) = split_path(&path_s);
        let parent = if parent_path.is_empty() {
            root.object1_or_bare(act.gc())
        } else {
            let wstr = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), parent_path.as_str());
            match act.resolve_target_path(root, root.object1_or_bare(act.gc()), &wstr, true, false) {
                Ok(Some(obj)) => obj,
                _ => return,
            }
        };
        let key = ruffle_common::avm_string::AvmString::new_utf8(act.gc(), leaf.as_str());
        found = parent.has_own_property(&mut act, key);
    });
    found as i32
}

// ---------------------------------------------------------------------------
// Input events (kind: 0 move, 1 down, 2 up, 3 key_down, 4 key_up,
// 5 leave, 6 wheel (code = signed delta), 7 char)
// ---------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ruffle_event(
    h: *mut RfPlayer,
    kind: u32,
    x: f64,
    y: f64,
    code: u32,
    ch: u32,
    modifiers: u32,
) {
    if h.is_null() {
        return;
    }
    let p = &*h;
    let mut lock = p.player.lock().unwrap();
    let ev = match kind {
        0 => PlayerEvent::MouseMove { x, y },
        1 => PlayerEvent::MouseDown { x, y, button: MouseButton::Left, index: None },
        2 => PlayerEvent::MouseUp { x, y, button: MouseButton::Left },
        3 => PlayerEvent::KeyDown { key: key_descriptor(code, ch, modifiers) },
        4 => PlayerEvent::KeyUp { key: key_descriptor(code, ch, modifiers) },
        5 => PlayerEvent::MouseLeave,
        6 => PlayerEvent::MouseWheel {
            delta: ruffle_core::events::MouseWheelDelta::Lines(code as i32 as f64),
        },
        _ => return,
    };
    lock.handle_event(ev);
}

fn key_descriptor(code: u32, ch: u32, modifiers: u32) -> KeyDescriptor {
    // Flash key codes (GFxKey) -> Ruffle physical/logical keys (best effort;
    // menus primarily need arrows/enter/esc/space/letters).
    let physical = match code {
        // Named/editing keys use Flash key codes (GFxKey): the values are
        // identical to Flash's Key constants, not ASCII-only.
        8 => PhysicalKey::Backspace,
        9 => PhysicalKey::Tab,
        13 => PhysicalKey::Enter,
        27 => PhysicalKey::Escape,
        32 => PhysicalKey::Space,
        37 => PhysicalKey::ArrowLeft,
        38 => PhysicalKey::ArrowUp,
        39 => PhysicalKey::ArrowRight,
        40 => PhysicalKey::ArrowDown,
        46 => PhysicalKey::Delete,
        65..=90 => {
            let c = (b'A' + (code as u8 - 65)) as char;
            match c {
                'A' => PhysicalKey::KeyA, 'B' => PhysicalKey::KeyB, 'C' => PhysicalKey::KeyC,
                'D' => PhysicalKey::KeyD, 'E' => PhysicalKey::KeyE, 'F' => PhysicalKey::KeyF,
                'G' => PhysicalKey::KeyG, 'H' => PhysicalKey::KeyH, 'I' => PhysicalKey::KeyI,
                'J' => PhysicalKey::KeyJ, 'K' => PhysicalKey::KeyK, 'L' => PhysicalKey::KeyL,
                'M' => PhysicalKey::KeyM, 'N' => PhysicalKey::KeyN, 'O' => PhysicalKey::KeyO,
                'P' => PhysicalKey::KeyP, 'Q' => PhysicalKey::KeyQ, 'R' => PhysicalKey::KeyR,
                'S' => PhysicalKey::KeyS, 'T' => PhysicalKey::KeyT, 'U' => PhysicalKey::KeyU,
                'V' => PhysicalKey::KeyV, 'W' => PhysicalKey::KeyW, 'X' => PhysicalKey::KeyX,
                'Y' => PhysicalKey::KeyY, _ => PhysicalKey::KeyZ,
            }
        }
        48..=57 => match code {
            48 => PhysicalKey::Digit0, 49 => PhysicalKey::Digit1, 50 => PhysicalKey::Digit2,
            51 => PhysicalKey::Digit3, 52 => PhysicalKey::Digit4, 53 => PhysicalKey::Digit5,
            54 => PhysicalKey::Digit6, 55 => PhysicalKey::Digit7, 56 => PhysicalKey::Digit8,
            _ => PhysicalKey::Digit9,
        },
        112..=123 => match code {
            112 => PhysicalKey::F1, 113 => PhysicalKey::F2, 114 => PhysicalKey::F3,
            115 => PhysicalKey::F4, 116 => PhysicalKey::F5, 117 => PhysicalKey::F6,
            118 => PhysicalKey::F7, 119 => PhysicalKey::F8, 120 => PhysicalKey::F9,
            121 => PhysicalKey::F10, 122 => PhysicalKey::F11, _ => PhysicalKey::F12,
        },
        8 => PhysicalKey::Backspace,
        9 => PhysicalKey::Tab,
        13 => PhysicalKey::Enter,
        16 => PhysicalKey::ShiftLeft,
        17 => PhysicalKey::ControlLeft,
        18 => PhysicalKey::AltLeft,
        20 => PhysicalKey::CapsLock,
        27 => PhysicalKey::Escape,
        32 => PhysicalKey::Space,
        33 => PhysicalKey::PageUp,
        34 => PhysicalKey::PageDown,
        35 => PhysicalKey::End,
        36 => PhysicalKey::Home,
        37 => PhysicalKey::ArrowLeft,
        38 => PhysicalKey::ArrowUp,
        39 => PhysicalKey::ArrowRight,
        40 => PhysicalKey::ArrowDown,
        45 => PhysicalKey::Insert,
        46 => PhysicalKey::Delete,
        144 => PhysicalKey::NumLock,
        145 => PhysicalKey::ScrollLock,
        186 => PhysicalKey::Semicolon,
        187 => PhysicalKey::Equal,
        188 => PhysicalKey::Comma,
        189 => PhysicalKey::Minus,
        190 => PhysicalKey::Period,
        191 => PhysicalKey::Slash,
        192 => PhysicalKey::Backquote,
        219 => PhysicalKey::BracketLeft,
        220 => PhysicalKey::Backslash,
        221 => PhysicalKey::BracketRight,
        222 => PhysicalKey::Quote,
        _ => PhysicalKey::Unknown,
    };
    let logical = match code {
        8 => LogicalKey::Named(NamedKey::Backspace),
        9 => LogicalKey::Named(NamedKey::Tab),
        13 => LogicalKey::Named(NamedKey::Enter),
        27 => LogicalKey::Named(NamedKey::Escape),
        32 => LogicalKey::Character(' '),
        37 => LogicalKey::Named(NamedKey::ArrowLeft),
        38 => LogicalKey::Named(NamedKey::ArrowUp),
        39 => LogicalKey::Named(NamedKey::ArrowRight),
        40 => LogicalKey::Named(NamedKey::ArrowDown),
        46 => LogicalKey::Named(NamedKey::Delete),
        _ if ch != 0 => match char::from_u32(ch) {
            Some(c) => LogicalKey::Character(c),
            None => LogicalKey::Unknown,
        },
        _ => LogicalKey::Unknown,
    };
    let _ = modifiers;
    KeyDescriptor {
        physical_key: physical,
        logical_key: logical,
        key_location: ruffle_core::events::KeyLocation::Standard,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ruffle_set_background(h: *mut RfPlayer, r: u8, g: u8, b: u8, a: u8) {
    if h.is_null() {
        return;
    }
    let p = &*h;
    let mut lock = p.player.lock().unwrap();
    lock.mutate_with_update_context(|ctx| {
        ctx.stage.set_background_color(Some(swf::Color { r, g, b, a }));
    });
}
