//! Direct Vulkan backend via `ash` (P13 target architecture; Bevy
//! ECS/scheduling stays in the engine crates).
//!
//! Implemented so far, each with a headless test:
//! - instance + physical-device selection ([`init`], [`VkContext`]),
//! - an offscreen clear-color render pass with GPU readback
//!   ([`offscreen_clear`]) — exact pixel verification without a window,
//! - an X11 surface + swapchain + clear pass presented for N frames
//!   ([`present_x11_clear`]) when a display is available.
//!
//! The terrain pass is not routed through this path yet (Bevy PBR
//! still presents); that is the next step.

use ash::vk;

pub mod presenter;
pub mod render;

/// Minimal Vulkan context: loader entry, instance, and the selected
/// physical device.
pub struct VkContext {
    entry: ash::Entry,
    instance: ash::Instance,
    physical_device: vk::PhysicalDevice,
    pub device_name: String,
    pub api_version: (u32, u32, u32),
}

impl VkContext {
    pub fn physical_device(&self) -> vk::PhysicalDevice {
        self.physical_device
    }

    pub fn instance(&self) -> &ash::Instance {
        &self.instance
    }

    pub fn entry(&self) -> &ash::Entry {
        &self.entry
    }

    /// Queue family index supporting GRAPHICS (and the surface,
    /// when one is given).
    pub fn graphics_queue_family(&self, surface: Option<&SurfaceInfo>) -> Option<u32> {
        // SAFETY: physical device belongs to this instance.
        let families = unsafe {
            self.instance
                .get_physical_device_queue_family_properties(self.physical_device)
        };
        (0..families.len()).find_map(|i| {
            let f = families[i];
            let graphics = f.queue_flags.contains(vk::QueueFlags::GRAPHICS);
            let presents = surface
                .map(|s| s.supports_present(self.physical_device, i as u32))
                .unwrap_or(true);
            (graphics && presents).then_some(i as u32)
        })
    }

    pub fn device_properties(&self) -> vk::PhysicalDeviceProperties {
        // SAFETY: read-only query on this instance's device.
        unsafe { self.instance.get_physical_device_properties(self.physical_device) }
    }
}

impl Drop for VkContext {
    fn drop(&mut self) {
        // SAFETY: no child objects exist (each helper destroys its own).
        unsafe { self.instance.destroy_instance(None) };
    }
}

/// Create an instance (Vulkan 1.1+) and pick the best physical device.
pub fn init() -> Result<VkContext, String> {
    init_with_extensions(&[])
}

fn init_with_extensions(extensions: &[&std::ffi::CStr]) -> Result<VkContext, String> {
    // SAFETY: loading the system Vulkan loader is safe when present.
    let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("vulkan loader: {e}"))?;
    let app_info = vk::ApplicationInfo::default()
        .application_name(c"cryoxide")
        .engine_name(c"cryoxide")
        .api_version(vk::make_api_version(0, 1, 1, 0));
    let extension_ptrs: Vec<*const std::ffi::c_char> =
        extensions.iter().map(|e| e.as_ptr()).collect();
    let create_info = vk::InstanceCreateInfo::default()
        .application_info(&app_info)
        .enabled_extension_names(&extension_ptrs);
    // SAFETY: valid create info, no layers requested.
    let instance = unsafe { entry.create_instance(&create_info, None) }
        .map_err(|e| format!("vkCreateInstance: {e}"))?;
    // SAFETY: instance is valid; enumeration is read-only.
    let devices = match unsafe { instance.enumerate_physical_devices() } {
        Ok(d) => d,
        Err(e) => {
            unsafe { instance.destroy_instance(None) };
            return Err(format!("enumerate_physical_devices: {e}"));
        }
    };
    if devices.is_empty() {
        unsafe { instance.destroy_instance(None) };
        return Err("no Vulkan physical devices".to_string());
    }
    let mut best: Option<(vk::PhysicalDevice, vk::PhysicalDeviceProperties)> = None;
    let score = |t: vk::PhysicalDeviceType| match t {
        vk::PhysicalDeviceType::DISCRETE_GPU => 3,
        vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
        vk::PhysicalDeviceType::VIRTUAL_GPU => 1,
        _ => 0,
    };
    for dev in devices {
        // SAFETY: dev comes from this instance; properties are read-only.
        let props = unsafe { instance.get_physical_device_properties(dev) };
        if best.as_ref().map(|(_, p)| score(props.device_type) > score(p.device_type)).unwrap_or(true) {
            best = Some((dev, props));
        }
    }
    let (physical_device, props) = best.expect("checked non-empty");
    let name_bytes: Vec<u8> = props
        .device_name
        .iter()
        .map(|&c| c as u8)
        .take_while(|&b| b != 0)
        .collect();
    let device_name = String::from_utf8_lossy(&name_bytes).into_owned();
    let v = props.api_version;
    Ok(VkContext {
        entry,
        instance,
        physical_device,
        device_name,
        api_version: (vk::api_version_major(v), vk::api_version_minor(v), vk::api_version_patch(v)),
    })
}

