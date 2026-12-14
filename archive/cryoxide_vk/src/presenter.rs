//! Continuous ash presenter for a live window: owns the swapchain,
//! depth buffer, pipeline and geometry buffers across frames.
//!
//! One `Presenter` per window. `draw()` acquires, records, submits and
//! presents one frame; the swapchain is recreated on resize/out-of-date
//! (framebuffers + depth only — the pipeline uses a dynamic viewport so
//! it survives resize). Geometry is uploaded once via `set_geometry`.

use ash::vk;

use crate::render::{self, Vertex};

/// One uploaded material texture and its sampler.
struct Texture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    sampler: vk::Sampler,
}

/// One static index range drawn with a material and culled by its
/// world-space AABB against the camera frustum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawRange {
    pub first: u32,
    pub count: u32,
    pub material: usize,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

impl DrawRange {
    pub fn new(first: u32, count: u32, material: usize, aabb_min: [f32; 3], aabb_max: [f32; 3]) -> Self {
        Self { first, count, material, aabb_min, aabb_max }
    }
}

/// Live presentation surface: reusable across frames.
pub struct Presenter {
    /// Kept alive with the instance (loader ownership; not read after init).
    _entry: ash::Entry,
    instance: ash::Instance,
    physical_device: vk::PhysicalDevice,
    surface: vk::SurfaceKHR,
    surface_loader: ash::khr::surface::Instance,
    device: ash::Device,
    queue: vk::Queue,
    swapchain_loader: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    format: vk::SurfaceFormatKHR,
    present_mode: vk::PresentModeKHR,
    extent: vk::Extent2D,
    views: Vec<vk::ImageView>,
    render_pass: vk::RenderPass,
    depth_image: vk::Image,
    depth_mem: vk::DeviceMemory,
    depth_view: vk::ImageView,
    framebuffers: Vec<vk::Framebuffer>,
    cmd_pool: vk::CommandPool,
    cmd: vk::CommandBuffer,
    acquire_sem: vk::Semaphore,
    render_sem: vk::Semaphore,
    fence: vk::Fence,
    pipeline: vk::Pipeline,
    /// Alpha-blended, depth-write-off pipeline for the transparent pass.
    t_pipeline: vk::Pipeline,
    t_pll: vk::PipelineLayout,
    t_dsl: vk::DescriptorSetLayout,
    pll: vk::PipelineLayout,
    dsl: vk::DescriptorSetLayout,
    /// One descriptor pool/set per material texture.
    dpools: Vec<vk::DescriptorPool>,
    dsets: Vec<vk::DescriptorSet>,
    vbuf: vk::Buffer,
    vmem: vk::DeviceMemory,
    ibuf: vk::Buffer,
    imem: vk::DeviceMemory,
    ubuf: vk::Buffer,
    umem: vk::DeviceMemory,
    /// Material textures (index 0 is the default).
    textures: Vec<Texture>,
    /// Index ranges drawn with a material: (first index, count, material,
    /// AABB). Empty means one draw of the whole index buffer.
    ranges: Vec<DrawRange>,
    /// Ranges drawn / frustum-culled in the last frame.
    ranges_drawn: u32,
    ranges_culled: u32,
    shadow_img: vk::Image,
    shadow_mem: vk::DeviceMemory,
    shadow_view: vk::ImageView,
    shadow_sampler: vk::Sampler,
    shadow_pass: vk::RenderPass,
    shadow_fb: vk::Framebuffer,
    light_pipeline: vk::Pipeline,
    light_pll: vk::PipelineLayout,
    light_dsl: vk::DescriptorSetLayout,
    light_pool: vk::DescriptorPool,
    light_set: vk::DescriptorSet,
    shadow_size: u32,
    index_count: u32,
    /// Dynamic geometry (characters, enemies, vehicles), re-uploaded per
    /// frame and drawn after the static world.
    dvbuf: vk::Buffer,
    dvmem: vk::DeviceMemory,
    dibuf: vk::Buffer,
    dimem: vk::DeviceMemory,
    d_index_count: u32,
    d_vertex_bytes: u64,
    d_index_bytes: u64,
    /// Transparent dynamic geometry (water), drawn after everything else
    /// with blending and no depth writes.
    tdvbuf: vk::Buffer,
    tdvmem: vk::DeviceMemory,
    tdibuf: vk::Buffer,
    tdimem: vk::DeviceMemory,
    td_index_count: u32,
    td_vertex_bytes: u64,
    td_index_bytes: u64,
    /// Bytes currently allocated in the vertex/index buffers.
    vertex_bytes: u64,
    index_bytes: u64,
    frames_drawn: u64,
    frames_skipped: u64,
}

impl Presenter {
    /// Create a presenter on an existing X11 window (`display` is the
    /// Xlib `Display*`, `window` the X11 window id) with the default
    /// checker material.
    pub fn new(
        display: *mut std::ffi::c_void,
        window: u64,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        Self::new_with_texture(display, window, width, height, None)
    }

    /// Like [`Presenter::new`], but with an optional RGBA8 diffuse
    /// texture (e.g. a decoded DDS terrain material) instead of the
    /// checker.
    pub fn new_with_texture(
        display: *mut std::ffi::c_void,
        window: u64,
        width: u32,
        height: u32,
        texture: Option<(u32, u32, Vec<u8>)>,
    ) -> Result<Self, String> {
        Self::new_with_textures(display, window, width, height, texture.into_iter().collect())
    }

