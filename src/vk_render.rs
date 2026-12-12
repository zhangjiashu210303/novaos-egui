//! Render egui's tessellated meshes through the kernel's software Vulkan.
//!
//! This is a real Vulkan 1.0 code path: instance, physical device, device,
//! queue, buffer + memory, images uploaded through the device, a graphics
//! pipeline with an explicit vertex layout, and a recorded command buffer that
//! is submitted to the queue.  NovaOS's device is a CPU rasterizer behind the
//! API, so shaders are not executed: the pipeline is fixed-function and the
//! finished MVP arrives as a push constant (64 bytes) — exactly what the
//! kernel's `vkCmdPushConstants` records.
//!
//! Vertex layout (20 bytes, matching the kernel's UI pipeline):
//!   offset  0: position.xy  (f32, pixels)
//!   offset  8: uv.xy        (f32, normalised)
//!   offset 16: colour RGBA8 (premultiplied, as egui produces it)

#![allow(non_snake_case, non_camel_case_types, dead_code)]

use crate::raster;
use egui::epaint::Primitive;
use egui::{ClippedPrimitive, TextureId};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;

pub type VkResult = i32;
pub type VkFlags = u32;
pub type VkBool32 = u32;
pub type VkDeviceSize = u64;
pub type VkInstance = *mut c_void;
pub type VkPhysicalDevice = *mut c_void;
pub type VkDevice = *mut c_void;
pub type VkQueue = *mut c_void;
pub type VkBuffer = *mut c_void;
pub type VkDeviceMemory = *mut c_void;
pub type VkImage = *mut c_void;
pub type VkImageView = *mut c_void;
pub type VkRenderPass = *mut c_void;
pub type VkFramebuffer = *mut c_void;
pub type VkShaderModule = *mut c_void;
pub type VkPipelineLayout = *mut c_void;
pub type VkPipeline = *mut c_void;
pub type VkCommandPool = *mut c_void;
pub type VkCommandBuffer = *mut c_void;
pub type VkSemaphore = *mut c_void;
pub type VkFence = *mut c_void;

pub const VK_SUCCESS: VkResult = 0;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtent2D {
    pub width: u32,
    pub height: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkExtent3D {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkOffset2D {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkRect2D {
    pub offset: VkOffset2D,
    pub extent: VkExtent2D,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkViewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

#[repr(C)]
pub struct VkApplicationInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub p_application_name: *const u8,
    pub application_version: u32,
    pub p_engine_name: *const u8,
    pub engine_version: u32,
    pub api_version: u32,
}

#[repr(C)]
pub struct VkInstanceCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub p_application_info: *const VkApplicationInfo,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const u8,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const u8,
}

#[repr(C)]
pub struct VkDeviceCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub queue_create_info_count: u32,
    pub p_queue_create_infos: *const c_void,
    pub enabled_layer_count: u32,
    pub pp_enabled_layer_names: *const *const u8,
    pub enabled_extension_count: u32,
    pub pp_enabled_extension_names: *const *const u8,
    pub p_enabled_features: *const c_void,
}

#[repr(C)]
pub struct VkBufferCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub size: VkDeviceSize,
    pub usage: VkFlags,
    pub sharing_mode: u32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
}

#[repr(C)]
pub struct VkMemoryRequirements {
    pub size: VkDeviceSize,
    pub alignment: VkDeviceSize,
    pub memory_type_bits: u32,
}

#[repr(C)]
pub struct VkMemoryAllocateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub allocation_size: VkDeviceSize,
    pub memory_type_index: u32,
}

#[repr(C)]
pub struct VkImageCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub image_type: u32,
    pub format: u32,
    pub extent: VkExtent3D,
    pub mip_levels: u32,
    pub array_layers: u32,
    pub samples: u32,
    pub tiling: u32,
    pub usage: VkFlags,
    pub sharing_mode: u32,
    pub queue_family_index_count: u32,
    pub p_queue_family_indices: *const u32,
    pub initial_layout: u32,
}

