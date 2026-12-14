//! First ash graphics pipeline: depth-tested indexed triangles with
//! per-vertex color, rendered offscreen with pixel readback.
//!
//! The shader is WGSL compiled to SPIR-V at runtime via `naga`
//! (pure Rust, deterministic). Tests draw (a) a terrain grid with a
//! bump and (b) two overlapping quads at different depths to prove
//! the depth buffer orders fragments.

use ash::vk;

fn shader_wgsl() -> String {
    r#"
struct U { mvp: mat4x4<f32>, light_mvp: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var shadow_tex: texture_depth_2d;
@group(0) @binding(4) var shadow_samp: sampler_comparison;


struct VOut { @builtin(position) pos: vec4<f32>, @location(0) color: vec3<f32>, @location(1) wpos: vec3<f32>, @location(2) nrm: vec3<f32>, @location(3) alpha: f32, @location(4) uv: vec2<f32> };

@vertex
fn vs(@location(0) p: vec3<f32>, @location(1) c: vec3<f32>, @location(2) n: vec3<f32>, @location(3) a: f32, @location(4) uv: vec2<f32>) -> VOut {
    var o: VOut;
    o.pos = u.mvp * vec4<f32>(p, 1.0);
    o.color = c;
    o.wpos = p;
    o.nrm = n;
    o.alpha = a;
    o.uv = uv;
    return o;
}

@vertex
fn vs_light(@location(0) p: vec3<f32>) -> @builtin(position) vec4<f32> {
    return u.light_mvp * vec4<f32>(p, 1.0);
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    // Diffuse map sampled with per-vertex UVs, lit by a directional sun
    // (lambert) plus ambient, shadowed by the light pass.
    let uv = in.uv;
    let sun = normalize(vec3<f32>(0.4, 0.8, 0.45));
    let ndl = max(dot(normalize(in.nrm), sun), 0.0);
    let lit = 0.35 + 0.65 * ndl;
    let sp = u.light_mvp * vec4<f32>(in.wpos, 1.0);
    let spc = sp.xyz / sp.w;
    let suv = spc.xy * vec2<f32>(0.5, 0.5) + vec2<f32>(0.5, 0.5);
    let in_range = spc.z >= 0.0 && spc.z <= 1.0
        && all(spc.xy >= vec2<f32>(-1.0)) && all(spc.xy <= vec2<f32>(1.0));
    let cmp = textureSampleCompare(shadow_tex, shadow_samp, clamp(suv, vec2<f32>(0.0), vec2<f32>(1.0)), spc.z - 0.002);
    let shadow = select(1.0, cmp, in_range);
    return vec4<f32>(in.color * textureSample(tex, samp, uv).rgb * lit * mix(0.35, 1.0, shadow), in.alpha);
}
"#
    .to_string()
}

/// Compile the built-in WGSL shader to SPIR-V words via naga.
pub fn compile_shader() -> Result<Vec<u32>, String> {
    let module = naga::front::wgsl::parse_str(&shader_wgsl()).map_err(|e| format!("wgsl: {e}"))?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|e| format!("wgsl validate: {e}"))?;
    naga::back::spv::write_vec(&module, &info, &naga::back::spv::Options::default(), None)
        .map_err(|e| format!("spv: {e}"))
}

/// One vertex: position + color + normal + opacity + texture coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [f32; 3],
    pub normal: [f32; 3],
    /// Per-vertex opacity (1 = opaque; <1 blends when the pipeline
    /// enables alpha blending, e.g. water).
    pub alpha: f32,
    /// Texture coordinates (sampled by the diffuse map).
    pub uv: [f32; 2],
}

/// Terrain-style grid mesh over `width × depth` samples at `cell`
/// spacing: row-major positions `(x, height, z)` with two triangles per
/// cell (u32 indices), a uniform color, and the grid extents. This helper
/// lives in the archived ash crate; prefer `grid_mesh_app` in
/// `cryoxide_app::world_mesh` for the Bevy implementation.
pub fn grid_mesh(
    heights: &[f32],
    width: usize,
    depth: usize,
    cell: f32,
    color: [f32; 3],
) -> (Vec<Vertex>, Vec<u32>) {
    assert_eq!(heights.len(), width * depth);
    let mut verts = Vec::with_capacity(width * depth);
    let h = |ix: isize, iz: isize| -> f32 {
        let x = ix.clamp(0, width as isize - 1) as usize;
        let z = iz.clamp(0, depth as isize - 1) as usize;
        heights[z * width + x]
    };
    for iz in 0..depth {
        for ix in 0..width {
            // Central-difference normal of the height surface.
            let dx = (h(ix as isize + 1, iz as isize) - h(ix as isize - 1, iz as isize)) / (2.0 * cell);
            let dz = (h(ix as isize, iz as isize + 1) - h(ix as isize, iz as isize - 1)) / (2.0 * cell);
            let n = [-dx, 1.0, -dz];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            verts.push(Vertex {
                pos: [ix as f32 * cell, heights[iz * width + ix], iz as f32 * cell],
                color,
                normal: [n[0] / len, n[1] / len, n[2] / len], alpha: 1.0 , uv: [0.0, 0.0] });
        }
    }
    let mut idx = Vec::with_capacity((width - 1) * (depth - 1) * 6);
    for iz in 0..depth - 1 {
        for ix in 0..width - 1 {
            let a = (iz * width + ix) as u32;
            let b = a + 1;
            let c = a + width as u32;
            let d = c + 1;
            idx.extend([a, c, b, b, c, d]);
        }
    }
    (verts, idx)
}

/// Column-major perspective projection (Vulkan depth 0..1).
pub fn perspective(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (fov_y_rad / 2.0).tan();
    [
        f / aspect, 0.0, 0.0, 0.0,
        0.0, -f, 0.0, 0.0,
        0.0, 0.0, far / (near - far), -1.0,
        0.0, 0.0, near * far / (near - far), 0.0,
    ]
}

/// Column-major look-at view matrix (right-handed, Y-up).
pub fn look_at(eye: [f32; 3], center: [f32; 3], up: [f32; 3]) -> [f32; 16] {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let norm = |a: [f32; 3]| {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        [a[0] / l, a[1] / l, a[2] / l]
    };
    let f = norm(sub(center, eye));
    let s = norm(cross(f, up));
    let u = cross(s, f);
    [
        s[0], u[0], -f[0], 0.0,
        s[1], u[1], -f[1], 0.0,
        s[2], u[2], -f[2], 0.0,
        -dot(s, eye), -dot(u, eye), dot(f, eye), 1.0,
    ]
}

/// Column-major orthographic projection for a right-handed view looking
/// down −Z (Vulkan depth 0..1, no Y flip; used for light passes where the
/// same matrix renders and samples).
pub fn ortho(half_extent: f32, near: f32, far: f32) -> [f32; 16] {
    let h = half_extent.max(1e-3);
    [
        1.0 / h, 0.0, 0.0, 0.0,
        0.0, 1.0 / h, 0.0, 0.0,
        0.0, 0.0, -1.0 / (far - near), 0.0,
        0.0, 0.0, -near / (far - near), 1.0,
    ]
}

/// Column-major matrix product `a * b`.
pub fn mat_mul(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + row] * b[col * 4 + k];
            }
            out[col * 4 + row] = s;
        }
    }
    out
}