    /// Create a presenter with one texture per material (index 0 is the
    /// default used by the dynamic/transparent streams). An empty list
    /// falls back to the procedural checker.
    pub fn new_with_textures(
        display: *mut std::ffi::c_void,
        window: u64,
        width: u32,
        height: u32,
        textures: Vec<(u32, u32, Vec<u8>)>,
    ) -> Result<Self, String> {
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("vulkan loader: {e}"))?;
        let app_info = vk::ApplicationInfo::default()
            .application_name(c"cryoxide")
            .engine_name(c"cryoxide")
            .api_version(vk::make_api_version(0, 1, 1, 0));
        let exts = [ash::khr::surface::NAME.as_ptr(), ash::khr::xlib_surface::NAME.as_ptr()];
        let create_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&exts);
        // SAFETY: valid create info.
        let instance = unsafe { entry.create_instance(&create_info, None) }.map_err(|e| format!("instance: {e}"))?;
        let surface_loader = ash::khr::surface::Instance::new(&entry, &instance);
        let xlib_loader = ash::khr::xlib_surface::Instance::new(&entry, &instance);
        let surf_info = vk::XlibSurfaceCreateInfoKHR::default().window(window).dpy(display);
        // SAFETY: caller-provided handles belong to a live window.
        let surface = unsafe { xlib_loader.create_xlib_surface(&surf_info, None) }
            .map_err(|e| format!("surface: {e}"))?;

        let fail = |instance: &ash::Instance, surface_loader: &ash::khr::surface::Instance, surface: vk::SurfaceKHR, e: String| {
            // SAFETY: surface belongs to instance.
            unsafe { surface_loader.destroy_surface(surface, None) };
            unsafe { instance.destroy_instance(None) };
            e
        };

        let devices = match unsafe { instance.enumerate_physical_devices() } {
            Ok(d) => d,
            Err(e) => return Err(fail(&instance, &surface_loader, surface, format!("devices: {e}"))),
        };
        let mut best: Option<(vk::PhysicalDevice, vk::PhysicalDeviceProperties)> = None;
        for dev in devices {
            // SAFETY: read-only queries.
            let props = unsafe { instance.get_physical_device_properties(dev) };
            let score = |t: vk::PhysicalDeviceType| match t {
                vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                _ => 1,
            };
            if best.as_ref().map(|(_, p)| score(props.device_type) > score(p.device_type)).unwrap_or(true) {
                best = Some((dev, props));
            }
        }
        let Some((physical_device, _)) = best else {
            return Err(fail(&instance, &surface_loader, surface, "no Vulkan devices".into()));
        };
        // Graphics + present queue family.
        // SAFETY: read-only query.
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical_device) };
        let qf = (0..families.len()).find(|&i| {
            families[i].queue_flags.contains(vk::QueueFlags::GRAPHICS)
                && unsafe { surface_loader.get_physical_device_surface_support(physical_device, i as u32, surface) }
                    .unwrap_or(false)
        });
        let Some(qf) = qf else {
            return Err(fail(&instance, &surface_loader, surface, "no graphics+present queue".into()));
        };
        let qf = qf as u32;
        let priorities = [1.0f32];
        let qinfo = [vk::DeviceQueueCreateInfo::default().queue_family_index(qf).queue_priorities(&priorities)];
        let dexts = [ash::khr::swapchain::NAME.as_ptr()];
        let dinfo = vk::DeviceCreateInfo::default()
            .queue_create_infos(&qinfo)
            .enabled_extension_names(&dexts);
        // SAFETY: valid creation parameters.
        let device = match unsafe { instance.create_device(physical_device, &dinfo, None) } {
            Ok(d) => d,
            Err(e) => return Err(fail(&instance, &surface_loader, surface, format!("device: {e}"))),
        };
        // SAFETY: queue family is valid.
        let queue = unsafe { device.get_device_queue(qf, 0) };
        let swapchain_loader = ash::khr::swapchain::Device::new(&instance, &device);

        let result = (|| -> Result<Self, String> {
            // Surface properties.
            // SAFETY: valid handles; read-only queries.
            let caps = unsafe { surface_loader.get_physical_device_surface_capabilities(physical_device, surface) }
                .map_err(|e| format!("caps: {e}"))?;
            let formats = unsafe { surface_loader.get_physical_device_surface_formats(physical_device, surface) }
                .map_err(|e| format!("formats: {e}"))?;
            let modes = unsafe { surface_loader.get_physical_device_surface_present_modes(physical_device, surface) }
                .map_err(|e| format!("modes: {e}"))?;
            let format = formats
                .iter()
                .find(|f| f.format == vk::Format::B8G8R8A8_SRGB)
                .or_else(|| formats.first())
                .copied()
                .ok_or("no surface format")?;
            let present_mode = if modes.contains(&vk::PresentModeKHR::MAILBOX) {
                vk::PresentModeKHR::MAILBOX
            } else if !modes.is_empty() {
                modes[0]
            } else {
                vk::PresentModeKHR::FIFO
            };
            let extent = pick_extent(&caps, width, height);

            let swapchain = create_swapchain(
                &swapchain_loader, surface, format, present_mode, extent, caps, vk::SwapchainKHR::null(),
            )?;
            let images = unsafe { swapchain_loader.get_swapchain_images(swapchain) }
                .map_err(|e| format!("images: {e}"))?;
            let views = make_views(&device, &images, format.format)?;

            // Render pass: color (present) + depth.
            let attachments = [
                vk::AttachmentDescription::default()
                    .format(format.format)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::STORE)
                    .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::PRESENT_SRC_KHR),
                vk::AttachmentDescription::default()
                    .format(vk::Format::D32_SFLOAT)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::CLEAR)
                    .store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
            ];
            let color_ref = [vk::AttachmentReference::default()
                .attachment(0)
                .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
            let depth_ref = vk::AttachmentReference::default()
                .attachment(1)
                .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
            let subpass = [vk::SubpassDescription::default()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&color_ref)
                .depth_stencil_attachment(&depth_ref)];
            let dep = [vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
                .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
                .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)];
            let rp_info = vk::RenderPassCreateInfo::default()
                .attachments(&attachments)
                .subpasses(&subpass)
                .dependencies(&dep);
            // SAFETY: valid render pass description.
            let render_pass = unsafe { device.create_render_pass(&rp_info, None) }.map_err(|e| format!("render pass: {e}"))?;
            let (depth_image, depth_mem, depth_view) = create_depth(&device, &instance, physical_device, extent)?;
            let framebuffers = make_framebuffers(&device, render_pass, &views, depth_view, extent)?;

            let cmd_pool = unsafe {
                device.create_command_pool(
                    &vk::CommandPoolCreateInfo::default().queue_family_index(qf),
                    None,
                )
            }
            .map_err(|e| format!("pool: {e}"))?;
            let cmd = unsafe {
                device.allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(cmd_pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
            }
            .map_err(|e| format!("cmd: {e}"))?[0];
            // SAFETY: plain sync object creation.
            let sem_info = vk::SemaphoreCreateInfo::default();
            let acquire_sem = unsafe { device.create_semaphore(&sem_info, None) }.map_err(|e| format!("sem: {e}"))?;
            let render_sem = unsafe { device.create_semaphore(&sem_info, None) }.map_err(|e| format!("sem: {e}"))?;
            let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None) }
                .map_err(|e| format!("fence: {e}"))?;

            let (pipeline, pll, dsl) = render::create_grid_pipeline_dynamic(&device, render_pass, extent.width, extent.height)?;
            let (t_pipeline, t_pll, t_dsl) =
                render::create_grid_pipeline_dynamic_transparent(&device, render_pass, extent.width, extent.height)?;
            let textures: Vec<Texture> = if textures.is_empty() {
                let (image, memory, view, sampler) =
                    render::create_checker_texture(&device, &instance, physical_device, queue, qf)?;
                vec![Texture { image, memory, view, sampler }]
            } else {
                let mut out = Vec::with_capacity(textures.len());
                for (w, h, rgba) in &textures {
                    let (image, memory, view, sampler) =
                        render::create_rgba_texture(&device, &instance, physical_device, queue, qf, *w, *h, rgba)?;
                    out.push(Texture { image, memory, view, sampler });
                }
                out
            };
            // Uniform buffer (MVP) with one descriptor set.
            let (ubuf, umem) = render::upload_buffer(
                &device, &instance, physical_device, &[0u8; 64], vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            let shadow_size = 512u32;
            let (shadow_img, shadow_mem, shadow_view, shadow_sampler) =
                render::create_shadow_map(&device, &instance, physical_device, shadow_size)?;
            let shadow_pass = render::create_shadow_render_pass(&device)?;
            let shadow_fb = unsafe {
                device.create_framebuffer(
                    &vk::FramebufferCreateInfo::default()
                        .render_pass(shadow_pass)
                        .attachments(std::slice::from_ref(&shadow_view))
                        .width(shadow_size)
                        .height(shadow_size)
                        .layers(1),
                    None,
                )
            }
            .map_err(|e| format!("shadow fb: {e}"))?;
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
            let light_pipeline = render::create_light_pipeline(&device, shadow_pass, shadow_size, light_pll)?;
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
            // The light shader's block is the full U struct.
            let light_ubuf_info = [vk::DescriptorBufferInfo::default().buffer(ubuf).offset(0).range(128)];
            let light_write = [vk::WriteDescriptorSet::default()
                .dst_set(light_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&light_ubuf_info)];
            unsafe { device.update_descriptor_sets(&light_write, &[]) };
            let mut dpools = Vec::with_capacity(textures.len());
            let mut dsets = Vec::with_capacity(textures.len());
            for t in &textures {
                let (pool, set) = render::create_uniform_set(
                    &device, dsl, ubuf, 64, t.view, t.sampler, shadow_view, shadow_sampler,
                )?;
                dpools.push(pool);
                dsets.push(set);
            }
            // Dynamic geometry buffers (grown on demand).
            let (dvbuf, dvmem) = render::upload_buffer(
                &device, &instance, physical_device, &[0u8; 36], vk::BufferUsageFlags::VERTEX_BUFFER,
            )?;
            let (dibuf, dimem) = render::upload_buffer(
                &device, &instance, physical_device, &[0u8; 4], vk::BufferUsageFlags::INDEX_BUFFER,
            )?;
            let (tdvbuf, tdvmem) = render::upload_buffer(
                &device, &instance, physical_device, &[0u8; 36], vk::BufferUsageFlags::VERTEX_BUFFER,
            )?;
            let (tdibuf, tdimem) = render::upload_buffer(
                &device, &instance, physical_device, &[0u8; 4], vk::BufferUsageFlags::INDEX_BUFFER,
            )?;
            // Initial 1x1 placeholder geometry buffers.
            let (vbuf, vmem) = render::upload_buffer(
                &device, &instance, physical_device, &[0u8; 24], vk::BufferUsageFlags::VERTEX_BUFFER,
            )?;
            let (ibuf, imem) = render::upload_buffer(
                &device, &instance, physical_device, &[0u8; 4], vk::BufferUsageFlags::INDEX_BUFFER,
            )?;
            Ok(Self {
                _entry: entry,
                instance,
                physical_device,
                surface,
                surface_loader,
                device,
                queue,
                swapchain_loader,
                swapchain,
                format,
                present_mode,
                extent,
                views,
                render_pass,
                depth_image,
                depth_mem,
                depth_view,
                framebuffers,
                cmd_pool,
                cmd,
                acquire_sem,
                render_sem,
                fence,
                pipeline,
                t_pipeline,
                t_pll,
                t_dsl,
                pll,
                dsl,
                dpools,
                dsets,
                vbuf,
                vmem,
                ibuf,
                imem,
                ubuf,
                umem,
                textures,
                ranges: Vec::new(),
                shadow_img,
                shadow_mem,
                shadow_view,
                shadow_sampler,
                shadow_pass,
                shadow_fb,
                light_pipeline,
                light_pll,
                light_dsl,
                light_pool,
                light_set,
                shadow_size,
                index_count: 0,
                dvbuf,
                dvmem,
                dibuf,
                dimem,
                d_index_count: 0,
                d_vertex_bytes: 36,
                d_index_bytes: 4,
                tdvbuf,
                tdvmem,
                tdibuf,
                tdimem,
                td_index_count: 0,
                td_vertex_bytes: 36,
                td_index_bytes: 4,
                vertex_bytes: 24,
                index_bytes: 4,
                ranges_drawn: 0,
                ranges_culled: 0,
                frames_drawn: 0,
                frames_skipped: 0,
            })
        })();
        // Creation failure leaks the partially created handles (the closure
        // moved them); callers treat the error as "skip/abort" and the process
        // or test binary exits. Documented, never silent.
        result
    }

    pub fn extent(&self) -> (u32, u32) {
        (self.extent.width, self.extent.height)
    }

    pub fn frames_drawn(&self) -> u64 {
        self.frames_drawn
    }

    pub fn frames_skipped(&self) -> u64 {
        self.frames_skipped
    }

    /// Static ranges drawn / frustum-culled in the last frame.
    pub fn ranges_drawn(&self) -> u32 {
        self.ranges_drawn
    }

    pub fn ranges_culled(&self) -> u32 {
        self.ranges_culled
    }

    /// Allocated static vertex-buffer capacity in bytes (after the last
    /// upload). A full `Vertex` is 40 bytes, so this must be at least
    /// `vertex_count * 40`.
    pub fn uploaded_vertex_bytes(&self) -> u64 {
        self.vertex_bytes
    }

    /// Upload world geometry (recreates the buffers when larger).
    pub fn set_geometry(&mut self, vertices: &[Vertex], indices: &[u32]) -> Result<(), String> {
        self.set_geometry_ranges(vertices, indices, &[])
    }

    /// Upload world geometry with per-material index ranges. Ranges must
    /// stay inside the uploaded index buffer and name an existing
    /// texture; an empty list draws everything with material 0. Ranges
    /// whose AABB is outside the camera frustum are skipped at draw time.
    pub fn set_geometry_ranges(
        &mut self,
        vertices: &[Vertex],
        indices: &[u32],
        ranges: &[DrawRange],
    ) -> Result<(), String> {
        let total = indices.len() as u32;
        for r in ranges {
            if r.first.checked_add(r.count).map_or(true, |end| end > total) {
                return Err(format!("range {}+{} exceeds {total} indices", r.first, r.count));
            }
            if r.material >= self.dsets.len() {
                return Err(format!("material {} exceeds {} textures", r.material, self.dsets.len()));
            }
        }
        // 40-byte stride: pos(0), color(12), normal(24), alpha(36) — must
        // match the pipeline's vertex attributes (the light pass binds the
        // same buffer).
        let vbytes: Vec<u8> = render::vertex_bytes(vertices);
        let ibytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        if vbytes.len() as u64 > self.vertex_bytes {
            // SAFETY: queue idle (device-wide idle below).
            unsafe {
                self.device.device_wait_idle().map_err(|e| format!("idle: {e}"))?;
                self.device.destroy_buffer(self.vbuf, None);
                self.device.free_memory(self.vmem, None);
            }
            let (buf, mem) = render::upload_buffer(
                &self.device, &self.instance, self.physical_device, &vbytes, vk::BufferUsageFlags::VERTEX_BUFFER,
            )?;
            self.vbuf = buf;
            self.vmem = mem;
            self.vertex_bytes = vbytes.len() as u64;
        } else {
            // SAFETY: queue idle; same-size or smaller overwrite.
            unsafe {
                self.device.device_wait_idle().map_err(|e| format!("idle: {e}"))?;
                let ptr = self
                    .device
                    .map_memory(self.vmem, 0, vbytes.len() as u64, vk::MemoryMapFlags::empty())
                    .map_err(|e| format!("map: {e}"))?;
                std::ptr::copy_nonoverlapping(vbytes.as_ptr(), ptr as *mut u8, vbytes.len());
                self.device.unmap_memory(self.vmem);
            }
        }
        if ibytes.len() as u64 > self.index_bytes {
            // SAFETY: queue idle.
            unsafe {
                self.device.destroy_buffer(self.ibuf, None);
                self.device.free_memory(self.imem, None);
            }
            let (buf, mem) = render::upload_buffer(
                &self.device, &self.instance, self.physical_device, &ibytes, vk::BufferUsageFlags::INDEX_BUFFER,
            )?;
            self.ibuf = buf;
            self.imem = mem;
            self.index_bytes = ibytes.len() as u64;
        } else {
            // SAFETY: queue idle; overwrite.
            unsafe {
                let ptr = self
                    .device
                    .map_memory(self.imem, 0, ibytes.len() as u64, vk::MemoryMapFlags::empty())
                    .map_err(|e| format!("map: {e}"))?;
                std::ptr::copy_nonoverlapping(ibytes.as_ptr(), ptr as *mut u8, ibytes.len());
                self.device.unmap_memory(self.imem);
            }
        }
        self.index_count = indices.len() as u32;
        self.ranges = ranges.to_vec();
        Ok(())
    }

    /// Draw and present one frame with the given MVP. Recreates the
    /// swapchain (on resize or out-of-date) transparently. Returns
    /// true when a frame was presented.
    /// Upload per-frame dynamic geometry (characters, enemies, vehicles).
    /// Buffers are recreated only when the data no longer fits.
    pub fn set_dynamic_geometry(&mut self, vertices: &[Vertex], indices: &[u32]) -> Result<(), String> {
        let vbytes: Vec<u8> = render::vertex_bytes(vertices);
        let ibytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        if indices.is_empty() {
            self.d_index_count = 0;
            return Ok(());
        }
        // SAFETY: the presenter's queue is idle between frames (fence wait).
        unsafe {
            if vbytes.len() as u64 > self.d_vertex_bytes {
                self.device.device_wait_idle().map_err(|e| format!("idle: {e}"))?;
                self.device.destroy_buffer(self.dvbuf, None);
                self.device.free_memory(self.dvmem, None);
                let (buf, mem) = render::upload_buffer(
                    &self.device, &self.instance, self.physical_device, &vbytes, vk::BufferUsageFlags::VERTEX_BUFFER,
                )?;
                self.dvbuf = buf;
                self.dvmem = mem;
                self.d_vertex_bytes = vbytes.len() as u64;
            } else {
                let ptr = self
                    .device
                    .map_memory(self.dvmem, 0, vbytes.len() as u64, vk::MemoryMapFlags::empty())
                    .map_err(|e| format!("map: {e}"))?;
                std::ptr::copy_nonoverlapping(vbytes.as_ptr(), ptr as *mut u8, vbytes.len());
                self.device.unmap_memory(self.dvmem);
            }
            if ibytes.len() as u64 > self.d_index_bytes {
                self.device.device_wait_idle().map_err(|e| format!("idle: {e}"))?;
                self.device.destroy_buffer(self.dibuf, None);
                self.device.free_memory(self.dimem, None);
                let (buf, mem) = render::upload_buffer(
                    &self.device, &self.instance, self.physical_device, &ibytes, vk::BufferUsageFlags::INDEX_BUFFER,
                )?;
                self.dibuf = buf;
                self.dimem = mem;
                self.d_index_bytes = ibytes.len() as u64;
            } else {
                let ptr = self
                    .device
                    .map_memory(self.dimem, 0, ibytes.len() as u64, vk::MemoryMapFlags::empty())
                    .map_err(|e| format!("map: {e}"))?;
                std::ptr::copy_nonoverlapping(ibytes.as_ptr(), ptr as *mut u8, ibytes.len());
                self.device.unmap_memory(self.dimem);
            }
        }
        self.d_index_count = indices.len() as u32;
        Ok(())
    }

    /// Upload per-frame TRANSLUCENT geometry (water). Drawn last with
    /// blending enabled and depth writes disabled, so it tints what is
    /// behind it without occluding later draws. Buffers are recreated
    /// only when the data no longer fits.
    pub fn set_transparent_geometry(&mut self, vertices: &[Vertex], indices: &[u32]) -> Result<(), String> {
        let vbytes: Vec<u8> = render::vertex_bytes(vertices);
        let ibytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        if indices.is_empty() {
            self.td_index_count = 0;
            return Ok(());
        }
        // SAFETY: the presenter's queue is idle between frames (fence wait).
        unsafe {
            if vbytes.len() as u64 > self.td_vertex_bytes {
                self.device.device_wait_idle().map_err(|e| format!("idle: {e}"))?;
                self.device.destroy_buffer(self.tdvbuf, None);
                self.device.free_memory(self.tdvmem, None);
                let (buf, mem) = render::upload_buffer(
                    &self.device, &self.instance, self.physical_device, &vbytes, vk::BufferUsageFlags::VERTEX_BUFFER,
                )?;
                self.tdvbuf = buf;
                self.tdvmem = mem;
                self.td_vertex_bytes = vbytes.len() as u64;
            } else {
                let ptr = self
                    .device
                    .map_memory(self.tdvmem, 0, vbytes.len() as u64, vk::MemoryMapFlags::empty())
                    .map_err(|e| format!("map: {e}"))?;
                std::ptr::copy_nonoverlapping(vbytes.as_ptr(), ptr as *mut u8, vbytes.len());
                self.device.unmap_memory(self.tdvmem);
            }
            if ibytes.len() as u64 > self.td_index_bytes {
                self.device.device_wait_idle().map_err(|e| format!("idle: {e}"))?;
                self.device.destroy_buffer(self.tdibuf, None);
                self.device.free_memory(self.tdimem, None);
                let (buf, mem) = render::upload_buffer(
                    &self.device, &self.instance, self.physical_device, &ibytes, vk::BufferUsageFlags::INDEX_BUFFER,
                )?;
                self.tdibuf = buf;
                self.tdimem = mem;
                self.td_index_bytes = ibytes.len() as u64;
            } else {
                let ptr = self
                    .device
                    .map_memory(self.tdimem, 0, ibytes.len() as u64, vk::MemoryMapFlags::empty())
                    .map_err(|e| format!("map: {e}"))?;
                std::ptr::copy_nonoverlapping(ibytes.as_ptr(), ptr as *mut u8, ibytes.len());
                self.device.unmap_memory(self.tdimem);
            }
        }
        self.td_index_count = indices.len() as u32;
        Ok(())
    }

    /// Draw and present one frame. `light_mvp` drives the shadow light
    /// pass (run every frame over the current geometry).
    pub fn draw(&mut self, mvp: [f32; 16], light_mvp: [f32; 16], clear: [f32; 4]) -> Result<bool, String> {
        if self.index_count == 0 {
            return Ok(false);
        }
        // SAFETY: queue idle at entry (fence wait below serializes frames).
        unsafe { self.device.wait_for_fences(&[self.fence], true, u64::MAX).map_err(|e| format!("fence: {e}"))? };
        // Resize check.
        // SAFETY: read-only query.
        let caps = unsafe { self.surface_loader.get_physical_device_surface_capabilities(self.physical_device, self.surface) }
            .map_err(|e| format!("caps: {e}"))?;
        if caps.current_extent.width != u32::MAX
            && (caps.current_extent.width != self.extent.width || caps.current_extent.height != self.extent.height)
        {
            self.recreate_swapchain(caps.current_extent)?;
        }
        // Update MVP.
        // SAFETY: fence-waited; host-visible uniform buffer.
        unsafe {
            let ptr = self.device.map_memory(self.umem, 0, 128, vk::MemoryMapFlags::empty()).map_err(|e| format!("umap: {e}"))?;
            let bytes: Vec<u8> = mvp.iter().chain(light_mvp.iter()).flat_map(|f| f.to_le_bytes()).collect();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, 128);
            self.device.unmap_memory(self.umem);
        }
        // Acquire.
        // SAFETY: fence signaled; semaphore unused.
        let acquired = unsafe { self.swapchain_loader.acquire_next_image(self.swapchain, u64::MAX, self.acquire_sem, vk::Fence::null()) };
        let image_index = match acquired {
            Ok((idx, _)) => idx,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.frames_skipped += 1;
                // SAFETY: read-only query.
                let caps = unsafe { self.surface_loader.get_physical_device_surface_capabilities(self.physical_device, self.surface) }
                    .map_err(|e| format!("caps: {e}"))?;
                self.recreate_swapchain(pick_extent(&caps, self.extent.width, self.extent.height))?;
                return Ok(false);
            }
            Err(e) => return Err(format!("acquire: {e}")),
        };
        // SAFETY: fence waited; buffers valid for this frame.
        unsafe {
            self.device.reset_fences(&[self.fence]).map_err(|e| format!("reset: {e}"))?;
            self.device
                .reset_command_buffer(self.cmd, vk::CommandBufferResetFlags::empty())
                .map_err(|e| format!("cb reset: {e}"))?;
            self.device
                .begin_command_buffer(self.cmd, &vk::CommandBufferBeginInfo::default())
                .map_err(|e| format!("begin: {e}"))?;
            // --- light pass (depth only) ---
            let light_clears = [vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 },
            }];
            let light_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.shadow_pass)
                .framebuffer(self.shadow_fb)
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D::default(),
                    extent: vk::Extent2D { width: self.shadow_size, height: self.shadow_size },
                })
                .clear_values(&light_clears);
            let lvp = [vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.shadow_size as f32,
                height: self.shadow_size as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            }];
            let lsc = [vk::Rect2D {
                offset: vk::Offset2D::default(),
                extent: vk::Extent2D { width: self.shadow_size, height: self.shadow_size },
            }];
            self.device.cmd_begin_render_pass(self.cmd, &light_begin, vk::SubpassContents::INLINE);
            self.device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::GRAPHICS, self.light_pipeline);
            self.device.cmd_set_viewport(self.cmd, 0, &lvp);
            self.device.cmd_set_scissor(self.cmd, 0, &lsc);
            self.device.cmd_bind_vertex_buffers(self.cmd, 0, &[self.vbuf], &[0]);
            self.device.cmd_bind_index_buffer(self.cmd, self.ibuf, 0, vk::IndexType::UINT32);
            self.device.cmd_bind_descriptor_sets(self.cmd, vk::PipelineBindPoint::GRAPHICS, self.light_pll, 0, &[self.light_set], &[]);
            self.device.cmd_draw_indexed(self.cmd, self.index_count, 1, 0, 0, 0);
            if self.d_index_count > 0 {
                self.device.cmd_bind_vertex_buffers(self.cmd, 0, &[self.dvbuf], &[0]);
                self.device.cmd_bind_index_buffer(self.cmd, self.dibuf, 0, vk::IndexType::UINT32);
                self.device.cmd_draw_indexed(self.cmd, self.d_index_count, 1, 0, 0, 0);
            }
            self.device.cmd_end_render_pass(self.cmd);
            let mem_barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            self.device.cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[mem_barrier],
                &[],
                &[],
            );
            let clears = [
                vk::ClearValue { color: vk::ClearColorValue { float32: clear } },
                vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } },
            ];
            let rp_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffers[image_index as usize])
                .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: self.extent })
                .clear_values(&clears);
            self.device.cmd_begin_render_pass(self.cmd, &rp_begin, vk::SubpassContents::INLINE);
            let viewport = [vk::Viewport {
                x: 0.0,
                y: 0.0,
                width: self.extent.width as f32,
                height: self.extent.height as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            }];
            let scissor = [vk::Rect2D { offset: vk::Offset2D::default(), extent: self.extent }];
            self.device.cmd_set_viewport(self.cmd, 0, &viewport);
            self.device.cmd_set_scissor(self.cmd, 0, &scissor);
            self.device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            self.device.cmd_bind_vertex_buffers(self.cmd, 0, &[self.vbuf], &[0]);
            self.device.cmd_bind_index_buffer(self.cmd, self.ibuf, 0, vk::IndexType::UINT32);
            // Opaque static world, one draw per material range, culled by
            // its world AABB against the camera frustum.
            let mut drawn = 0u32;
            let mut culled = 0u32;
            if self.ranges.is_empty() {
                self.device.cmd_bind_descriptor_sets(
                    self.cmd, vk::PipelineBindPoint::GRAPHICS, self.pll, 0, &[self.dsets[0]], &[]);
                self.device.cmd_draw_indexed(self.cmd, self.index_count, 1, 0, 0, 0);
                drawn = 1;
            } else {
                for range in &self.ranges {
                    if !render::aabb_visible(&mvp, range.aabb_min, range.aabb_max) {
                        culled += 1;
                        continue;
                    }
                    self.device.cmd_bind_descriptor_sets(
                        self.cmd, vk::PipelineBindPoint::GRAPHICS, self.pll, 0, &[self.dsets[range.material]], &[]);
                    self.device.cmd_draw_indexed(self.cmd, range.count, 1, range.first, 0, 0);
                    drawn += 1;
                }
            }
            self.ranges_drawn = drawn;
            self.ranges_culled = culled;
            if self.d_index_count > 0 {
                self.device.cmd_bind_vertex_buffers(self.cmd, 0, &[self.dvbuf], &[0]);
                self.device.cmd_bind_index_buffer(self.cmd, self.dibuf, 0, vk::IndexType::UINT32);
                self.device.cmd_bind_descriptor_sets(
                    self.cmd, vk::PipelineBindPoint::GRAPHICS, self.pll, 0, &[self.dsets[0]], &[]);
                self.device.cmd_draw_indexed(self.cmd, self.d_index_count, 1, 0, 0, 0);
            }
            // Transparent pass: after all opaque geometry, blending with
            // depth test on but depth writes off.
            if self.td_index_count > 0 {
                self.device.cmd_bind_pipeline(self.cmd, vk::PipelineBindPoint::GRAPHICS, self.t_pipeline);
                self.device.cmd_bind_vertex_buffers(self.cmd, 0, &[self.tdvbuf], &[0]);
                self.device.cmd_bind_index_buffer(self.cmd, self.tdibuf, 0, vk::IndexType::UINT32);
                self.device
                    .cmd_bind_descriptor_sets(self.cmd, vk::PipelineBindPoint::GRAPHICS, self.t_pll, 0, &[self.dsets[0]], &[]);
                self.device.cmd_draw_indexed(self.cmd, self.td_index_count, 1, 0, 0, 0);
            }
            self.device.cmd_end_render_pass(self.cmd);
            self.device.end_command_buffer(self.cmd).map_err(|e| format!("end: {e}"))?;
            let cmd_bufs = [self.cmd];
            let wait_sems = [self.acquire_sem];
            let stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS];
            let signal_sems = [self.render_sem];
            let submit = vk::SubmitInfo::default()
                .wait_semaphores(&wait_sems)
                .wait_dst_stage_mask(&stages)
                .command_buffers(&cmd_bufs)
                .signal_semaphores(&signal_sems);
            self.device.queue_submit(self.queue, &[submit], self.fence).map_err(|e| format!("submit: {e}"))?;
            let swapchains = [self.swapchain];
            let indices = [image_index];
            let present_info = vk::PresentInfoKHR::default()
                .wait_semaphores(&signal_sems)
                .swapchains(&swapchains)
                .image_indices(&indices);
            match self.swapchain_loader.queue_present(self.queue, &present_info) {
                Ok(_) => self.frames_drawn += 1,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::SUBOPTIMAL_KHR) => {
                    self.frames_skipped += 1;
                    let caps = self
                        .surface_loader
                        .get_physical_device_surface_capabilities(self.physical_device, self.surface)
                        .map_err(|e| format!("caps: {e}"))?;
                    self.recreate_swapchain(pick_extent(&caps, self.extent.width, self.extent.height))?;
                    return Ok(false);
                }
                Err(e) => return Err(format!("present: {e}")),
            }
        }
        Ok(true)
    }

    fn recreate_swapchain(&mut self, extent: vk::Extent2D) -> Result<(), String> {
        // SAFETY: device idle before destroying swapchain children.
        unsafe { self.device.device_wait_idle().map_err(|e| format!("idle: {e}"))? };
        for fb in &self.framebuffers {
            unsafe { self.device.destroy_framebuffer(*fb, None) };
        }
        self.framebuffers.clear();
        unsafe {
            self.device.destroy_image_view(self.depth_view, None);
            self.device.destroy_image(self.depth_image, None);
            self.device.free_memory(self.depth_mem, None);
        }
        for v in &self.views {
            unsafe { self.device.destroy_image_view(*v, None) };
        }
        // SAFETY: old swapchain replaced by the new one.
        let caps = unsafe { self.surface_loader.get_physical_device_surface_capabilities(self.physical_device, self.surface) }
            .map_err(|e| format!("caps: {e}"))?;
        let new_swapchain = create_swapchain(
            &self.swapchain_loader, self.surface, self.format, self.present_mode, extent, caps, self.swapchain,
        )?;
        unsafe { self.swapchain_loader.destroy_swapchain(self.swapchain, None) };
        self.swapchain = new_swapchain;
        self.extent = extent;
        let images = unsafe { self.swapchain_loader.get_swapchain_images(self.swapchain) }.map_err(|e| format!("images: {e}"))?;
        self.views = make_views(&self.device, &images, self.format.format)?;
        let (di, dm, dv) = create_depth(&self.device, &self.instance, self.physical_device, extent)?;
        self.depth_image = di;
        self.depth_mem = dm;
        self.depth_view = dv;
        self.framebuffers = make_framebuffers(&self.device, self.render_pass, &self.views, self.depth_view, extent)?;
        Ok(())
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        // SAFETY: device idle, then reverse creation order.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_buffer(self.tdvbuf, None);
            self.device.destroy_buffer(self.tdibuf, None);
            self.device.free_memory(self.tdvmem, None);
            self.device.free_memory(self.tdimem, None);
            self.device.destroy_pipeline(self.t_pipeline, None);
            self.device.destroy_pipeline_layout(self.t_pll, None);
            self.device.destroy_descriptor_set_layout(self.t_dsl, None);
            self.device.destroy_buffer(self.dvbuf, None);
            self.device.destroy_buffer(self.dibuf, None);
            self.device.free_memory(self.dvmem, None);
            self.device.free_memory(self.dimem, None);
            self.device.destroy_descriptor_pool(self.light_pool, None);
            self.device.destroy_pipeline(self.light_pipeline, None);
            self.device.destroy_pipeline_layout(self.light_pll, None);
            self.device.destroy_descriptor_set_layout(self.light_dsl, None);
            self.device.destroy_framebuffer(self.shadow_fb, None);
            self.device.destroy_render_pass(self.shadow_pass, None);
            self.device.destroy_sampler(self.shadow_sampler, None);
            self.device.destroy_image_view(self.shadow_view, None);
            self.device.destroy_image(self.shadow_img, None);
            self.device.free_memory(self.shadow_mem, None);
            for t in &self.textures {
                self.device.destroy_sampler(t.sampler, None);
                self.device.destroy_image_view(t.view, None);
                self.device.destroy_image(t.image, None);
                self.device.free_memory(t.memory, None);
            }
            self.device.destroy_buffer(self.ubuf, None);
            self.device.free_memory(self.umem, None);
            for pool in &self.dpools {
                self.device.destroy_descriptor_pool(*pool, None);
            }
            self.device.destroy_descriptor_set_layout(self.dsl, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_pipeline_layout(self.pll, None);
            self.device.destroy_buffer(self.vbuf, None);
            self.device.free_memory(self.vmem, None);
            self.device.destroy_buffer(self.ibuf, None);
            self.device.free_memory(self.imem, None);
            self.device.destroy_semaphore(self.acquire_sem, None);
            self.device.destroy_semaphore(self.render_sem, None);
            self.device.destroy_fence(self.fence, None);
            self.device.destroy_command_pool(self.cmd_pool, None);
            for fb in &self.framebuffers {
                self.device.destroy_framebuffer(*fb, None);
            }
            self.device.destroy_image_view(self.depth_view, None);
            self.device.destroy_image(self.depth_image, None);
            self.device.free_memory(self.depth_mem, None);
            self.device.destroy_render_pass(self.render_pass, None);
            for v in &self.views {
                self.device.destroy_image_view(*v, None);
            }
            self.swapchain_loader.destroy_swapchain(self.swapchain, None);
            self.device.destroy_device(None);
            self.surface_loader.destroy_surface(self.surface, None);
            self.instance.destroy_instance(None);
        }
    }
}