#[repr(C)]
pub struct VkRenderPassCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub attachment_count: u32,
    pub p_attachments: *const c_void,
    pub subpass_count: u32,
    pub p_subpasses: *const c_void,
    pub dependency_count: u32,
    pub p_dependencies: *const c_void,
}

#[repr(C)]
pub struct VkFramebufferCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub render_pass: VkRenderPass,
    pub attachment_count: u32,
    pub p_attachments: *const VkImageView,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}

#[repr(C)]
pub struct VkShaderModuleCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub code_size: usize,
    pub p_code: *const u32,
}

#[repr(C)]
pub struct VkPipelineLayoutCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub set_layout_count: u32,
    pub p_set_layouts: *const c_void,
    pub push_constant_range_count: u32,
    pub p_push_constant_ranges: *const c_void,
}

#[repr(C)]
pub struct VkVertexInputBindingDescription {
    pub binding: u32,
    pub stride: u32,
    pub input_rate: u32,
}

#[repr(C)]
pub struct VkVertexInputAttributeDescription {
    pub location: u32,
    pub binding: u32,
    pub format: u32,
    pub offset: u32,
}

#[repr(C)]
pub struct VkPipelineVertexInputStateCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub vertex_binding_description_count: u32,
    pub p_vertex_binding_descriptions: *const VkVertexInputBindingDescription,
    pub vertex_attribute_description_count: u32,
    pub p_vertex_attribute_descriptions: *const VkVertexInputAttributeDescription,
}

#[repr(C)]
pub struct VkGraphicsPipelineCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub stage_count: u32,
    pub p_stages: *const c_void,
    pub p_vertex_input_state: *const c_void,
    pub p_input_assembly_state: *const c_void,
    pub p_tessellation_state: *const c_void,
    pub p_viewport_state: *const c_void,
    pub p_rasterization_state: *const c_void,
    pub p_multisample_state: *const c_void,
    pub p_depth_stencil_state: *const c_void,
    pub p_color_blend_state: *const c_void,
    pub p_dynamic_state: *const c_void,
    pub layout: VkPipelineLayout,
    pub render_pass: VkRenderPass,
    pub subpass: u32,
    pub base_pipeline_handle: VkPipeline,
    pub base_pipeline_index: i32,
}

#[repr(C)]
pub struct VkCommandPoolCreateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub queue_family_index: u32,
}

#[repr(C)]
pub struct VkCommandBufferAllocateInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub command_pool: VkCommandPool,
    pub level: u32,
    pub command_buffer_count: u32,
}