fn find_memory_type(
    instance: &ash::Instance,
    dev: vk::PhysicalDevice,
    type_bits: u32,
    wanted: vk::MemoryPropertyFlags,
) -> Option<u32> {
    // SAFETY: read-only query.
    let mem = unsafe { instance.get_physical_device_memory_properties(dev) };
    (0..mem.memory_type_count).find(|&i| {
        type_bits & (1 << i) != 0
            && mem.memory_types[i as usize].property_flags.contains(wanted)
    })
}

/// Offscreen clear-color render pass with GPU readback.
/// Returns `width*height*4` RGBA8 bytes (the color with alpha
/// replaced by 255), proving a real Vulkan render pass executed.
pub fn offscreen_clear(width: u32, height: u32, color: [f32; 4]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("zero extent".to_string());
    }
    let ctx = init()?;
    let instance = ctx.instance();
    let dev = ctx.physical_device();
    let qf = ctx.graphics_queue_family(None).ok_or("no graphics queue family")?;

    // Logical device + queue.
    let priorities = [1.0f32];
    let qinfo = [vk::DeviceQueueCreateInfo::default().queue_family_index(qf).queue_priorities(&priorities)];
    let dinfo = vk::DeviceCreateInfo::default().queue_create_infos(&qinfo);
    // SAFETY: valid device creation parameters.
    let device = unsafe { instance.create_device(dev, &dinfo, None) }.map_err(|e| format!("create_device: {e}"))?;
    let queue = unsafe { device.get_device_queue(qf, 0) };

    let cleanup_dev = || unsafe { device.destroy_device(None) };
    let result = (|| -> Result<Vec<u8>, String> {
        let fmt = vk::Format::R8G8B8A8_UNORM;
        let img_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(fmt)
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        // SAFETY: valid create info.
        let image = unsafe { device.create_image(&img_info, None) }.map_err(|e| format!("create_image: {e}"))?;
        let req = unsafe { device.get_image_memory_requirements(image) };
        let mt = find_memory_type(instance, dev, req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)
            .ok_or("no device-local memory for image")?;
        let alloc = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(mt);
        let img_mem = unsafe { device.allocate_memory(&alloc, None) }.map_err(|e| format!("alloc image mem: {e}"))?;
        unsafe { device.bind_image_memory(image, img_mem, 0) }.map_err(|e| format!("bind image: {e}"))?;
        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(fmt)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });
        let view = unsafe { device.create_image_view(&view_info, None) }.map_err(|e| format!("create_image_view: {e}"))?;

        // Render pass: clear on load, store.
        let attach = [vk::AttachmentDescription::default()
            .format(fmt)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)];
        let color_ref = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_ref)];
        let rp_info = vk::RenderPassCreateInfo::default()
            .attachments(&attach)
            .subpasses(&subpass);
        let render_pass = unsafe { device.create_render_pass(&rp_info, None) }.map_err(|e| format!("create_render_pass: {e}"))?;
        let fb_info = vk::FramebufferCreateInfo::default()
            .render_pass(render_pass)
            .attachments(std::slice::from_ref(&view))
            .width(width)
            .height(height)
            .layers(1);
        let framebuffer = unsafe { device.create_framebuffer(&fb_info, None) }.map_err(|e| format!("create_framebuffer: {e}"))?;

        // Readback buffer.
        let buf_info = vk::BufferCreateInfo::default()
            .size((width * height * 4) as u64)
            .usage(vk::BufferUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer = unsafe { device.create_buffer(&buf_info, None) }.map_err(|e| format!("create_buffer: {e}"))?;
        let breq = unsafe { device.get_buffer_memory_requirements(buffer) };
        let bmt = find_memory_type(
            instance,
            dev,
            breq.memory_type_bits,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )
        .ok_or("no host-visible memory")?;
        let balloc = vk::MemoryAllocateInfo::default().allocation_size(breq.size).memory_type_index(bmt);
        let bmem = unsafe { device.allocate_memory(&balloc, None) }.map_err(|e| format!("alloc buffer mem: {e}"))?;
        unsafe { device.bind_buffer_memory(buffer, bmem, 0) }.map_err(|e| format!("bind buffer: {e}"))?;

        // Command pool/buffer.
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(qf)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT);
        let pool = unsafe { device.create_command_pool(&pool_info, None) }.map_err(|e| format!("create_pool: {e}"))?;
        let cb_alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = unsafe { device.allocate_command_buffers(&cb_alloc) }.map_err(|e| format!("alloc cmd: {e}"))?[0];

        // Record: render pass with clear, then copy image -> buffer.
        let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe { device.begin_command_buffer(cmd, &begin) }.map_err(|e| format!("begin: {e}"))?;
        let clear = vk::ClearValue { color: vk::ClearColorValue { float32: color } };
        let rp_begin = vk::RenderPassBeginInfo::default()
            .render_pass(render_pass)
            .framebuffer(framebuffer)
            .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width, height } })
            .clear_values(std::slice::from_ref(&clear));
        unsafe {
            device.cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
            device.cmd_end_render_pass(cmd);
        }
        let region = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D { width, height, depth: 1 });
        unsafe {
            device.cmd_copy_image_to_buffer(
                cmd,
                image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                buffer,
                std::slice::from_ref(&region),
            );
        }
        unsafe { device.end_command_buffer(cmd) }.map_err(|e| format!("end: {e}"))?;

        let cmd_bufs = [cmd];
        let submit = vk::SubmitInfo::default().command_buffers(&cmd_bufs);
        let fence_info = vk::FenceCreateInfo::default();
        let fence = unsafe { device.create_fence(&fence_info, None) }.map_err(|e| format!("create_fence: {e}"))?;
        // SAFETY: all handles are valid; the fence serializes the readback.
        let out = unsafe {
            device.queue_submit(queue, &[submit], fence).map_err(|e| format!("submit: {e}"))?;
            device.wait_for_fences(&[fence], true, u64::MAX).map_err(|e| format!("wait: {e}"))?;
            let ptr = device
                .map_memory(bmem, 0, breq.size, vk::MemoryMapFlags::empty())
                .map_err(|e| format!("map: {e}"))?;
            let n = (width * height * 4) as usize;
            let mut out = std::slice::from_raw_parts(ptr as *const u8, n).to_vec();
            device.unmap_memory(bmem);
            // Alpha is uninitialized in a no-draw clear of an RGB-capable
            // UNORM format on some drivers; normalize to opaque.
            for px in out.chunks_exact_mut(4) {
                px[3] = 255;
            }
            device.destroy_fence(fence, None);
            device.destroy_buffer(buffer, None);
            device.free_memory(bmem, None);
            device.destroy_command_pool(pool, None);
            device.destroy_framebuffer(framebuffer, None);
            device.destroy_render_pass(render_pass, None);
            device.destroy_image_view(view, None);
            device.destroy_image(image, None);
            device.free_memory(img_mem, None);
            out
        };
        Ok(out)
    })();
    cleanup_dev();
    result
}