/// Conservative frustum test for an AABB against a combined MVP
/// (column-major, same convention as the shaders).
///
/// Extracts the six clip planes (row3 ± row0/row1, row2 for near, row3 −
/// row2 for far) and rejects the box only when its most positive corner
/// lies outside a plane. The near plane uses row2, which is correct for
/// Vulkan's 0..1 depth and conservative for the −1..1 convention. The
/// test never rejects a box that is at least partially visible.
pub fn aabb_visible(mvp: &[f32; 16], min: [f32; 3], max: [f32; 3]) -> bool {
    let m = mvp;
    let row = |i: usize| [m[i], m[4 + i], m[8 + i], m[12 + i]];
    let (r0, r1, r2, r3) = (row(0), row(1), row(2), row(3));
    let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
    let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
    let planes = [
        add(r3, r0), // left
        sub(r3, r0), // right
        add(r3, r1), // bottom
        sub(r3, r1), // top
        r2,          // near (0..1 depth; conservative for -1..1)
        sub(r3, r2), // far
    ];
    for p in planes {
        let x = if p[0] >= 0.0 { max[0] } else { min[0] };
        let y = if p[1] >= 0.0 { max[1] } else { min[1] };
        let z = if p[2] >= 0.0 { max[2] } else { min[2] };
        if p[0] * x + p[1] * y + p[2] * z + p[3] < 0.0 {
            return false;
        }
    }
    true
}

/// Render indexed colored triangles offscreen with a depth buffer and
/// return RGBA8 pixels (background = clear color).
pub fn offscreen_render(
    vertices: &[Vertex],
    indices: &[u32],
    mvp: [f32; 16],
    width: u32,
    height: u32,
    clear: [f32; 4],
) -> Result<Vec<u8>, String> {
    render_impl(vertices, indices, indices.len() as u32, mvp, None, width, height, clear, true, None)
}

/// Render two index ranges with two different material textures in one
/// pass: the first range samples the procedural checker, the second a
/// 1×1 RGBA material. Used to read back that per-material draws bind
/// the right texture.
#[allow(clippy::too_many_arguments)]
pub fn offscreen_render_two_materials(
    vertices: &[Vertex],
    indices: &[u32],
    extra_vertices: &[Vertex],
    extra_indices: &[u32],
    extra_rgba: [u8; 4],
    mvp: [f32; 16],
    width: u32,
    height: u32,
    clear: [f32; 4],
) -> Result<Vec<u8>, String> {
    render_impl(
        vertices,
        indices,
        indices.len() as u32,
        mvp,
        None,
        width,
        height,
        clear,
        true,
        Some((extra_vertices, extra_indices, extra_rgba)),
    )
}

/// Like [`offscreen_render`] but draws with the translucent pipeline:
/// alpha blending on, depth test on, depth write OFF. Fragments blend
/// over what was already drawn but do not occlude later fragments.
pub fn offscreen_render_transparent(
    vertices: &[Vertex],
    indices: &[u32],
    mvp: [f32; 16],
    width: u32,
    height: u32,
    clear: [f32; 4],
) -> Result<Vec<u8>, String> {
    render_impl(vertices, indices, indices.len() as u32, mvp, None, width, height, clear, false, None)
}

/// Shadowed render: a depth-only light pass over ALL indices runs first
/// (into a 512² shadow map), then the main pass draws the first
/// `main_index_count` indices with shadow sampling. Callers put an
/// occluder's indices after the terrain's to see it only in the shadow.
pub fn offscreen_render_shadowed(
    vertices: &[Vertex],
    indices: &[u32],
    main_index_count: u32,
    mvp: [f32; 16],
    light_mvp: [f32; 16],
    width: u32,
    height: u32,
    clear: [f32; 4],
) -> Result<Vec<u8>, String> {
    render_impl(vertices, indices, main_index_count, mvp, Some(light_mvp), width, height, clear, true, None)
}

/// Matrix mapping everything out of the shadow frustum (z=2 plane), used
/// when no light pass transform is supplied.
const NO_SHADOW: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0,
    0.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 1.0, 0.0,
    0.0, 0.0, 2.0, 1.0,
];