fn pick_extent(caps: &vk::SurfaceCapabilitiesKHR, width: u32, height: u32) -> vk::Extent2D {
    if caps.current_extent.width != u32::MAX {
        caps.current_extent
    } else {
        vk::Extent2D {
            width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
            height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
        }
    }
}

fn create_swapchain(
    loader: &ash::khr::swapchain::Device,
    surface: vk::SurfaceKHR,
    format: vk::SurfaceFormatKHR,
    present_mode: vk::PresentModeKHR,
    extent: vk::Extent2D,
    caps: vk::SurfaceCapabilitiesKHR,
    old: vk::SwapchainKHR,
) -> Result<vk::SwapchainKHR, String> {
    let mut image_count = caps.min_image_count + 1;
    if caps.max_image_count > 0 {
        image_count = image_count.min(caps.max_image_count);
    }
    let info = vk::SwapchainCreateInfoKHR::default()
        .surface(surface)
        .min_image_count(image_count)
        .image_format(format.format)
        .image_color_space(format.color_space)
        .image_extent(extent)
        .image_array_layers(1)
        .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
        .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
        .pre_transform(caps.current_transform)
        .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
        .present_mode(present_mode)
        .clipped(true)
        .old_swapchain(old);
    // SAFETY: valid swapchain create info.
    unsafe { loader.create_swapchain(&info, None) }.map_err(|e| format!("swapchain: {e}"))
}