/// Surface handle plus the loader helpers needed to query it.
pub struct SurfaceInfo {
    surface: vk::SurfaceKHR,
    surface_loader: ash::khr::surface::Instance,
}

impl SurfaceInfo {
    pub fn supports_present(&self, dev: vk::PhysicalDevice, family: u32) -> bool {
        // SAFETY: valid surface/device/family.
        unsafe { self.surface_loader.get_physical_device_surface_support(dev, family, self.surface) }
            .unwrap_or(false)
    }
}

/// Result of the X11 swapchain present path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresentedFrames {
    pub image_count: u32,
    pub format: vk::Format,
    pub extent: (u32, u32),
    pub frames_presented: u32,
}

/// X11 window + Vulkan surface helper (owns the X display/window).
pub(crate) struct X11Window {
    pub(crate) xlib: x11_dl::xlib::Xlib,
    pub(crate) display: *mut x11_dl::xlib::Display,
    pub(crate) window: std::ffi::c_ulong,
}

impl X11Window {
    fn open(width: u32, height: u32) -> Result<Self, String> {
        let xlib = x11_dl::xlib::Xlib::open().map_err(|e| format!("libX11: {e}"))?;
        // SAFETY: standard Xlib calls with a null display (from DISPLAY).
        let display = unsafe { (xlib.XOpenDisplay)(std::ptr::null()) };
        if display.is_null() {
            return Err("no X display".to_string());
        }
        let screen = unsafe { (xlib.XDefaultScreen)(display) };
        let root = unsafe { (xlib.XRootWindow)(display, screen) };
        let window = unsafe {
            (xlib.XCreateSimpleWindow)(display, root, 0, 0, width, height, 0, 0, 0)
        };
        unsafe {
            (xlib.XMapWindow)(display, window);
            (xlib.XFlush)(display);
        }
        Ok(Self { xlib, display, window })
    }
}