fn render_impl(
    vertices: &[Vertex],
    indices: &[u32],
    main_index_count: u32,
    mvp: [f32; 16],
    light_mvp: Option<[f32; 16]>,
    width: u32,
    height: u32,
    clear: [f32; 4],
    depth_write: bool,
    extra: Option<(&[Vertex], &[u32], [u8; 4])>,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 || vertices.is_empty() || indices.is_empty() {
        return Err("empty render input".to_string());
    }
    let ctx = super::init()?;
    let instance = ctx.instance();
    let phys = ctx.physical_device();
    let qf = ctx.graphics_queue_family(None).ok_or("no graphics queue family")?;
    let priorities = [1.0f32];
    let qinfo = [vk::DeviceQueueCreateInfo::default().queue_family_index(qf).queue_priorities(&priorities)];
    let dinfo = vk::DeviceCreateInfo::default().queue_create_infos(&qinfo);
    // SAFETY: valid creation parameters.
    let device = unsafe { instance.create_device(phys, &dinfo, None) }.map_err(|e| format!("device: {e}"))?;
    let queue = unsafe { device.get_device_queue(qf, 0) };

    let result = (|| -> Result<Vec<u8>, String> {
        let color_fmt = vk::Format::R8G8B8A8_UNORM;
        let depth_fmt = vk::Format::D32_SFLOAT;
        const SHADOW: u32 = 512;
        // Color + depth targets.
        let color_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(color_fmt)
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        // SAFETY: valid create info.
        let color_img = unsafe { device.create_image(&color_info, None) }.map_err(|e| format!("color image: {e}"))?;
        let depth_info = color_info.format(depth_fmt).usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT);
        let depth_img = unsafe { device.create_image(&depth_info, None) }.map_err(|e| format!("depth image: {e}"))?;
        let color_mem = bind_image(&device, instance, phys, color_img, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        let depth_mem = bind_image(&device, instance, phys, depth_img, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        let color_view = image_view(&device, color_img, color_fmt, vk::ImageAspectFlags::COLOR)?;
        let depth_view = image_view(&device, depth_img, depth_fmt, vk::ImageAspectFlags::DEPTH)?;

        // Shadow map (depth, sampled) + comparison sampler.
        let (shadow_img, shadow_mem, shadow_view, cmp_sampler) =
            create_shadow_map(&device, instance, phys, SHADOW)?;

        // Main render pass: color -> transfer src, depth.
        let main_attachments = [
            vk::AttachmentDescription::default()
                .format(color_fmt)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL),
            vk::AttachmentDescription::default()
                .format(depth_fmt)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
        ];
        let main_color_ref = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let main_depth_ref = vk::AttachmentReference::default()
            .attachment(1)
            .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        let main_subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&main_color_ref)
            .depth_stencil_attachment(&main_depth_ref)];
        let main_dep = [vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)];
        // SAFETY: valid render pass description.
        let render_pass = unsafe {
            device.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&main_attachments)
                    .subpasses(&main_subpass)
                    .dependencies(&main_dep),
                None,
            )
        }
        .map_err(|e| format!("render pass: {e}"))?;
        let fb_atts = [color_view, depth_view];
        let framebuffer = unsafe {
            device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(render_pass)
                    .attachments(&fb_atts)
                    .width(width)
                    .height(height)
                    .layers(1),
                None,
            )
        }
        .map_err(|e| format!("framebuffer: {e}"))?;

        // Shadow render pass: depth only, ends read-only for sampling.
        let shadow_pass = create_shadow_render_pass(&device)?;
        let shadow_fb = unsafe {
            device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(shadow_pass)
                    .attachments(std::slice::from_ref(&shadow_view))
                    .width(SHADOW)
                    .height(SHADOW)
                    .layers(1),
                None,
            )
        }
        .map_err(|e| format!("shadow fb: {e}"))?;

        // Geometry and uniform buffers (uniform = mvp + light_mvp).
        // The optional second material layer shares the buffers; its
        // indices are appended after the first range.
        let mut all_vertices = vertices.to_vec();
        let mut all_indices: Vec<u32> = indices.to_vec();
        let extra_first_index = all_indices.len() as u32;
        if let Some((ev, ei, _)) = extra {
            let base = all_vertices.len() as u32;
            all_vertices.extend_from_slice(ev);
            all_indices.extend(ei.iter().map(|i| i + base));
        }
        let vbytes = vertex_bytes(&all_vertices);
        let ibytes: Vec<u8> = all_indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let lm = light_mvp.unwrap_or(NO_SHADOW);
        let mbytes: Vec<u8> = mvp.iter().chain(lm.iter()).flat_map(|f| f.to_le_bytes()).collect();
        let (vbuf, vmem) = upload_buffer(&device, instance, phys, &vbytes, vk::BufferUsageFlags::VERTEX_BUFFER)?;
        let (ibuf, imem) = upload_buffer(&device, instance, phys, &ibytes, vk::BufferUsageFlags::INDEX_BUFFER)?;
        let (ubuf, umem) = upload_buffer(&device, instance, phys, &mbytes, vk::BufferUsageFlags::UNIFORM_BUFFER)?;
        let (pipeline, pll, dsl) =
            create_grid_pipeline_impl(&device, render_pass, width, height, false, depth_write)?;
        let (tex_img, tex_mem, tex_view, sampler) =
            create_checker_texture(&device, instance, phys, queue, qf)?;
        let (dpool, dset) = create_uniform_set(&device, dsl, ubuf, 128, tex_view, sampler, shadow_view, cmp_sampler)?;
        // Optional second material: its own 1x1 texture and descriptor set.
        let (extra_tex, extra_dpool, extra_dset) = match extra {
            Some((_, _, rgba)) => {
                let (img, mem, view, samp) =
                    create_rgba_texture(&device, instance, phys, queue, qf, 1, 1, &rgba)?;
                let (pool, set) =
                    create_uniform_set(&device, dsl, ubuf, 128, view, samp, shadow_view, cmp_sampler)?;
                (Some((img, mem, view, samp)), Some(pool), Some(set))
            }
            None => (None, None, None),
        };

        // Light pipeline: vertex-only stage over the shadow pass.
        let light_binding = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX)];
        let light_dsl = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&light_binding),
                None,
            )
        }
        .map_err(|e| format!("light dsl: {e}"))?;
        let light_pll = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(std::slice::from_ref(&light_dsl)),
                None,
            )
        }
        .map_err(|e| format!("light pll: {e}"))?;
        let light_pipeline = create_light_pipeline(&device, shadow_pass, SHADOW, light_pll)?;
        let light_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .pool_sizes(&[vk::DescriptorPoolSize::default()
                        .ty(vk::DescriptorType::UNIFORM_BUFFER)
                        .descriptor_count(1)])
                    .max_sets(1),
                None,
            )
        }
        .map_err(|e| format!("light pool: {e}"))?;
        let light_set = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(light_pool)
                    .set_layouts(std::slice::from_ref(&light_dsl)),
            )
        }
        .map_err(|e| format!("light set: {e}"))?[0];
        // The shader's uniform block is the full struct (both matrices):
        // bind the whole 128-byte range, not just the light matrix.
        let light_ubuf_info = [vk::DescriptorBufferInfo::default().buffer(ubuf).offset(0).range(128)];
        let light_write = [vk::WriteDescriptorSet::default()
            .dst_set(light_set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(&light_ubuf_info)];
        unsafe { device.update_descriptor_sets(&light_write, &[]) };

        // Command pool/buffer.
        let pool = unsafe {
            device.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(qf),
                None,
            )
        }
        .map_err(|e| format!("pool: {e}"))?;
        let cmd = unsafe {
            device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
        }
        .map_err(|e| format!("cmd: {e}"))?[0];

        let readback_info = vk::BufferCreateInfo::default()
            .size((width * height * 4) as u64)
            .usage(vk::BufferUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let rbuf = unsafe { device.create_buffer(&readback_info, None) }.map_err(|e| format!("rbuf: {e}"))?;
        let rmem = bind_buffer_memory(&device, instance, phys, rbuf, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?;
        let rreq = unsafe { device.get_buffer_memory_requirements(rbuf) };
        let debug_shadow = std::env::var_os("CRYOXIDE_SHADOW_DEBUG").is_some();
        let dbg_info = vk::BufferCreateInfo::default()
            .size((SHADOW * SHADOW * 4) as u64)
            .usage(vk::BufferUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let dbg_buf = if debug_shadow {
            unsafe { device.create_buffer(&dbg_info, None) }.map_err(|e| format!("dbg: {e}"))?
        } else {
            vk::Buffer::null()
        };
        let dbg_mem = if debug_shadow {
            bind_buffer_memory(&device, instance, phys, dbg_buf, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT)?
        } else {
            vk::DeviceMemory::null()
        };

        let out = unsafe {
            device
                .begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(|e| format!("begin: {e}"))?;
            // --- light pass ---
            let light_clears = [vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } }];
            let light_begin = vk::RenderPassBeginInfo::default()
                .render_pass(shadow_pass)
                .framebuffer(shadow_fb)
                .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: SHADOW, height: SHADOW } })
                .clear_values(&light_clears);
            let lvp = [vk::Viewport { x: 0.0, y: 0.0, width: SHADOW as f32, height: SHADOW as f32, min_depth: 0.0, max_depth: 1.0 }];
            let lsc = [vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: SHADOW, height: SHADOW } }];
            device.cmd_begin_render_pass(cmd, &light_begin, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, light_pipeline);
            device.cmd_set_viewport(cmd, 0, &lvp);
            device.cmd_set_scissor(cmd, 0, &lsc);
            device.cmd_bind_vertex_buffers(cmd, 0, &[vbuf], &[0]);
            device.cmd_bind_index_buffer(cmd, ibuf, 0, vk::IndexType::UINT32);
            device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, light_pll, 0, &[light_set], &[]);
            device.cmd_draw_indexed(cmd, indices.len() as u32, 1, 0, 0, 0);
            device.cmd_end_render_pass(cmd);
            // depth write -> shader read
            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
            // --- main pass ---
            let clears = [
                vk::ClearValue { color: vk::ClearColorValue { float32: clear } },
                vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } },
            ];
            let rp_begin = vk::RenderPassBeginInfo::default()
                .render_pass(render_pass)
                .framebuffer(framebuffer)
                .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width, height } })
                .clear_values(&clears);
            device.cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
            device.cmd_bind_vertex_buffers(cmd, 0, &[vbuf], &[0]);
            device.cmd_bind_index_buffer(cmd, ibuf, 0, vk::IndexType::UINT32);
            device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, pll, 0, &[dset], &[]);
            device.cmd_draw_indexed(cmd, main_index_count, 1, 0, 0, 0);
            if let (Some(set), Some((_, ei, _))) = (extra_dset, extra) {
                device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, pll, 0, &[set], &[]);
                device.cmd_draw_indexed(cmd, ei.len() as u32, 1, extra_first_index, 0, 0);
            }
            device.cmd_end_render_pass(cmd);
            let region = vk::BufferImageCopy::default()
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_extent(vk::Extent3D { width, height, depth: 1 });
            device.cmd_copy_image_to_buffer(
                cmd,
                color_img,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                rbuf,
                std::slice::from_ref(&region),
            );
            // Debug: copy the shadow map for min/max inspection.
            if std::env::var_os("CRYOXIDE_SHADOW_DEBUG").is_some() {
                let to_src = vk::ImageMemoryBarrier::default()
                    .old_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)
                    .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(shadow_img)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::DEPTH,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .src_access_mask(vk::AccessFlags::SHADER_READ)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
                device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[to_src],
                );
                let sregion = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::DEPTH,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D { width: SHADOW, height: SHADOW, depth: 1 });
                device.cmd_copy_image_to_buffer(
                    cmd,
                    shadow_img,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    dbg_buf,
                    std::slice::from_ref(&sregion),
                );
            }
            device.end_command_buffer(cmd).map_err(|e| format!("end: {e}"))?;
            let cmd_bufs = [cmd];
            let submit = vk::SubmitInfo::default().command_buffers(&cmd_bufs);
            let fence = device.create_fence(&vk::FenceCreateInfo::default(), None).map_err(|e| format!("fence: {e}"))?;
            device.queue_submit(queue, &[submit], fence).map_err(|e| format!("submit: {e}"))?;
            device.wait_for_fences(&[fence], true, u64::MAX).map_err(|e| format!("wait: {e}"))?;
            let ptr = device.map_memory(rmem, 0, rreq.size, vk::MemoryMapFlags::empty()).map_err(|e| format!("map: {e}"))?;
            let out = std::slice::from_raw_parts(ptr as *const u8, (width * height * 4) as usize).to_vec();
            device.unmap_memory(rmem);
            if debug_shadow {
                let dreq = device.get_buffer_memory_requirements(dbg_buf);
                let ptr = device.map_memory(dbg_mem, 0, dreq.size, vk::MemoryMapFlags::empty()).map_err(|e| format!("dmap: {e}"))?;
                let depths = std::slice::from_raw_parts(ptr as *const f32, (SHADOW * SHADOW) as usize);
                let min = depths.iter().cloned().fold(f32::INFINITY, f32::min);
                let max = depths.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                let ones = depths.iter().filter(|&&d| d >= 1.0).count();
                eprintln!("shadow map: min={min:.4} max={max:.4} ones={ones}/{}", SHADOW * SHADOW);
                device.unmap_memory(dbg_mem);
            }
            device.destroy_fence(fence, None);
            out
        };

        // SAFETY: queue idle after fence wait; destroy in reverse order.
        unsafe {
            if debug_shadow {
                device.destroy_buffer(dbg_buf, None);
                device.free_memory(dbg_mem, None);
            }
            device.destroy_command_pool(pool, None);
            device.destroy_buffer(rbuf, None);
            device.free_memory(rmem, None);
            device.destroy_descriptor_pool(light_pool, None);
            device.destroy_pipeline(light_pipeline, None);
            device.destroy_pipeline_layout(light_pll, None);
            device.destroy_descriptor_set_layout(light_dsl, None);
            if let Some(pool) = extra_dpool {
                device.destroy_descriptor_pool(pool, None);
            }
            device.destroy_descriptor_pool(dpool, None);
            device.destroy_pipeline(pipeline, None);
            device.destroy_pipeline_layout(pll, None);
            device.destroy_descriptor_set_layout(dsl, None);
            if let Some((img, mem, view, samp)) = extra_tex {
                device.destroy_sampler(samp, None);
                device.destroy_image_view(view, None);
                device.destroy_image(img, None);
                device.free_memory(mem, None);
            }
            device.destroy_sampler(sampler, None);
            device.destroy_sampler(cmp_sampler, None);
            device.destroy_image_view(tex_view, None);
            device.destroy_image(tex_img, None);
            device.free_memory(tex_mem, None);
            device.destroy_image_view(shadow_view, None);
            device.destroy_image(shadow_img, None);
            device.free_memory(shadow_mem, None);
            device.destroy_buffer(vbuf, None);
            device.destroy_buffer(ibuf, None);
            device.destroy_buffer(ubuf, None);
            device.free_memory(vmem, None);
            device.free_memory(imem, None);
            device.free_memory(umem, None);
            device.destroy_framebuffer(framebuffer, None);
            device.destroy_framebuffer(shadow_fb, None);
            device.destroy_render_pass(render_pass, None);
            device.destroy_render_pass(shadow_pass, None);
            device.destroy_image_view(color_view, None);
            device.destroy_image_view(depth_view, None);
            device.destroy_image(color_img, None);
            device.destroy_image(depth_img, None);
            device.free_memory(color_mem, None);
            device.free_memory(depth_mem, None);
        }
        Ok(out)
    })();
    // SAFETY: all child objects destroyed (or creation failed and the handles leak).
    unsafe { device.destroy_device(None) };
    result
}