#[repr(C)]
pub struct VkCommandBufferBeginInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub flags: VkFlags,
    pub p_inheritance_info: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearColorValue {
    pub float32: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VkClearDepthStencilValue {
    pub depth: f32,
    pub stencil: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union VkClearValue {
    pub color: VkClearColorValue,
    pub depth_stencil: VkClearDepthStencilValue,
}

#[repr(C)]
pub struct VkRenderPassBeginInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub render_pass: VkRenderPass,
    pub framebuffer: VkFramebuffer,
    pub render_area: VkRect2D,
    pub clear_value_count: u32,
    pub p_clear_values: *const VkClearValue,
}

#[repr(C)]
pub struct VkSubmitInfo {
    pub s_type: u32,
    pub p_next: *const c_void,
    pub wait_semaphore_count: u32,
    pub p_wait_semaphores: *const VkSemaphore,
    pub p_wait_dst_stage_mask: *const VkFlags,
    pub command_buffer_count: u32,
    pub p_command_buffers: *const VkCommandBuffer,
    pub signal_semaphore_count: u32,
    pub p_signal_semaphores: *const VkSemaphore,
}

extern "C" {
    fn vkCreateInstance(info: *const VkInstanceCreateInfo, alloc: *const c_void, out: *mut VkInstance) -> VkResult;
    fn vkEnumeratePhysicalDevices(inst: VkInstance, count: *mut u32, devices: *mut VkPhysicalDevice) -> VkResult;
    fn vkCreateDevice(phys: VkPhysicalDevice, info: *const VkDeviceCreateInfo, alloc: *const c_void, out: *mut VkDevice) -> VkResult;
    fn vkGetDeviceQueue(dev: VkDevice, family: u32, index: u32, out: *mut VkQueue);
    fn vkCreateBuffer(dev: VkDevice, info: *const VkBufferCreateInfo, alloc: *const c_void, out: *mut VkBuffer) -> VkResult;
    fn vkGetBufferMemoryRequirements(dev: VkDevice, buf: VkBuffer, req: *mut VkMemoryRequirements);
    fn vkAllocateMemory(dev: VkDevice, info: *const VkMemoryAllocateInfo, alloc: *const c_void, out: *mut VkDeviceMemory) -> VkResult;
    fn vkBindBufferMemory(dev: VkDevice, buf: VkBuffer, mem: VkDeviceMemory, offset: VkDeviceSize) -> VkResult;
    fn vkMapMemory(dev: VkDevice, mem: VkDeviceMemory, offset: VkDeviceSize, size: VkDeviceSize, flags: u32, data: *mut *mut c_void) -> VkResult;
    fn vkCreateImage(dev: VkDevice, info: *const VkImageCreateInfo, alloc: *const c_void, out: *mut VkImage) -> VkResult;
    fn vkCreateRenderPass(dev: VkDevice, info: *const VkRenderPassCreateInfo, alloc: *const c_void, out: *mut VkRenderPass) -> VkResult;
    fn vkCreateFramebuffer(dev: VkDevice, info: *const VkFramebufferCreateInfo, alloc: *const c_void, out: *mut VkFramebuffer) -> VkResult;
    fn vkCreateShaderModule(dev: VkDevice, info: *const VkShaderModuleCreateInfo, alloc: *const c_void, out: *mut VkShaderModule) -> VkResult;
    fn vkCreatePipelineLayout(dev: VkDevice, info: *const VkPipelineLayoutCreateInfo, alloc: *const c_void, out: *mut VkPipelineLayout) -> VkResult;
    fn vkCreateGraphicsPipelines(dev: VkDevice, cache: *mut c_void, count: u32, infos: *const VkGraphicsPipelineCreateInfo, alloc: *const c_void, out: *mut VkPipeline) -> VkResult;
    fn vkCreateCommandPool(dev: VkDevice, info: *const VkCommandPoolCreateInfo, alloc: *const c_void, out: *mut VkCommandPool) -> VkResult;
    fn vkAllocateCommandBuffers(dev: VkDevice, info: *const VkCommandBufferAllocateInfo, out: *mut VkCommandBuffer) -> VkResult;
    fn vkBeginCommandBuffer(cmd: VkCommandBuffer, info: *const VkCommandBufferBeginInfo) -> VkResult;
    fn vkEndCommandBuffer(cmd: VkCommandBuffer) -> VkResult;
    fn vkCmdBeginRenderPass(cmd: VkCommandBuffer, info: *const VkRenderPassBeginInfo, contents: u32);
    fn vkCmdEndRenderPass(cmd: VkCommandBuffer);
    fn vkCmdBindPipeline(cmd: VkCommandBuffer, bind_point: u32, pipeline: VkPipeline);
    fn vkCmdBindVertexBuffers(cmd: VkCommandBuffer, first: u32, count: u32, buffers: *const VkBuffer, offsets: *const VkDeviceSize);
    fn vkCmdPushConstants(cmd: VkCommandBuffer, layout: VkPipelineLayout, stages: u32, offset: u32, size: u32, values: *const c_void);
    fn vkCmdDraw(cmd: VkCommandBuffer, vertex_count: u32, instance_count: u32, first_vertex: u32, first_instance: u32);
    fn vkQueueSubmit(queue: VkQueue, count: u32, submits: *const VkSubmitInfo, fence: VkFence) -> VkResult;
    fn vkDeviceWaitIdle(dev: VkDevice) -> VkResult;
    fn vkUploadImageNova(image: VkImage, rgba: *const c_void, w: u32, h: u32) -> VkResult;
    fn vkCmdBindTextureNova(cmd: VkCommandBuffer, image: VkImage);
    fn nova_vk_bind_window(id: i32);
}

const VK_BUFFER_USAGE_VERTEX_BUFFER_BIT: u32 = 0x0000_0080;
const VK_IMAGE_USAGE_SAMPLED_BIT: u32 = 0x0000_0004;
const VK_SHARING_MODE_EXCLUSIVE: u32 = 0;

const S_TYPE_RENDER_PASS: u32 = 38;
const S_TYPE_FRAMEBUFFER: u32 = 37;
const S_TYPE_SHADER_MODULE: u32 = 16;
const S_TYPE_PIPELINE_LAYOUT: u32 = 30;
const S_TYPE_GRAPHICS_PIPELINE: u32 = 19;
const S_TYPE_COMMAND_POOL: u32 = 39;
const S_TYPE_COMMAND_BUFFER_ALLOCATE: u32 = 40;
const S_TYPE_COMMAND_BUFFER_BEGIN: u32 = 42;
const S_TYPE_RENDER_PASS_BEGIN: u32 = 43;
const S_TYPE_SUBMIT: u32 = 4;
const S_TYPE_BUFFER: u32 = 12;
const S_TYPE_MEMORY_ALLOCATE: u32 = 2;
const S_TYPE_IMAGE: u32 = 14;
const S_TYPE_VERTEX_INPUT: u32 = 20;

const VK_PIPELINE_BIND_POINT_GRAPHICS: u32 = 0;
const VK_SHADER_STAGE_VERTEX_BIT: u32 = 0x0000_0001;
const VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL: u32 = 2;

/// A vertex is 20 bytes: pos.xy, uv.xy, RGBA8.
pub const VERTEX_BYTES: usize = 20;

pub struct VkRenderer {
    dev: VkDevice,
    queue: VkQueue,
    cmd: VkCommandBuffer,
    pipeline: VkPipeline,
    layout: VkPipelineLayout,
    render_pass: VkRenderPass,
    fb: VkFramebuffer,
    fb_w: u32,
    fb_h: u32,
    vb: VkBuffer,
    vptr: *mut u8,
    vcap: usize,
    images: HashMap<TextureId, VkImage>,
    dirty: Vec<TextureId>,
}

impl VkRenderer {
    pub fn new(win: i32, w: u32, h: u32) -> Option<Self> {
        unsafe {
            let mut inst: VkInstance = ptr::null_mut();
            let app = VkApplicationInfo {
                s_type: 0,
                p_next: ptr::null(),
                p_application_name: b"egui-on-novaos\0".as_ptr(),
                application_version: 1,
                p_engine_name: b"nova-vk\0".as_ptr(),
                engine_version: 1,
                api_version: 0x0040_0000,
            };
            let ici = VkInstanceCreateInfo {
                s_type: 1,
                p_next: ptr::null(),
                flags: 0,
                p_application_info: &app,
                enabled_layer_count: 0,
                pp_enabled_layer_names: ptr::null(),
                enabled_extension_count: 0,
                pp_enabled_extension_names: ptr::null(),
            };
            if vkCreateInstance(&ici, ptr::null(), &mut inst) != VK_SUCCESS {
                return None;
            }

            let mut phys: VkPhysicalDevice = ptr::null_mut();
            let mut n = 1u32;
            if vkEnumeratePhysicalDevices(inst, &mut n, &mut phys) != VK_SUCCESS || phys.is_null() {
                return None;
            }

            let dci = VkDeviceCreateInfo {
                s_type: 3,
                p_next: ptr::null(),
                flags: 0,
                queue_create_info_count: 0,
                p_queue_create_infos: ptr::null(),
                enabled_layer_count: 0,
                pp_enabled_layer_names: ptr::null(),
                enabled_extension_count: 0,
                pp_enabled_extension_names: ptr::null(),
                p_enabled_features: ptr::null(),
            };
            let mut dev: VkDevice = ptr::null_mut();
            if vkCreateDevice(phys, &dci, ptr::null(), &mut dev) != VK_SUCCESS {
                return None;
            }
            let mut queue: VkQueue = ptr::null_mut();
            vkGetDeviceQueue(dev, 0, 0, &mut queue);

            // Render pass + framebuffer: the target is the window surface the
            // kernel blits from, so the attachment list stays empty.
            let mut render_pass: VkRenderPass = ptr::null_mut();
            let rpci = VkRenderPassCreateInfo {
                s_type: S_TYPE_RENDER_PASS,
                p_next: ptr::null(),
                flags: 0,
                attachment_count: 0,
                p_attachments: ptr::null(),
                subpass_count: 0,
                p_subpasses: ptr::null(),
                dependency_count: 0,
                p_dependencies: ptr::null(),
            };
            if vkCreateRenderPass(dev, &rpci, ptr::null(), &mut render_pass) != VK_SUCCESS {
                return None;
            }
            let mut fb: VkFramebuffer = ptr::null_mut();
            let fbci = VkFramebufferCreateInfo {
                s_type: S_TYPE_FRAMEBUFFER,
                p_next: ptr::null(),
                flags: 0,
                render_pass,
                attachment_count: 0,
                p_attachments: ptr::null(),
                width: w,
                height: h,
                layers: 1,
            };
            if vkCreateFramebuffer(dev, &fbci, ptr::null(), &mut fb) != VK_SUCCESS {
                return None;
            }

            // Shader modules are accepted and ignored: the kernel pipeline is
            // fixed-function, so a minimal header is enough to satisfy the API.
            let spv: [u32; 5] = [0x0723_0203, 0x0001_0000, 0, 0, 0];
            let mut vs: VkShaderModule = ptr::null_mut();
            let smci = VkShaderModuleCreateInfo {
                s_type: S_TYPE_SHADER_MODULE,
                p_next: ptr::null(),
                flags: 0,
                code_size: 20,
                p_code: spv.as_ptr(),
            };
            vkCreateShaderModule(dev, &smci, ptr::null(), &mut vs);

            let mut layout: VkPipelineLayout = ptr::null_mut();
            let plci = VkPipelineLayoutCreateInfo {
                s_type: S_TYPE_PIPELINE_LAYOUT,
                p_next: ptr::null(),
                flags: 0,
                set_layout_count: 0,
                p_set_layouts: ptr::null(),
                push_constant_range_count: 1,
                p_push_constant_ranges: ptr::null(),
            };
            if vkCreatePipelineLayout(dev, &plci, ptr::null(), &mut layout) != VK_SUCCESS {
                return None;
            }

            // The 20-byte stride is what tells the kernel to take the 2D
            // textured UI path instead of the 3D vertex-colour one.
            let binding = VkVertexInputBindingDescription {
                binding: 0,
                stride: VERTEX_BYTES as u32,
                input_rate: 0,
            };
            let attrs = [
                VkVertexInputAttributeDescription { location: 0, binding: 0, format: 103, offset: 0 },  // R32G32_SFLOAT
                VkVertexInputAttributeDescription { location: 1, binding: 0, format: 103, offset: 8 },  // R32G32_SFLOAT
                VkVertexInputAttributeDescription { location: 2, binding: 0, format: 41, offset: 16 },  // R8G8B8A8_UNORM
            ];
            let vi = VkPipelineVertexInputStateCreateInfo {
                s_type: S_TYPE_VERTEX_INPUT,
                p_next: ptr::null(),
                flags: 0,
                vertex_binding_description_count: 1,
                p_vertex_binding_descriptions: &binding,
                vertex_attribute_description_count: attrs.len() as u32,
                p_vertex_attribute_descriptions: attrs.as_ptr(),
            };
            let gpci = VkGraphicsPipelineCreateInfo {
                s_type: S_TYPE_GRAPHICS_PIPELINE,
                p_next: ptr::null(),
                flags: 0,
                stage_count: 1,
                p_stages: ptr::null(),
                p_vertex_input_state: &vi as *const _ as *const c_void,
                p_input_assembly_state: ptr::null(),
                p_tessellation_state: ptr::null(),
                p_viewport_state: ptr::null(),
                p_rasterization_state: ptr::null(),
                p_multisample_state: ptr::null(),
                p_depth_stencil_state: ptr::null(),
                p_color_blend_state: ptr::null(),
                p_dynamic_state: ptr::null(),
                layout,
                render_pass,
                subpass: 0,
                base_pipeline_handle: ptr::null_mut(),
                base_pipeline_index: -1,
            };
            let mut pipeline: VkPipeline = ptr::null_mut();
            if vkCreateGraphicsPipelines(dev, ptr::null_mut(), 1, &gpci, ptr::null(), &mut pipeline) != VK_SUCCESS {
                return None;
            }

            let mut pool: VkCommandPool = ptr::null_mut();
            let cpci = VkCommandPoolCreateInfo {
                s_type: S_TYPE_COMMAND_POOL,
                p_next: ptr::null(),
                flags: 0,
                queue_family_index: 0,
            };
            vkCreateCommandPool(dev, &cpci, ptr::null(), &mut pool);

            let mut cmd: VkCommandBuffer = ptr::null_mut();
            let cbai = VkCommandBufferAllocateInfo {
                s_type: S_TYPE_COMMAND_BUFFER_ALLOCATE,
                p_next: ptr::null(),
                command_pool: pool,
                level: 0,
                command_buffer_count: 1,
            };
            if vkAllocateCommandBuffers(dev, &cbai, &mut cmd) != VK_SUCCESS {
                return None;
            }

            let vcap = 1 << 16;
            let (vb, vptr) = alloc_vertices(dev, vcap)?;

            nova_vk_bind_window(win);

            let mut r = Self {
                dev,
                queue,
                cmd,
                pipeline,
                layout,
                render_pass,
                fb,
                fb_w: w,
                fb_h: h,
                vb,
                vptr,
                vcap,
                images: HashMap::new(),
                dirty: Vec::new(),
            };
            r.bind_window(win);
            Some(r)
        }
    }

    pub fn bind_window(&mut self, win: i32) {
        unsafe { nova_vk_bind_window(win) };
    }

    pub fn mark_dirty(&mut self, id: TextureId) {
        if !self.dirty.contains(&id) {
            self.dirty.push(id);
        }
    }

    pub fn forget(&mut self, id: TextureId) {
        self.images.remove(&id);
        self.dirty.retain(|d| *d != id);
    }

    /// Upload every texture egui changed since the last frame.
    pub fn sync_textures(&mut self, textures: &raster::Textures) {
        for id in std::mem::take(&mut self.dirty) {
            let tex = match textures.get(id) {
                Some(t) => t,
                None => continue,
            };
            unsafe {
                let img = match self.images.get(&id) {
                    Some(i) => *i,
                    None => {
                        let ci = VkImageCreateInfo {
                            s_type: S_TYPE_IMAGE,
                            p_next: ptr::null(),
                            flags: 0,
                            image_type: 0,
                            format: 37, // VK_FORMAT_R8G8B8A8_UNORM
                            extent: VkExtent3D {
                                width: tex.w as u32,
                                height: tex.h as u32,
                                depth: 1,
                            },
                            mip_levels: 1,
                            array_layers: 1,
                            samples: 1,
                            tiling: 0,
                            usage: VK_IMAGE_USAGE_SAMPLED_BIT,
                            sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
                            queue_family_index_count: 0,
                            p_queue_family_indices: ptr::null(),
                            initial_layout: VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL,
                        };
                        let mut img: VkImage = ptr::null_mut();
                        if vkCreateImage(self.dev, &ci, ptr::null(), &mut img) != VK_SUCCESS {
                            continue;
                        }
                        self.images.insert(id, img);
                        img
                    }
                };
                vkUploadImageNova(
                    img,
                    tex.px.as_ptr() as *const c_void,
                    tex.w as u32,
                    tex.h as u32,
                );
            }
        }
    }

    fn ensure_vertices(&mut self, n: usize) -> bool {
        if n <= self.vcap {
            return true;
        }
        let cap = (self.vcap * 2).max(n);
        match unsafe { alloc_vertices(self.dev, cap) } {
            Some((vb, ptr)) => {
                self.vb = vb;
                self.vptr = ptr;
                self.vcap = cap;
                true
            }
            None => false,
        }
    }

    pub fn render(&mut self, w: usize, h: usize, prims: &[ClippedPrimitive], bg: [u8; 3]) {
        let mut total = 0usize;
        for p in prims {
            if let Primitive::Mesh(m) = &p.primitive {
                total += m.indices.len();
            }
        }
        if !self.ensure_vertices(total) || total == 0 {
            return;
        }

        // Pack the meshes into one vertex buffer; each mesh becomes one draw
        // call with its own sampler binding.
        let mut draws: Vec<(u32, u32, VkImage)> = Vec::with_capacity(prims.len());
        let mut base = 0usize;
        for p in prims {
            let mesh = match &p.primitive {
                Primitive::Mesh(m) => m,
                _ => continue,
            };
            if mesh.indices.is_empty() {
                continue;
            }
            let img = self.images.get(&mesh.texture_id).copied().unwrap_or(ptr::null_mut());
            for &idx in &mesh.indices {
                let v = &mesh.vertices[idx as usize];
                let c = v.color.to_array();
                unsafe {
                    let d = self.vptr.add(base * VERTEX_BYTES);
                    let f = d as *mut f32;
                    f.write(v.pos.x);
                    f.add(1).write(v.pos.y);
                    f.add(2).write(v.uv.x);
                    f.add(3).write(v.uv.y);
                    *d.add(16) = c[0];
                    *d.add(17) = c[1];
                    *d.add(18) = c[2];
                    *d.add(19) = c[3];
                }
                base += 1;
            }
            draws.push((base as u32 - mesh.indices.len() as u32, mesh.indices.len() as u32, img));
        }

        unsafe {
            if w as u32 != self.fb_w || h as u32 != self.fb_h {
                let fbci = VkFramebufferCreateInfo {
                    s_type: S_TYPE_FRAMEBUFFER,
                    p_next: ptr::null(),
                    flags: 0,
                    render_pass: self.render_pass,
                    attachment_count: 0,
                    p_attachments: ptr::null(),
                    width: w as u32,
                    height: h as u32,
                    layers: 1,
                };
                let mut fb: VkFramebuffer = ptr::null_mut();
                if vkCreateFramebuffer(self.dev, &fbci, ptr::null(), &mut fb) == VK_SUCCESS {
                    self.fb = fb;
                    self.fb_w = w as u32;
                    self.fb_h = h as u32;
                }
            }

            let begin = VkCommandBufferBeginInfo {
                s_type: S_TYPE_COMMAND_BUFFER_BEGIN,
                p_next: ptr::null(),
                flags: 0,
                p_inheritance_info: ptr::null(),
            };
            vkBeginCommandBuffer(self.cmd, &begin);

            let clear = VkClearValue {
                color: VkClearColorValue {
                    float32: [
                        bg[0] as f32 / 255.0,
                        bg[1] as f32 / 255.0,
                        bg[2] as f32 / 255.0,
                        1.0,
                    ],
                },
            };
            let rp_begin = VkRenderPassBeginInfo {
                s_type: S_TYPE_RENDER_PASS_BEGIN,
                p_next: ptr::null(),
                render_pass: self.render_pass,
                framebuffer: self.fb,
                render_area: VkRect2D {
                    offset: VkOffset2D { x: 0, y: 0 },
                    extent: VkExtent2D {
                        width: w as u32,
                        height: h as u32,
                    },
                },
                clear_value_count: 1,
                p_clear_values: &clear,
            };
            vkCmdBeginRenderPass(self.cmd, &rp_begin, 0);
            vkCmdBindPipeline(self.cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, self.pipeline);

            // Pixels (y down) -> clip space.  Column-major, as Vulkan expects.
            let wf = w as f32;
            let hf = h as f32;
            let mvp: [f32; 16] = [
                2.0 / wf, 0.0, 0.0, 0.0,
                0.0, -2.0 / hf, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                -1.0, 1.0, 0.0, 1.0,
            ];
            vkCmdPushConstants(
                self.cmd,
                self.layout,
                VK_SHADER_STAGE_VERTEX_BIT,
                0,
                64,
                mvp.as_ptr() as *const c_void,
            );

            let zero: VkDeviceSize = 0;
            vkCmdBindVertexBuffers(self.cmd, 0, 1, &self.vb, &zero);
            for (first, count, img) in &draws {
                if !img.is_null() {
                    vkCmdBindTextureNova(self.cmd, *img);
                }
                vkCmdDraw(self.cmd, *count, 1, *first, 0);
            }
            vkCmdEndRenderPass(self.cmd);
            vkEndCommandBuffer(self.cmd);

            let cbs = [self.cmd];
            let submit = VkSubmitInfo {
                s_type: S_TYPE_SUBMIT,
                p_next: ptr::null(),
                wait_semaphore_count: 0,
                p_wait_semaphores: ptr::null(),
                p_wait_dst_stage_mask: ptr::null(),
                command_buffer_count: 1,
                p_command_buffers: cbs.as_ptr(),
                signal_semaphore_count: 0,
                p_signal_semaphores: ptr::null(),
            };
            vkQueueSubmit(self.queue, 1, &submit, ptr::null_mut());
            vkDeviceWaitIdle(self.dev);
        }
    }
}

unsafe fn alloc_vertices(dev: VkDevice, cap: usize) -> Option<(VkBuffer, *mut u8)> {
    let bytes = (cap * VERTEX_BYTES) as u64;
    let bci = VkBufferCreateInfo {
        s_type: S_TYPE_BUFFER,
        p_next: ptr::null(),
        flags: 0,
        size: bytes,
        usage: VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,
        sharing_mode: VK_SHARING_MODE_EXCLUSIVE,
        queue_family_index_count: 0,
        p_queue_family_indices: ptr::null(),
    };
    let mut vb: VkBuffer = ptr::null_mut();
    if vkCreateBuffer(dev, &bci, ptr::null(), &mut vb) != VK_SUCCESS {
        return None;
    }
    let mut req = VkMemoryRequirements {
        size: 0,
        alignment: 0,
        memory_type_bits: 0,
    };
    vkGetBufferMemoryRequirements(dev, vb, &mut req);
    let mai = VkMemoryAllocateInfo {
        s_type: S_TYPE_MEMORY_ALLOCATE,
        p_next: ptr::null(),
        allocation_size: req.size.max(bytes),
        memory_type_index: 0,
    };
    let mut mem: VkDeviceMemory = ptr::null_mut();
    if vkAllocateMemory(dev, &mai, ptr::null(), &mut mem) != VK_SUCCESS {
        return None;
    }
    if vkBindBufferMemory(dev, vb, mem, 0) != VK_SUCCESS {
        return None;
    }
    let mut p: *mut c_void = ptr::null_mut();
    if vkMapMemory(dev, mem, 0, bytes, 0, &mut p) != VK_SUCCESS {
        return None;
    }
    Some((vb, p as *mut u8))
}