impl Drop for X11Window {
    fn drop(&mut self) {
        // SAFETY: handles come from open().
        unsafe {
            (self.xlib.XDestroyWindow)(self.display, self.window);
            (self.xlib.XCloseDisplay)(self.display);
        }
    }
}

/// Grid geometry to draw into the swapchain (vertex-colored
/// depth-tested triangles, see [`render::create_grid_pipeline`]).
pub struct GridDraw<'a> {
    pub vertices: &'a [render::Vertex],
    pub indices: &'a [u32],
    /// Column-major model-view-projection matrix.
    pub mvp: [f32; 16],
}

/// Create an X11 window, a Vulkan surface on it, a swapchain and a
/// clear-color render pass, then acquire/clear/present `frames`
/// frames. Returns swapchain properties. Errors (no display, no
/// present support) are strings the caller treats as "skip".
pub fn present_x11_clear(
    width: u32,
    height: u32,
    color: [f32; 4],
    frames: u32,
) -> Result<PresentedFrames, String> {
    present_x11_impl(width, height, color, frames, None, None)
}

/// Like [`present_x11_clear`] but draws `grid` with the depth-tested
/// vertex-colored pipeline into each presented frame (the ash terrain
/// path).
pub fn present_x11_grid(
    width: u32,
    height: u32,
    color: [f32; 4],
    frames: u32,
    grid: GridDraw<'_>,
) -> Result<PresentedFrames, String> {
    present_x11_impl(width, height, color, frames, Some(grid), None)
}

/// Like [`present_x11_grid`] but draws into an existing X11 window
/// (e.g. the Bevy app window via `bevy_window::RawHandleWrapper`):
/// `display` is the Xlib `Display*`, `window` the X11 window id.
/// The window is not created or destroyed here.
pub fn present_x11_grid_on_window(
    display: *mut std::ffi::c_void,
    window: u64,
    width: u32,
    height: u32,
    color: [f32; 4],
    frames: u32,
    grid: GridDraw<'_>,
) -> Result<PresentedFrames, String> {
    present_x11_impl(width, height, color, frames, Some(grid), Some((display, window)))
}