/// Procedural 64×64 checker texture (8-pixel squares, two gray levels)
/// uploaded to a sampled image with a linear repeat sampler. The
/// terrain material samples it in world XZ, so renders show the
/// checker modulated by the vertex color.
pub(crate) fn create_checker_texture(
    device: &ash::Device,
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
    queue: vk::Queue,
    queue_family: u32,
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView, vk::Sampler), String> {
    const N: u32 = 64;
    let mut pixels = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let on = ((x / 8) + (y / 8)) % 2 == 0;
            let v = if on { 220u8 } else { 120u8 };
            let o = ((y * N + x) * 4) as usize;
            pixels[o..o + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    create_rgba_texture(device, instance, phys, queue, queue_family, N, N, &pixels)
}

/// Upload an RGBA8 image as a sampled texture with a linear repeat
/// sampler (e.g. a decoded DDS diffuse map).
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_rgba_texture(
    device: &ash::Device,
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
    queue: vk::Queue,
    queue_family: u32,
    width: u32,
    height: u32,
    pixels: &[u8],
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView, vk::Sampler), String> {
    if width == 0 || height == 0 || pixels.len() != (width as usize) * (height as usize) * 4 {
        return Err(format!("bad RGBA texture {}x{} ({} bytes)", width, height, pixels.len()));
    }
    let (n_w, n_h) = (width, height);
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .extent(vk::Extent3D { width: n_w, height: n_h, depth: 1 })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    // SAFETY: valid image parameters.
    let image = unsafe { device.create_image(&info, None) }.map_err(|e| format!("tex image: {e}"))?;
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mt = super::find_memory_type(instance, phys, req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)
        .ok_or("no texture memory")?;
    let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(mt);
    let mem = unsafe { device.allocate_memory(&alloc, None) }.map_err(|e| format!("tex mem: {e}"))?;
    unsafe { device.bind_image_memory(image, mem, 0) }.map_err(|e| format!("tex bind: {e}"))?;
    let (staging, staging_mem) =
        upload_buffer(device, instance, phys, pixels, vk::BufferUsageFlags::TRANSFER_SRC)?;
    let pool_info = vk::CommandPoolCreateInfo::default().queue_family_index(queue_family);
    let pool = unsafe { device.create_command_pool(&pool_info, None) }.map_err(|e| format!("tex pool: {e}"))?;
    let cb_alloc = vk::CommandBufferAllocateInfo::default()
        .command_pool(pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);
    let cb = unsafe { device.allocate_command_buffers(&cb_alloc) }.map_err(|e| format!("tex cb: {e}"))?[0];
    // SAFETY: one-shot upload with explicit layout transitions.
    unsafe {
        device
            .begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
            .map_err(|e| format!("tex begin: {e}"))?;
        let to_dst = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
        device.cmd_pipeline_barrier(
            cb,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_dst],
        );
        let region = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D { width: n_w, height: n_h, depth: 1 });
        device.cmd_copy_buffer_to_image(
            cb,
            staging,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[region],
        );
        let to_shader = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        device.cmd_pipeline_barrier(
            cb,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_shader],
        );
        device.end_command_buffer(cb).map_err(|e| format!("tex end: {e}"))?;
        let cmds = [cb];
        let submit = vk::SubmitInfo::default().command_buffers(&cmds);
        device.queue_submit(queue, &[submit], vk::Fence::null()).map_err(|e| format!("tex submit: {e}"))?;
        device.queue_wait_idle(queue).map_err(|e| format!("tex idle: {e}"))?;
        device.destroy_command_pool(pool, None);
        device.destroy_buffer(staging, None);
        device.free_memory(staging_mem, None);
    }
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    // SAFETY: valid view parameters.
    let view = unsafe { device.create_image_view(&view_info, None) }.map_err(|e| format!("tex view: {e}"))?;
    let sampler_info = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .address_mode_u(vk::SamplerAddressMode::REPEAT)
        .address_mode_v(vk::SamplerAddressMode::REPEAT)
        .address_mode_w(vk::SamplerAddressMode::REPEAT);
    // SAFETY: valid sampler parameters.
    let sampler = unsafe { device.create_sampler(&sampler_info, None) }.map_err(|e| format!("sampler: {e}"))?;
    Ok((image, mem, view, sampler))
}