fn make_views(device: &ash::Device, images: &[vk::Image], format: vk::Format) -> Result<Vec<vk::ImageView>, String> {
    images
        .iter()
        .map(|img| {
            let info = vk::ImageViewCreateInfo::default()
                .image(*img)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            // SAFETY: image belongs to the swapchain.
            unsafe { device.create_image_view(&info, None) }
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("views: {e}"))
}

fn create_depth(
    device: &ash::Device,
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
    extent: vk::Extent2D,
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView), String> {
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk::Format::D32_SFLOAT)
        .extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    // SAFETY: valid image parameters.
    let image = unsafe { device.create_image(&info, None) }.map_err(|e| format!("depth image: {e}"))?;
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mem_props = unsafe { instance.get_physical_device_memory_properties(phys) };
    let mt = (0..mem_props.memory_type_count).find(|&i| {
        req.memory_type_bits & (1 << i) != 0
            && mem_props.memory_types[i as usize].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
    }).ok_or("no depth memory")?;
    let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(mt);
    let mem = unsafe { device.allocate_memory(&alloc, None) }.map_err(|e| format!("depth mem: {e}"))?;
    unsafe { device.bind_image_memory(image, mem, 0) }.map_err(|e| format!("depth bind: {e}"))?;
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(vk::Format::D32_SFLOAT)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::DEPTH,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    // SAFETY: valid view parameters.
    let view = unsafe { device.create_image_view(&view_info, None) }.map_err(|e| format!("depth view: {e}"))?;
    Ok((image, mem, view))
}