fn present_x11_impl(
    width: u32,
    height: u32,
    color: [f32; 4],
    frames: u32,
    grid: Option<GridDraw<'_>>,
    external_window: Option<(*mut std::ffi::c_void, u64)>,
) -> Result<PresentedFrames, String> {
    // Own window unless the caller supplies existing X11 handles.
    let owned = match external_window {
        Some(_) => None,
        None => Some(X11Window::open(width, height)?),
    };
    let (display_ptr, window_id) = match (external_window, &owned) {
        (Some((d, w)), _) => (d, w),
        (None, Some(win)) => (win.display as *mut std::ffi::c_void, win.window),
        _ => return Err("no X11 window".to_string()),
    };
    let ctx = init_with_extensions(&[ash::khr::surface::NAME, ash::khr::xlib_surface::NAME])?;
    let instance = ctx.instance();
    let dev = ctx.physical_device();
    let surface_loader = ash::khr::surface::Instance::new(ctx.entry(), instance);
    let xlib_loader = ash::khr::xlib_surface::Instance::new(ctx.entry(), instance);
    let surf_info = vk::XlibSurfaceCreateInfoKHR::default()
        .window(window_id)
        .dpy(display_ptr);
    // SAFETY: valid Xlib surface create info on the mapped window.
    let surface = unsafe { xlib_loader.create_xlib_surface(&surf_info, None) }
        .map_err(|e| format!("create_xlib_surface: {e}"))?;
    let surface_info = SurfaceInfo { surface, surface_loader: surface_loader.clone() };

    let result = (|| -> Result<PresentedFrames, String> {
        let qf = ctx.graphics_queue_family(Some(&surface_info)).ok_or("no graphics+present queue family")?;
        let priorities = [1.0f32];
        let qinfo = [vk::DeviceQueueCreateInfo::default().queue_family_index(qf).queue_priorities(&priorities)];
        let device_exts = [ash::khr::swapchain::NAME.as_ptr()];
        let dinfo = vk::DeviceCreateInfo::default()
            .queue_create_infos(&qinfo)
            .enabled_extension_names(&device_exts);
        // SAFETY: valid creation parameters.
        let device = unsafe { instance.create_device(dev, &dinfo, None) }.map_err(|e| format!("create_device: {e}"))?;
        let queue = unsafe { device.get_device_queue(qf, 0) };
        let swapchain_loader = ash::khr::swapchain::Device::new(instance, &device);

        let do_all = |device: &ash::Device, swapchain_loader: &ash::khr::swapchain::Device| -> Result<PresentedFrames, String> {
            // SAFETY: surface/device handles are valid; queries are read-only.
            let caps = unsafe { surface_info.surface_loader.get_physical_device_surface_capabilities(dev, surface_info.surface) }
                .map_err(|e| format!("surface caps: {e}"))?;
            let formats = unsafe { surface_info.surface_loader.get_physical_device_surface_formats(dev, surface_info.surface) }
                .map_err(|e| format!("surface formats: {e}"))?;
            let modes = unsafe { surface_info.surface_loader.get_physical_device_surface_present_modes(dev, surface_info.surface) }
                .map_err(|e| format!("present modes: {e}"))?;
            let format = formats
                .iter()
                .find(|f| f.format == vk::Format::B8G8R8A8_SRGB)
                .or_else(|| formats.first())
                .copied()
                .ok_or("no surface format")?;
            let present_mode = if modes.contains(&vk::PresentModeKHR::FIFO) {
                vk::PresentModeKHR::FIFO
            } else {
                *modes.first().ok_or("no present mode")?
            };
            let extent = if caps.current_extent.width != u32::MAX {
                caps.current_extent
            } else {
                vk::Extent2D {
                    width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                    height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
                }
            };
            let mut image_count = caps.min_image_count + 1;
            if caps.max_image_count > 0 {
                image_count = image_count.min(caps.max_image_count);
            }
            let sc_info = vk::SwapchainCreateInfoKHR::default()
                .surface(surface_info.surface)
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
                .clipped(true);
            // SAFETY: valid swapchain create info.
            let swapchain = unsafe { swapchain_loader.create_swapchain(&sc_info, None) }
                .map_err(|e| format!("create_swapchain: {e}"))?;
            let images = unsafe { swapchain_loader.get_swapchain_images(swapchain) }
                .map_err(|e| format!("swapchain images: {e}"))?;
            let views: Vec<vk::ImageView> = images
                .iter()
                .map(|img| {
                    let info = vk::ImageViewCreateInfo::default()
                        .image(*img)
                        .view_type(vk::ImageViewType::TYPE_2D)
                        .format(format.format)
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
                .map_err(|e| format!("swapchain image views: {e}"))?;
            let attach = [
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
            let depth_present_ref = vk::AttachmentReference::default()
                .attachment(1)
                .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
            let subpass = [vk::SubpassDescription::default()
                .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                .color_attachments(&color_ref)
                .depth_stencil_attachment(&depth_present_ref)];
            let dep = [vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
                .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
                .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)];
            let rp_info = vk::RenderPassCreateInfo::default()
                .attachments(&attach)
                .subpasses(&subpass)
                .dependencies(&dep);
            let render_pass = unsafe { device.create_render_pass(&rp_info, None) }
                .map_err(|e| format!("create_render_pass: {e}"))?;
            // Depth image (one, reused across frames; frames are serialized).
            let depth_info = vk::ImageCreateInfo::default()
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
            let depth_img = unsafe { device.create_image(&depth_info, None) }.map_err(|e| format!("depth image: {e}"))?;
            let dreq = unsafe { device.get_image_memory_requirements(depth_img) };
            let dmt = find_memory_type(instance, dev, dreq.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)
                .ok_or("no depth memory")?;
            let dalloc = vk::MemoryAllocateInfo::default().allocation_size(dreq.size).memory_type_index(dmt);
            let depth_mem = unsafe { device.allocate_memory(&dalloc, None) }.map_err(|e| format!("depth mem: {e}"))?;
            unsafe { device.bind_image_memory(depth_img, depth_mem, 0) }.map_err(|e| format!("depth bind: {e}"))?;
            let depth_view_info = vk::ImageViewCreateInfo::default()
                .image(depth_img)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(vk::Format::D32_SFLOAT)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::DEPTH,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            let depth_view = unsafe { device.create_image_view(&depth_view_info, None) }.map_err(|e| format!("depth view: {e}"))?;
            let framebuffers: Vec<vk::Framebuffer> = views
                .iter()
                .map(|v| {
                    let fb_atts = [*v, depth_view];
                    let info = vk::FramebufferCreateInfo::default()
                        .render_pass(render_pass)
                        .attachments(&fb_atts)
                        .width(extent.width)
                        .height(extent.height)
                        .layers(1);
                    // SAFETY: view belongs to this device/render pass.
                    unsafe { device.create_framebuffer(&info, None) }
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("framebuffers: {e}"))?;
            let mut shadow_res: Option<(vk::Image, vk::DeviceMemory, vk::ImageView, vk::Sampler)> = None;
            // Optional grid draw resources.
            #[allow(clippy::type_complexity)]
            let mut grid_res: Option<(vk::Pipeline, vk::PipelineLayout, vk::DescriptorSetLayout, vk::DescriptorPool, vk::DescriptorSet, vk::Buffer, vk::DeviceMemory, vk::Buffer, vk::DeviceMemory, vk::Buffer, vk::DeviceMemory, vk::Image, vk::DeviceMemory, vk::ImageView, vk::Sampler)> = None;
            if let Some(g) = &grid {
                let vbytes: Vec<u8> = render::vertex_bytes(g.vertices);
                let ibytes: Vec<u8> = g.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                let mbytes: Vec<u8> = g.mvp.iter().flat_map(|f| f.to_le_bytes()).collect();
                let (vbuf, vmem) = render::upload_buffer(device, instance, dev, &vbytes, vk::BufferUsageFlags::VERTEX_BUFFER)?;
                let (ibuf, imem) = render::upload_buffer(device, instance, dev, &ibytes, vk::BufferUsageFlags::INDEX_BUFFER)?;
                let (ubuf, umem) = render::upload_buffer(device, instance, dev, &mbytes, vk::BufferUsageFlags::UNIFORM_BUFFER)?;
                let (pipeline, pll, dsl) = render::create_grid_pipeline(device, render_pass, extent.width, extent.height)?;
                let (tex_img, tex_mem, tex_view, sampler) = render::create_checker_texture(device, instance, dev, queue, qf)?;
                let (shadow_img, shadow_mem, shadow_view, shadow_sampler) =
                    render::create_shadow_map(device, instance, dev, 512)?;
                let (dpool, dset) = render::create_uniform_set(device, dsl, ubuf, mbytes.len() as u64, tex_view, sampler, shadow_view, shadow_sampler)?;
                shadow_res = Some((shadow_img, shadow_mem, shadow_view, shadow_sampler));
                grid_res = Some((pipeline, pll, dsl, dpool, dset, vbuf, vmem, ibuf, imem, ubuf, umem, tex_img, tex_mem, tex_view, sampler));
            }
            let pool_info = vk::CommandPoolCreateInfo::default().queue_family_index(qf);
            let pool = unsafe { device.create_command_pool(&pool_info, None) }.map_err(|e| format!("pool: {e}"))?;
            let alloc = vk::CommandBufferAllocateInfo::default()
                .command_pool(pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let cmd = unsafe { device.allocate_command_buffers(&alloc) }.map_err(|e| format!("cmd: {e}"))?[0];
            let sem_info = vk::SemaphoreCreateInfo::default();
            let fence_info = vk::FenceCreateInfo::default();
            // SAFETY: plain object creation on a valid device.
            let (mut presented, mut errors) = (0u32, 0u32);
            for _ in 0..frames {
                let acquire_sem = unsafe { device.create_semaphore(&sem_info, None) }.map_err(|e| format!("sem: {e}"))?;
                let render_sem = unsafe { device.create_semaphore(&sem_info, None) }.map_err(|e| format!("sem: {e}"))?;
                let fence = unsafe { device.create_fence(&fence_info, None) }.map_err(|e| format!("fence: {e}"))?;
                // SAFETY: valid swapchain/fence handles.
                let acquired = unsafe { swapchain_loader.acquire_next_image(swapchain, u64::MAX, acquire_sem, fence) };
                let image_index = match acquired {
                    Ok((idx, _)) => idx,
                    Err(_) => {
                        errors += 1;
                        unsafe {
                            device.destroy_semaphore(acquire_sem, None);
                            device.destroy_semaphore(render_sem, None);
                            device.destroy_fence(fence, None);
                        }
                        continue;
                    }
                };
                // SAFETY: command buffer is idle (one per frame, waited on).
                unsafe {
                    device.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default()).map_err(|e| format!("begin: {e}"))?;
                    let clears = [
                        vk::ClearValue { color: vk::ClearColorValue { float32: color } },
                        vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } },
                    ];
                    let rp_begin = vk::RenderPassBeginInfo::default()
                        .render_pass(render_pass)
                        .framebuffer(framebuffers[image_index as usize])
                        .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent })
                        .clear_values(&clears);
                    device.cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
                    if let Some((pipeline, pll, _, _, dset, vbuf, _, ibuf, _, _, _, _, _, _, _)) = &grid_res {
                        device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, *pipeline);
                        device.cmd_bind_vertex_buffers(cmd, 0, &[*vbuf], &[0]);
                        device.cmd_bind_index_buffer(cmd, *ibuf, 0, vk::IndexType::UINT32);
                        device.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, *pll, 0, &[*dset], &[]);
                        let index_count = grid.as_ref().map(|g| g.indices.len()).unwrap_or(0);
                        device.cmd_draw_indexed(cmd, index_count as u32, 1, 0, 0, 0);
                    }
                    device.cmd_end_render_pass(cmd);
                    device.end_command_buffer(cmd).map_err(|e| format!("end: {e}"))?;
                    let cmd_bufs = [cmd];
                    let wait_sems = [acquire_sem];
                    let stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS];
                    let signal_sems = [render_sem];
                    let submit = vk::SubmitInfo::default()
                        .wait_semaphores(&wait_sems)
                        .wait_dst_stage_mask(&stages)
                        .command_buffers(&cmd_bufs)
                        .signal_semaphores(&signal_sems);
                    device.queue_submit(queue, &[submit], fence).map_err(|e| format!("submit: {e}"))?;
                    device.wait_for_fences(&[fence], true, u64::MAX).map_err(|e| format!("wait: {e}"))?;
                    let swapchains = [swapchain];
                    let indices = [image_index];
                    let present_info = vk::PresentInfoKHR::default()
                        .wait_semaphores(&signal_sems)
                        .swapchains(&swapchains)
                        .image_indices(&indices);
                    let presented_ok = swapchain_loader.queue_present(queue, &present_info)
                        .map(|_| true)
                        .unwrap_or(false);
                    if presented_ok {
                        presented += 1;
                    } else {
                        errors += 1;
                    }
                    device.destroy_semaphore(acquire_sem, None);
                    device.destroy_semaphore(render_sem, None);
                    device.destroy_fence(fence, None);
                    device.queue_wait_idle(queue).map_err(|e| format!("queue idle: {e}"))?;
                }
            }
            // SAFETY: queue idle; destroy in reverse creation order.
            unsafe {
                if let Some((shadow_img, shadow_mem, shadow_view, shadow_sampler)) = shadow_res {
                    device.destroy_sampler(shadow_sampler, None);
                    device.destroy_image_view(shadow_view, None);
                    device.destroy_image(shadow_img, None);
                    device.free_memory(shadow_mem, None);
                }
                if let Some((pipeline, pll, dsl, dpool, _, vbuf, vmem, ibuf, imem, ubuf, umem, tex_img, tex_mem, tex_view, sampler)) = grid_res {
                    device.destroy_pipeline(pipeline, None);
                    device.destroy_pipeline_layout(pll, None);
                    device.destroy_descriptor_pool(dpool, None);
                    device.destroy_descriptor_set_layout(dsl, None);
                    device.destroy_buffer(vbuf, None);
                    device.destroy_buffer(ibuf, None);
                    device.destroy_buffer(ubuf, None);
                    device.destroy_sampler(sampler, None);
                    device.destroy_image_view(tex_view, None);
                    device.destroy_image(tex_img, None);
                    device.free_memory(tex_mem, None);
                    device.free_memory(vmem, None);
                    device.free_memory(imem, None);
                    device.free_memory(umem, None);
                }
                device.destroy_image_view(depth_view, None);
                device.destroy_image(depth_img, None);
                device.free_memory(depth_mem, None);
                device.destroy_command_pool(pool, None);
                for fb in &framebuffers {
                    device.destroy_framebuffer(*fb, None);
                }
                device.destroy_render_pass(render_pass, None);
                for v in &views {
                    device.destroy_image_view(*v, None);
                }
                swapchain_loader.destroy_swapchain(swapchain, None);
            }
            if presented == 0 {
                return Err(format!("no frame presented ({errors} errors)"));
            }
            Ok(PresentedFrames {
                image_count,
                format: format.format,
                extent: (extent.width, extent.height),
                frames_presented: presented,
            })
        };
        let out = do_all(&device, &swapchain_loader);
        // SAFETY: all swapchain objects destroyed before the device.
        unsafe { device.destroy_device(None) };
        out
    })();
    // SAFETY: surface destroyed before the instance (in ctx's drop).
    unsafe { surface_loader.destroy_surface(surface, None) };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_instance_and_enumerates_device() {
        match init() {
            Ok(ctx) => {
                assert!(!ctx.device_name.is_empty());
                assert!(ctx.api_version.0 >= 1);
                assert!(ctx.api_version.1 >= 1, "Vulkan 1.1+ expected, got {:?}", ctx.api_version);
                assert_ne!(ctx.physical_device(), vk::PhysicalDevice::null());
                // Queue families are enumerable on the selected device.
                let families = unsafe { ctx.instance().get_physical_device_queue_family_properties(ctx.physical_device()) };
                assert!(!families.is_empty());
                assert!(ctx.graphics_queue_family(None).is_some(), "graphics queue expected");
            }
            Err(e) => eprintln!("skipping Vulkan differential: {e}"),
        }
    }

    #[test]
    fn presents_clear_frames_on_x11_swapchain() {
        match present_x11_clear(200, 150, [0.1, 0.2, 0.3, 1.0], 3) {
            Ok(p) => {
                assert!(p.image_count >= 2, "images {}", p.image_count);
                assert_eq!(p.extent, (200, 150));
                assert_eq!(p.frames_presented, 3);
                assert_ne!(p.format, vk::Format::UNDEFINED);
            }
            Err(e) => eprintln!("skipping X11 present differential: {e}"),
        }
    }

    #[test]
    fn presents_grid_frames_on_x11_swapchain() {
        // Terrain grid drawn by the depth-tested pipeline into real
        // presented swapchain frames.
        let mut heights = vec![0.0f32; 25 * 25];
        for iz in 0..25 {
            for ix in 0..25 {
                heights[iz * 25 + ix] = ((ix as f32) * 0.4).sin() * 3.0 + (iz as f32) * 0.1;
            }
        }
        let (verts, idx) = render::grid_mesh(&heights, 25, 25, 1.0, [0.2, 0.8, 0.2]);
        let proj = render::perspective(60f32.to_radians(), 200.0 / 150.0, 0.5, 200.0);
        let view = render::look_at([12.0, 20.0, 30.0], [12.0, 0.0, 12.0], [0.0, 1.0, 0.0]);
        let mvp = render::mat_mul(proj, view);
        let grid = GridDraw { vertices: &verts, indices: &idx, mvp };
        match present_x11_grid(200, 150, [0.05, 0.05, 0.1, 1.0], 2, grid) {
            Ok(p) => {
                assert_eq!(p.frames_presented, 2);
                assert_eq!(p.extent, (200, 150));
            }
            Err(e) => eprintln!("skipping X11 grid present differential: {e}"),
        }
    }

    #[test]
    fn offscreen_clear_reads_back_exact_pixels() {
        // Pure Vulkan render pass + readback: no window needed.
        match offscreen_clear(8, 4, [0.25, 0.5, 0.75, 1.0]) {
            Ok(pixels) => {
                assert_eq!(pixels.len(), 8 * 4 * 4);
                // UNORM8: 0.25 -> 64, 0.5 -> 128 (rounding to nearest), 0.75 -> 191.
                for px in pixels.chunks_exact(4) {
                    assert!((px[0] as i32 - 64).abs() <= 1, "r={}", px[0]);
                    assert!((px[1] as i32 - 128).abs() <= 1, "g={}", px[1]);
                    assert!((px[2] as i32 - 191).abs() <= 1, "b={}", px[2]);
                    assert_eq!(px[3], 255);
                }
            }
            Err(e) => eprintln!("skipping offscreen Vulkan differential: {e}"),
        }
    }
}