fn bind_image(
    device: &ash::Device,
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
    image: vk::Image,
    props: vk::MemoryPropertyFlags,
) -> Result<vk::DeviceMemory, String> {
    // SAFETY: image belongs to the device.
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mt = super::find_memory_type(instance, phys, req.memory_type_bits, props).ok_or("no memory type")?;
    let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(mt);
    // SAFETY: valid allocation parameters.
    let mem = unsafe { device.allocate_memory(&alloc, None) }.map_err(|e| format!("alloc: {e}"))?;
    unsafe { device.bind_image_memory(image, mem, 0) }.map_err(|e| format!("bind: {e}"))?;
    Ok(mem)
}

fn bind_buffer_memory(
    device: &ash::Device,
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
    buffer: vk::Buffer,
    props: vk::MemoryPropertyFlags,
) -> Result<vk::DeviceMemory, String> {
    // SAFETY: buffer belongs to the device.
    let req = unsafe { device.get_buffer_memory_requirements(buffer) };
    let mt = super::find_memory_type(instance, phys, req.memory_type_bits, props).ok_or("no memory type")?;
    let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(mt);
    // SAFETY: valid allocation parameters.
    let mem = unsafe { device.allocate_memory(&alloc, None) }.map_err(|e| format!("alloc: {e}"))?;
    unsafe { device.bind_buffer_memory(buffer, mem, 0) }.map_err(|e| format!("bind: {e}"))?;
    Ok(mem)
}

fn image_view(
    device: &ash::Device,
    image: vk::Image,
    format: vk::Format,
    aspect: vk::ImageAspectFlags,
) -> Result<vk::ImageView, String> {
    let info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: aspect,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    // SAFETY: valid view parameters.
    unsafe { device.create_image_view(&info, None) }.map_err(|e| format!("view: {e}"))
}

/// Depth-only shadow map + comparison sampler.
pub(crate) fn create_shadow_map(
    device: &ash::Device,
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
    size: u32,
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView, vk::Sampler), String> {
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk::Format::D32_SFLOAT)
        .extent(vk::Extent3D { width: size, height: size, depth: 1 })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    // SAFETY: valid create info.
    let image = unsafe { device.create_image(&info, None) }.map_err(|e| format!("shadow image: {e}"))?;
    let mem = bind_image(device, instance, phys, image, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
    let view = image_view(device, image, vk::Format::D32_SFLOAT, vk::ImageAspectFlags::DEPTH)?;
    // SAFETY: valid sampler parameters.
    let sampler = unsafe {
        device.create_sampler(
            &vk::SamplerCreateInfo::default()
                .mag_filter(vk::Filter::LINEAR)
                .min_filter(vk::Filter::LINEAR)
                .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .compare_enable(true)
                .compare_op(vk::CompareOp::LESS_OR_EQUAL),
            None,
        )
    }
    .map_err(|e| format!("cmp sampler: {e}"))?;
    Ok((image, mem, view, sampler))
}

/// Depth-only render pass ending in `DEPTH_STENCIL_READ_ONLY_OPTIMAL`,
/// shared by the offscreen renderer and the window presenter.
pub(crate) fn create_shadow_render_pass(device: &ash::Device) -> Result<vk::RenderPass, String> {
    let attach = [vk::AttachmentDescription::default()
        .format(vk::Format::D32_SFLOAT)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let depth_ref = vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .depth_stencil_attachment(&depth_ref)];
    let dep = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
        .dst_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
        .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)];
    // SAFETY: valid render pass description.
    unsafe {
        device.create_render_pass(
            &vk::RenderPassCreateInfo::default()
                .attachments(&attach)
                .subpasses(&subpass)
                .dependencies(&dep),
            None,
        )
    }
    .map_err(|e| format!("shadow pass: {e}"))
}

/// Vertex-only depth pipeline for the light pass (dynamic viewport).
pub(crate) fn create_light_pipeline(
    device: &ash::Device,
    shadow_pass: vk::RenderPass,
    size: u32,
    pll: vk::PipelineLayout,
) -> Result<vk::Pipeline, String> {
    let spv = compile_shader()?;
    let module_info = vk::ShaderModuleCreateInfo::default().code(&spv);
    // SAFETY: valid SPIR-V words.
    let module = unsafe { device.create_shader_module(&module_info, None) }.map_err(|e| format!("module: {e}"))?;
    let entry = std::ffi::CString::new("vs_light").unwrap();
    let stages = [vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::VERTEX)
        .module(module)
        .name(&entry)];
    let bindings = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(48)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attrs = [vk::VertexInputAttributeDescription::default()
        .location(0)
        .binding(0)
        .format(vk::Format::R32G32B32_SFLOAT)
        .offset(0)];
    let vinput = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0)
        .depth_bias_enable(true)
        .depth_bias_constant_factor(1.0)
        .depth_bias_slope_factor(1.0);
    let msaa = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth_state = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
    let blend = vk::PipelineColorBlendStateCreateInfo::default();
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);
    let gp_info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vinput)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&raster)
        .multisample_state(&msaa)
        .depth_stencil_state(&depth_state)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .layout(pll)
        .render_pass(shadow_pass)
        .subpass(0);
    // SAFETY: all referenced objects are alive.
    let pipeline = unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[gp_info], None) }
        .map_err(|(_, e)| format!("light pipeline: {e}"))?[0];
    // SAFETY: module referenced only through the pipeline now.
    unsafe { device.destroy_shader_module(module, None) };
    let _ = size;
    Ok(pipeline)
}

/// Serialized vertex bytes (pos, color, normal as f32 triples).
pub(crate) fn vertex_bytes(vertices: &[Vertex]) -> Vec<u8> {
    vertices
        .iter()
        .flat_map(|v| v.pos.iter().chain(v.color.iter()).chain(v.normal.iter()).chain(std::iter::once(&v.alpha)).chain(v.uv.iter()).flat_map(|f| f.to_le_bytes()))
        .collect()
}

/// Host-visible, coherent buffer holding `bytes`.
pub(crate) fn upload_buffer(
    device: &ash::Device,
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
    bytes: &[u8],
    usage: vk::BufferUsageFlags,
) -> Result<(vk::Buffer, vk::DeviceMemory), String> {
    let info = vk::BufferCreateInfo::default()
        .size(bytes.len() as u64)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    // SAFETY: valid buffer parameters.
    let buf = unsafe { device.create_buffer(&info, None) }.map_err(|e| format!("buffer: {e}"))?;
    // SAFETY: buffer belongs to the device.
    let req = unsafe { device.get_buffer_memory_requirements(buf) };
    let mt = super::find_memory_type(
        instance,
        phys,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )
    .ok_or("no host memory")?;
    let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(mt);
    // SAFETY: valid allocation parameters.
    let mem = unsafe { device.allocate_memory(&alloc, None) }.map_err(|e| format!("alloc: {e}"))?;
    unsafe {
        device.bind_buffer_memory(buf, mem, 0).map_err(|e| format!("bind: {e}"))?;
        let ptr = device
            .map_memory(mem, 0, req.size, vk::MemoryMapFlags::empty())
            .map_err(|e| format!("map: {e}"))?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        device.unmap_memory(mem);
    }
    Ok((buf, mem))
}