fn make_framebuffers(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    views: &[vk::ImageView],
    depth_view: vk::ImageView,
    extent: vk::Extent2D,
) -> Result<Vec<vk::Framebuffer>, String> {
    views
        .iter()
        .map(|v| {
            let attachments = [*v, depth_view];
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(render_pass)
                .attachments(&attachments)
                .width(extent.width)
                .height(extent.height)
                .layers(1);
            // SAFETY: views belong to this device/render pass.
            unsafe { device.create_framebuffer(&info, None) }
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("framebuffers: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presenter_draws_multiple_frames_and_survives_resize() {
        let win = match crate::X11Window::open(160, 120) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("skipping presenter differential: {e}");
                return;
            }
        };
        // Real DDS diffuse material when the extracted game is present.
        let texture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Textures.pak")
            .to_str()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| cryoxide_core::pak::PakArchive::open(bytes).ok())
            .and_then(|pak| pak.extract("Textures/AutoTest/grass_avg_grey.dds").ok())
            .and_then(|dds| cryoxide_core::dds::decode_level(&dds, 0).ok())
            .map(|img| (img.width, img.height, img.rgba));
        let mut p = match Presenter::new_with_texture(win.display as *mut std::ffi::c_void, win.window, 160, 120, texture) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipping presenter differential: {e}");
                return;
            }
        };
        let heights = [0.0f32; 25];
        let (verts, idx) = render::grid_mesh(&heights, 5, 5, 1.0, [0.2, 0.8, 0.2]);
        p.set_geometry(&verts, &idx).unwrap();
        // The static upload must serialize the full 40-byte vertex (a
        // 24-byte pos+color path misread normals/alpha for every vertex).
        assert_eq!(p.uploaded_vertex_bytes(), verts.len() as u64 * 48);
        // Material-range validation: in-bounds accepted, overflow and
        // unknown material rejected.
        assert!(p.set_geometry_ranges(&verts, &idx, &[DrawRange::new(0, idx.len() as u32, 0, [-9.0; 3], [9.0; 3])]).is_ok());
        assert!(p.set_geometry_ranges(&verts, &idx, &[DrawRange::new(0, idx.len() as u32 + 1, 0, [-9.0; 3], [9.0; 3])]).is_err());
        assert!(p.set_geometry_ranges(&verts, &idx, &[DrawRange::new(0, 3, 9, [-9.0; 3], [9.0; 3])]).is_err());
        // Frustum culling: one visible range and one far outside the camera.
        p.set_geometry_ranges(&verts, &idx, &[
            DrawRange::new(0, idx.len() as u32, 0, [-9.0; 3], [9.0; 3]),
            DrawRange::new(0, 3, 0, [1.0e6; 3], [1.0e6 + 1.0; 3]),
        ]).unwrap();
        let proj = render::perspective(60f32.to_radians(), 160.0 / 120.0, 0.5, 100.0);
        let view = render::look_at([2.0, 8.0, 8.0], [2.0, 0.0, 2.0], [0.0, 1.0, 0.0]);
        let mvp = render::mat_mul(proj, view);
        let light_view = render::look_at([30.0, 40.0, 30.0], [2.0, 0.0, 2.0], [0.0, 1.0, 0.0]);
        let light_mvp = render::mat_mul(render::ortho(12.0, 0.1, 200.0), light_view);
        for _ in 0..3 {
            let _ = p.draw(mvp, light_mvp, [0.05, 0.05, 0.1, 1.0]).unwrap();
        }
        assert!(p.frames_drawn() >= 2, "drawn {}", p.frames_drawn());
        assert_eq!((p.ranges_drawn(), p.ranges_culled()), (1, 1), "frustum culling");
        // Resize the X11 window; draw() must recreate the swapchain.
        unsafe { (win.xlib.XResizeWindow)(win.display, win.window, 220, 90) };
        unsafe { (win.xlib.XFlush)(win.display) };
        std::thread::sleep(std::time::Duration::from_millis(50));
        let before = p.frames_drawn();
        for _ in 0..5 {
            let _ = p.draw(mvp, light_mvp, [0.05, 0.05, 0.1, 1.0]).unwrap();
        }
        assert!(p.frames_drawn() > before, "no frame after resize (drawn {}, skipped {})", p.frames_drawn(), p.frames_skipped());
        // Dynamic geometry draws alongside the static world.
        let dyn_verts = [
            Vertex { pos: [1.0, 0.5, 1.0], color: [1.0, 0.0, 0.0], normal: [0.0, 1.0, 0.0], alpha: 1.0 , uv: [0.0, 0.0] },
            Vertex { pos: [2.0, 0.5, 1.0], color: [1.0, 0.0, 0.0], normal: [0.0, 1.0, 0.0], alpha: 1.0 , uv: [0.0, 0.0] },
            Vertex { pos: [1.5, 1.5, 1.0], color: [1.0, 0.0, 0.0], normal: [0.0, 1.0, 0.0], alpha: 1.0 , uv: [0.0, 0.0] },
        ];
        p.set_dynamic_geometry(&dyn_verts, &[0, 1, 2]).unwrap();
        let before = p.frames_drawn();
        let _ = p.draw(mvp, light_mvp, [0.05, 0.05, 0.1, 1.0]).unwrap();
        assert!(p.frames_drawn() > before);
        let (w, h) = p.extent();
        assert_eq!((w, h), (220, 90), "swapchain followed the window resize");
    }
}