/// Uniform-buffer descriptor set for binding 0 of `dsl`.
pub(crate) fn create_uniform_set(
    device: &ash::Device,
    dsl: vk::DescriptorSetLayout,
    ubuf: vk::Buffer,
    range: u64,
    tex_view: vk::ImageView,
    sampler: vk::Sampler,
    shadow_view: vk::ImageView,
    shadow_sampler: vk::Sampler,
) -> Result<(vk::DescriptorPool, vk::DescriptorSet), String> {
    let pool_sizes = [
        vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1),
        vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::SAMPLED_IMAGE)
            .descriptor_count(2),
        vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::SAMPLER)
            .descriptor_count(2),
    ];
    let pool_info = vk::DescriptorPoolCreateInfo::default().pool_sizes(&pool_sizes).max_sets(1);
    // SAFETY: valid pool parameters.
    let dpool = unsafe { device.create_descriptor_pool(&pool_info, None) }.map_err(|e| format!("pool: {e}"))?;
    let set_alloc = vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(dpool)
        .set_layouts(std::slice::from_ref(&dsl));
    // SAFETY: pool/layout valid.
    let dset = unsafe { device.allocate_descriptor_sets(&set_alloc) }.map_err(|e| format!("set: {e}"))?[0];
    let ubuf_info = [vk::DescriptorBufferInfo::default().buffer(ubuf).offset(0).range(range)];
    let img_info = [vk::DescriptorImageInfo::default().image_view(tex_view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let samp_info = [vk::DescriptorImageInfo::default().sampler(sampler)];
    let shadow_img_info = [vk::DescriptorImageInfo::default()
        .image_view(shadow_view)
        .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let shadow_samp_info = [vk::DescriptorImageInfo::default().sampler(shadow_sampler)];
    let write = [
        vk::WriteDescriptorSet::default()
            .dst_set(dset)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .buffer_info(&ubuf_info),
        vk::WriteDescriptorSet::default()
            .dst_set(dset)
            .dst_binding(1)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&img_info),
        vk::WriteDescriptorSet::default()
            .dst_set(dset)
            .dst_binding(2)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .image_info(&samp_info),
        vk::WriteDescriptorSet::default()
            .dst_set(dset)
            .dst_binding(3)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&shadow_img_info),
        vk::WriteDescriptorSet::default()
            .dst_set(dset)
            .dst_binding(4)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .image_info(&shadow_samp_info),
    ];
    // SAFETY: set, buffer, view and sampler are valid.
    unsafe { device.update_descriptor_sets(&write, &[]) };
    Ok((dpool, dset))
}

/// Grid pipeline (vertex-colored triangles) for a render pass with an
/// R8G8B8A8_UNORM-or-similar color attachment and a D32 depth
/// attachment. Returns (pipeline, layout, set layout).
pub(crate) fn create_grid_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    width: u32,
    height: u32,
) -> Result<(vk::Pipeline, vk::PipelineLayout, vk::DescriptorSetLayout), String> {
    create_grid_pipeline_impl(device, render_pass, width, height, false, true)
}

/// Same pipeline with dynamic viewport/scissor (survives swapchain
/// resize; the caller sets them per frame).
pub(crate) fn create_grid_pipeline_dynamic(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    width: u32,
    height: u32,
) -> Result<(vk::Pipeline, vk::PipelineLayout, vk::DescriptorSetLayout), String> {
    create_grid_pipeline_impl(device, render_pass, width, height, true, true)
}

/// Dynamic-viewport alpha-blended variant that does NOT write depth,
/// for translucent geometry drawn after the opaque pass. Depth testing
/// stays enabled so opaque geometry still occludes it.
pub(crate) fn create_grid_pipeline_dynamic_transparent(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    width: u32,
    height: u32,
) -> Result<(vk::Pipeline, vk::PipelineLayout, vk::DescriptorSetLayout), String> {
    create_grid_pipeline_impl(device, render_pass, width, height, true, false)
}

fn create_grid_pipeline_impl(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    width: u32,
    height: u32,
    dynamic_viewport: bool,
    depth_write: bool,
) -> Result<(vk::Pipeline, vk::PipelineLayout, vk::DescriptorSetLayout), String> {
    let spv = compile_shader()?;
    let make_module = |spv: &[u32]| -> Result<vk::ShaderModule, String> {
        let info = vk::ShaderModuleCreateInfo::default().code(spv);
        // SAFETY: valid SPIR-V words.
        unsafe { device.create_shader_module(&info, None) }.map_err(|e| format!("module: {e}"))
    };
    let vs_mod = make_module(&spv)?;
    let fs_mod = make_module(&spv)?;
    let entry_vs = std::ffi::CString::new("vs").unwrap();
    let entry_fs = std::ffi::CString::new("fs").unwrap();
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vs_mod)
            .name(&entry_vs),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fs_mod)
            .name(&entry_fs),
    ];
    let bindings = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(48)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .binding(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .binding(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .binding(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(24),
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .binding(0)
            .format(vk::Format::R32_SFLOAT)
            .offset(36),
        vk::VertexInputAttributeDescription::default()
            .location(4)
            .binding(0)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(40),
    ];
    let vinput = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport = [vk::Viewport {
        x: 0.0,
        y: 0.0,
        width: width as f32,
        height: height as f32,
        min_depth: 0.0,
        max_depth: 1.0,
    }];
    let scissor = [vk::Rect2D {
        offset: vk::Offset2D::default(),
        extent: vk::Extent2D { width, height },
    }];
    let vp = if dynamic_viewport {
        vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1)
    } else {
        vk::PipelineViewportStateCreateInfo::default().viewports(&viewport).scissors(&scissor)
    };
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let msaa = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth_state = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(depth_write)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
    let blend_attach = [vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ZERO)
        .alpha_blend_op(vk::BlendOp::ADD)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attach);
    let binding = [
        vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX),
        vk::DescriptorSetLayoutBinding::default()
            .binding(1)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        vk::DescriptorSetLayoutBinding::default()
            .binding(2)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        vk::DescriptorSetLayoutBinding::default()
            .binding(3)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        vk::DescriptorSetLayoutBinding::default()
            .binding(4)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT),
    ];
    let dsl_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&binding);
    // SAFETY: valid descriptor layout.
    let dsl = unsafe { device.create_descriptor_set_layout(&dsl_info, None) }.map_err(|e| format!("dsl: {e}"))?;
    let pll_info = vk::PipelineLayoutCreateInfo::default().set_layouts(std::slice::from_ref(&dsl));
    // SAFETY: valid pipeline layout.
    let pll = unsafe { device.create_pipeline_layout(&pll_info, None) }.map_err(|e| format!("pll: {e}"))?;
    let mut gp_info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vinput)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&raster)
        .multisample_state(&msaa)
        .depth_stencil_state(&depth_state)
        .color_blend_state(&blend)
        .layout(pll)
        .render_pass(render_pass)
        .subpass(0);
    if dynamic_viewport {
        gp_info = gp_info.dynamic_state(&dynamic);
    }
    // SAFETY: all referenced objects are alive.
    let pipeline = unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[gp_info], None) }
        .map_err(|(_, e)| format!("pipeline: {e}"))?[0];
    // SAFETY: modules only referenced through the created pipeline.
    unsafe {
        device.destroy_shader_module(vs_mod, None);
        device.destroy_shader_module(fs_mod, None);
    }
    Ok((pipeline, pll, dsl))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn background(px: &[u8], clear: [f32; 4]) -> bool {
        let want = [
            (clear[0] * 255.0).round() as i32,
            (clear[1] * 255.0).round() as i32,
            (clear[2] * 255.0).round() as i32,
        ];
        (0..3).all(|k| (px[k] as i32 - want[k]).abs() <= 2)
    }

    #[test]
    fn terrain_grid_renders_non_background_pixels() {
        // 9x9 grid with a bump in the middle.
        let mut heights = vec![0.0f32; 81];
        for iz in 0..9 {
            for ix in 0..9 {
                heights[iz * 9 + ix] = if (3..=5).contains(&ix) && (3..=5).contains(&iz) { 6.0 } else { 0.0 };
            }
        }
        let (verts, idx) = grid_mesh(&heights, 9, 9, 1.0, [0.2, 0.8, 0.2]);
        assert_eq!(verts.len(), 81);
        assert_eq!(idx.len(), 8 * 8 * 6);
        let proj = perspective(60f32.to_radians(), 1.0, 0.5, 100.0);
        let view = look_at([4.0, 7.0, 11.0], [4.0, 0.0, 4.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        let clear = [0.05, 0.05, 0.1, 1.0];
        match offscreen_render(&verts, &idx, mvp, 64, 64, clear) {
            Ok(px) => {
                assert_eq!(px.len(), 64 * 64 * 4);
                let total = 64 * 64;
                let bg = px.chunks_exact(4).filter(|p| background(p, clear)).count();
                let terrain = total - bg;
                assert!(terrain > total / 4, "terrain pixels {terrain}/{total}");
                assert!(bg > 0, "some background expected");
                // The terrain material samples the checker texture: the
                // vertex-color ratio (1:4:1 for 0.2/0.8/0.2) is preserved
                // and the checker modulates intensity into >=2 levels.
                let nonbg: Vec<&[u8]> = px.chunks_exact(4).filter(|p| !background(p, clear)).collect();
                let colored = nonbg
                    .iter()
                    .filter(|p| (p[1] as i32 - 4 * (p[0] as i32)).abs() <= 8
                        && (p[0] as i32 - p[2] as i32).abs() <= 8)
                    .count();
                assert_eq!(colored, nonbg.len(), "all non-background pixels keep the grid color ratio");
                let levels: std::collections::BTreeSet<i32> =
                    nonbg.iter().map(|p| p[1] as i32).collect();
                assert!(levels.len() >= 2, "checker texture modulation expected, levels {levels:?}");
            }
            Err(e) => eprintln!("skipping Vulkan render differential: {e}"),
        }
    }

    #[test]
    fn shadow_darkens_terrain_under_occluder() {
        // Terrain grid (flat, slightly bumpy) + an occluder quad above it.
        // The main pass draws only the terrain; the light pass draws both,
        // so the occluder's shadow must darken terrain pixels.
        let mut heights = vec![0.0f32; 81];
        for (i, h) in heights.iter_mut().enumerate() {
            *h = ((i % 9) as f32) * 0.1;
        }
        let (mut verts, mut idx) = grid_mesh(&heights, 9, 9, 1.0, [0.8, 0.8, 0.8]);
        let terrain_index_count = idx.len() as u32;
        // Occluder: a 3x3 quad at y=6 above the grid centre.
        let occ_color = [0.8, 0.8, 0.8];
        let occ_normal = [0.0, 1.0, 0.0];
        let base = verts.len() as u32;
        for (x, z) in [(-1.5f32, -1.5f32), (1.5, -1.5), (1.5, 1.5), (-1.5, 1.5)] {
            verts.push(Vertex { pos: [x + 4.0, 6.0, z + 4.0], color: occ_color, normal: occ_normal, alpha: 1.0 , uv: [0.0, 0.0] });
        }
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        let proj = perspective(60f32.to_radians(), 1.0, 0.5, 100.0);
        let view = look_at([4.0, 9.0, 16.0], [4.0, 0.0, 4.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        let sun_dir = [0.4f32, 0.8, 0.45];
        let eye = [4.0 + sun_dir[0] * 30.0, sun_dir[1] * 30.0, 4.0 + sun_dir[2] * 30.0];
        let light_view = look_at(eye, [4.0, 0.0, 4.0], [0.0, 1.0, 0.0]);
        let light_mvp = mat_mul(ortho(12.0, 0.1, 100.0), light_view);
        let clear = [0.05, 0.05, 0.1, 1.0];
        let baseline = match offscreen_render(&verts[..], &idx[..terrain_index_count as usize], mvp, 64, 64, clear) {
            Ok(px) => px,
            Err(e) => {
                eprintln!("skipping Vulkan shadow differential: {e}");
                return;
            }
        };
        let shadowed = offscreen_render_shadowed(&verts, &idx, terrain_index_count, mvp, light_mvp, 64, 64, clear)
            .expect("shadowed render");
        let mut darkened = 0usize;
        let mut unchanged = 0usize;
        for (a, b) in baseline.chunks_exact(4).zip(shadowed.chunks_exact(4)) {
            let la = a[0] as f32 + a[1] as f32 + a[2] as f32;
            let lb = b[0] as f32 + b[1] as f32 + b[2] as f32;
            if la > 30.0 && lb < la * 0.85 {
                darkened += 1;
            } else if (la - lb).abs() <= 3.0 {
                unchanged += 1;
            }
        }
        assert!(darkened >= 20, "shadowed pixels {darkened}");
        assert!(unchanged > 1000, "unchanged pixels {unchanged}");
    }

    #[test]
    fn alpha_blending_mixes_with_background() {
        let proj = perspective(90f32.to_radians(), 1.0, 0.05, 10.0);
        let view = look_at([0.0, 0.0, 3.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        let quad = |alpha: f32| -> Vec<Vertex> {
            let normal = [0.0, 0.0, 1.0];
            [-1.0f32, 1.0]
                .iter()
                .flat_map(|&x| {
                    [(-1.0f32, x), (1.0, x)].into_iter().map(move |(y, _)| Vertex {
                        pos: [x, y, 0.0],
                        color: [1.0, 0.0, 0.0],
                        normal,
                        alpha,
                     uv: [0.0, 0.0] })
                })
                .collect()
        };
        let idx = [0u32, 1, 2, 0, 2, 3];
        let clear = [0.0f32, 0.0, 1.0, 1.0];
        let opaque = offscreen_render(&quad(1.0), &idx, mvp, 32, 32, clear).unwrap();
        let blended = offscreen_render(&quad(0.5), &idx, mvp, 32, 32, clear).unwrap();
        let at = |px: &[u8]| {
            let o = (16 * 32 + 16) * 4;
            [px[o], px[o + 1], px[o + 2]]
        };
        let (o, b) = (at(&opaque), at(&blended));
        assert!(b[0] < o[0], "red reduced by blend: {b:?} vs {o:?}");
        assert!(b[2] > o[2] + 20, "background blue survives: {b:?} vs {o:?}");
    }

    #[test]
    fn transparent_pass_does_not_write_depth() {
        // Two overlapping translucent quads, NEAR drawn first then FAR.
        // With depth writes enabled the far quad is rejected after the
        // near one writes depth; with depth writes disabled it still
        // blends in. Same geometry, two pipelines: the outputs must
        // differ in the far quad's green contribution.
        let proj = perspective(90f32.to_radians(), 1.0, 0.05, 10.0);
        let view = look_at([0.0, 0.0, 3.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        let quad = |z: f32, color: [f32; 3]| -> Vec<Vertex> {
            let normal = [0.0, 0.0, 1.0];
            [(-2.0f32, -2.0f32), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)]
                .into_iter()
                .map(|(x, y)| Vertex { pos: [x, y, z], color, normal, alpha: 0.5 , uv: [0.0, 0.0] })
                .collect()
        };
        let mut verts = quad(0.6, [1.0, 0.0, 0.0]);
        let mut idx = vec![0u32, 1, 2, 0, 2, 3];
        let base = verts.len() as u32;
        verts.extend(quad(0.1, [0.0, 1.0, 0.0]));
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        let clear = [0.0f32, 0.0, 0.0, 1.0];
        let at = |px: &[u8]| {
            let o = (16 * 32 + 16) * 4;
            [px[o], px[o + 1], px[o + 2]]
        };
        let written = match offscreen_render(&verts, &idx, mvp, 32, 32, clear) {
            Ok(px) => at(&px),
            Err(e) => {
                eprintln!("skipping Vulkan transparent differential: {e}");
                return;
            }
        };
        let transparent = at(&offscreen_render_transparent(&verts, &idx, mvp, 32, 32, clear).expect("transparent render"));
        assert!(written[0] > 20, "near red quad drawn in both modes: {written:?}");
        assert!(
            transparent[1] > written[1] + 20,
            "far quad must blend only without depth writes: transparent={transparent:?} written={written:?}"
        );
    }

    #[test]
    fn per_material_ranges_bind_their_own_texture() {
        // Two overlapping quads: a large checker-textured one, then a
        // smaller nearer one drawn as a second material range. The centre
        // must take the second material's 1x1 texture, the edge the checker.
        let proj = perspective(90f32.to_radians(), 1.0, 0.05, 10.0);
        let view = look_at([0.0, 0.0, 3.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        let quad = |half: f32, z: f32| -> (Vec<Vertex>, Vec<u32>) {
            let normal = [0.0, 0.0, 1.0];
            let v = [(-half, -half), (half, -half), (half, half), (-half, half)]
                .iter()
                .map(|&(x, y)| Vertex { pos: [x, y, z], color: [1.0, 1.0, 1.0], normal, alpha: 1.0 , uv: [0.0, 0.0] })
                .collect();
            (v, vec![0, 1, 2, 0, 2, 3])
        };
        let (v1, i1) = quad(2.0, 0.5);
        // Camera at z=+3 looks toward the origin: larger z is NEARER, so
        // the second quad must be at 0.6 to pass the depth test.
        let (v2, i2) = quad(0.5, 0.6);
        let clear = [0.0, 0.0, 0.0, 1.0];
        let red = match offscreen_render_two_materials(&v1, &i1, &v2, &i2, [255, 0, 0, 255], mvp, 32, 32, clear) {
            Ok(px) => px,
            Err(e) => {
                eprintln!("skipping Vulkan material differential: {e}");
                return;
            }
        };
        let green = offscreen_render_two_materials(&v1, &i1, &v2, &i2, [0, 255, 0, 255], mvp, 32, 32, clear).expect("render");
        let at = |px: &[u8], x: usize, y: usize| {
            let o = (y * 32 + x) * 4;
            [px[o], px[o + 1], px[o + 2]]
        };
        let (cr, cg) = (at(&red, 16, 16), at(&green, 16, 16));
        assert!(cr[0] > cr[1] + 40, "centre samples the red material: {cr:?}");
        assert!(cg[1] > cg[0] + 40, "centre samples the green material: {cg:?}");
        // Outside the small quad the checker range still draws.
        let edge = at(&green, 4, 16);
        assert!(edge.iter().any(|&c| c > 20), "checker range drawn: {edge:?}");
    }

    #[test]
    fn depth_buffer_orders_overlapping_quads() {
        // Ortho-ish view straight down -Z: far red quad (z=0.6, large),
        // near green quad (z=0.1, small). Center must be green.
        let proj = perspective(90f32.to_radians(), 1.0, 0.05, 10.0);
        let view = look_at([0.0, 0.0, 3.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        let quad = |half: f32, z: f32, color: [f32; 3]| -> (Vec<Vertex>, Vec<u32>) {
            let normal = [0.0, 0.0, 1.0];
            let v = vec![
                Vertex { pos: [-half, -half, z], color, normal, alpha: 1.0 , uv: [0.0, 0.0] },
                Vertex { pos: [half, -half, z], color, normal, alpha: 1.0 , uv: [0.0, 0.0] },
                Vertex { pos: [half, half, z], color, normal, alpha: 1.0 , uv: [0.0, 0.0] },
                Vertex { pos: [-half, half, z], color, normal, alpha: 1.0 , uv: [0.0, 0.0] },
            ];
            (v, vec![0, 1, 2, 0, 2, 3])
        };
        // Camera at z=+3 looks toward the origin: larger z is NEARER.
        let (mut verts, mut idx) = quad(2.0, 0.1, [1.0, 0.0, 0.0]);
        let (v2, i2) = quad(0.5, 0.6, [0.0, 1.0, 0.0]);
        let base = verts.len() as u32;
        verts.extend(v2);
        idx.extend(i2.iter().map(|i| i + base));
        let clear = [0.0, 0.0, 0.0, 1.0];
        match offscreen_render(&verts, &idx, mvp, 32, 32, clear) {
            Ok(px) => {
                let at = |x: usize, y: usize| {
                    let o = (y * 32 + x) * 4;
                    [px[o], px[o + 1], px[o + 2]]
                };
                let center = at(16, 16);
                assert!(center[1] > center[0] + 40 && center[1] > center[2] + 40,
                    "center should be green-dominant, got {center:?}");
                // 8 px off-center: inside the far quad (NDC half ≈0.69) and
                // outside the near quad (≈0.21) -> the far red shows.
                let edge = at(8, 16);
                assert!(edge[0] > edge[1] + 40 && edge[0] > edge[2] + 40,
                    "edge should be red-dominant, got {edge:?}");
                // Outside both quads: background.
                let corner = at(1, 16);
                assert!(corner.iter().all(|&c| c < 10), "corner should be clear, got {corner:?}");
            }
            Err(e) => eprintln!("skipping Vulkan depth differential: {e}"),
        }
    }

    #[test]
    fn aabb_frustum_test_is_conservative() {
        let proj = perspective(90f32.to_radians(), 1.0, 0.1, 100.0);
        let view = look_at([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        // Camera looks down -Z.
        assert!(aabb_visible(&mvp, [-0.5, -0.5, -6.0], [0.5, 0.5, -5.0]), "in front");
        assert!(!aabb_visible(&mvp, [-0.5, -0.5, 5.0], [0.5, 0.5, 6.0]), "behind the camera");
        assert!(!aabb_visible(&mvp, [-0.5, -0.5, -200.0], [0.5, 0.5, -150.0]), "beyond far");
        // Off to the side beyond the 90-degree frustum.
        assert!(!aabb_visible(&mvp, [50.0, -0.5, -6.0], [51.0, 0.5, -5.0]), "outside right plane");
        // A box containing the camera and one crossing the near plane are
        // kept (conservative, never culls visible geometry).
        assert!(aabb_visible(&mvp, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]), "contains camera");
        assert!(aabb_visible(&mvp, [-0.1, -0.1, -0.2], [0.1, 0.1, 0.05]), "crosses near");
    }

    #[test]
    fn aabb_frustum_test_keeps_partially_visible_boxes() {
        let proj = perspective(60f32.to_radians(), 16.0 / 9.0, 0.5, 100.0);
        let view = look_at([4.0, 7.0, 11.0], [4.0, 0.0, 4.0], [0.0, 1.0, 0.0]);
        let mvp = mat_mul(proj, view);
        // A large box straddling the frustum is visible even though most of
        // it is outside; a small box centred behind the camera is not.
        assert!(aabb_visible(&mvp, [-100.0, -100.0, -100.0], [100.0, 100.0, 100.0]));
        let behind = {
            let eye = [4.0, 7.0, 11.0];
            let dir = [4.0 - eye[0], 0.0 - eye[1], 4.0 - eye[2]];
            let c = [eye[0] - dir[0], eye[1] - dir[1], eye[2] - dir[2]];
            [c[0] - 0.5, c[1] - 0.5, c[2] - 0.5, c[0] + 0.5, c[1] + 0.5, c[2] + 0.5]
        };
        assert!(!aabb_visible(&mvp, [behind[0], behind[1], behind[2]], [behind[3], behind[4], behind[5]]));
    }

    #[test]
    fn vertex_bytes_serializes_the_48_byte_stride() {
        let v = Vertex {
            pos: [1.0, 2.0, 3.0],
            color: [0.25, 0.5, 0.75],
            normal: [0.0, 1.0, 0.0],
            alpha: 0.5,
            uv: [0.125, 0.875],
        };
        let bytes = vertex_bytes(&[v]);
        assert_eq!(bytes.len(), 48, "stride must match the pipeline attributes");
        let word = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        assert_eq!([word(0), word(4), word(8)], [1.0, 2.0, 3.0], "pos @ 0");
        assert_eq!([word(12), word(16), word(20)], [0.25, 0.5, 0.75], "color @ 12");
        assert_eq!([word(24), word(28), word(32)], [0.0, 1.0, 0.0], "normal @ 24");
        assert_eq!(word(36), 0.5, "alpha @ 36");
        assert_eq!([word(40), word(44)], [0.125, 0.875], "uv @ 40");
    }
}
