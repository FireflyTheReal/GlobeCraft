//! The graphics chip the headset hangs on, opened together with its runtime
//! (`XR_KHR_vulkan_enable2`) and handed to wgpu.
use crate::Trouble;
use ash::vk::{self, Handle};
use openxr as xr;
use wgpu::hal::vulkan as hal;

type Api = wgpu::hal::api::Vulkan;

/// The Vulkan version asked for, as far as the runtime and the driver have it: wgpu's own.
const WANTED: (u32, u32) = (1, 3);

pub(crate) struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    /// The same as the runtime wants to have it.
    pub(crate) session: xr::vulkan::SessionCreateInfo,
}

fn other(error: impl std::fmt::Display) -> Trouble {
    Trouble::Other(error.to_string())
}

pub(crate) fn open(runtime: &xr::Instance, system: xr::SystemId) -> Result<Gpu, Trouble> {
    let needs = (runtime.graphics_requirements::<xr::Vulkan>(system)).map_err(other)?;
    // SAFETY: loads the system's Vulkan library, as wgpu does for the app's window.
    let entry = unsafe { ash::Entry::load() }.map_err(other)?;
    // SAFETY: the library was loaded just now.
    let driver = unsafe { entry.try_enumerate_instance_version() }
        .map_err(other)?
        .unwrap_or(vk::API_VERSION_1_0);
    let most = needs.max_api_version_supported;
    let version = (vk::api_version_major(driver), vk::api_version_minor(driver))
        .min((u32::from(most.major()), u32::from(most.minor())))
        .min(WANTED);
    let least = needs.min_api_version_supported;
    if version < (u32::from(least.major()), u32::from(least.minor())) {
        return Err(other("the graphics driver is too old for the headset"));
    }
    let version = vk::make_api_version(0, version.0, version.1, 0);
    let flags = wgpu::InstanceFlags::empty();
    let extensions = hal::Instance::desired_extensions(&entry, version, flags).map_err(other)?;
    let extension_names: Vec<_> = extensions.iter().map(|name| name.as_ptr()).collect();
    let app = vk::ApplicationInfo::default()
        .application_name(c"GlobeCraft")
        .api_version(version);
    let info = vk::InstanceCreateInfo::default()
        .application_info(&app)
        .enabled_extension_names(&extension_names);
    let find = entry.static_fn().get_instance_proc_addr;
    // SAFETY: OpenXR's and ash's types of Vulkan's functions and structures are the same C
    // ones; what `info` points to lives through the call.
    let raw = unsafe {
        let find = std::mem::transmute::<
            vk::PFN_vkGetInstanceProcAddr,
            xr::sys::platform::VkGetInstanceProcAddr,
        >(find);
        runtime.create_vulkan_instance(system, find, (&raw const info).cast())
    }
    .map_err(other)?
    .map_err(|error| other(vk::Result::from_raw(error)))?;
    // SAFETY: the runtime made it just now, with this library.
    let raw = unsafe {
        ash::Instance::load(
            entry.static_fn(),
            vk::Instance::from_raw(raw as usize as u64),
        )
    };
    let raw_instance = raw.handle().as_raw() as usize as *const std::ffi::c_void;
    // SAFETY: the instance is this runtime's.
    let chip = unsafe { runtime.vulkan_graphics_device(system, raw_instance) }.map_err(other)?;
    let chip = vk::PhysicalDevice::from_raw(chip as usize as u64);
    // SAFETY: the chip is one of the instance's.
    let queues = unsafe { raw.get_physical_device_queue_family_properties(chip) };
    let family = (queues.iter())
        .position(|queue| queue.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        .ok_or_else(|| other("the graphics chip draws nothing"))? as u32;
    // SAFETY: made with these extensions and this version; from here on wgpu owns it and
    // ends it with the last of its own handles.
    let instance = unsafe {
        hal::Instance::from_raw(
            entry.clone(),
            raw,
            version,
            0,
            None,
            extensions,
            flags,
            Default::default(),
            false,
            None,
        )
    }
    .map_err(other)?;
    let exposed =
        (instance.expose_adapter(chip)).ok_or_else(|| other("the graphics chip cannot be used"))?;
    let features = wgpu::Features::empty();
    let limits =
        wgpu::Limits::downlevel_defaults().using_resolution(exposed.capabilities.limits.clone());
    let hints = wgpu::MemoryHints::Performance;
    let extensions = exposed.adapter.required_device_extensions(features);
    let extension_names: Vec<_> = extensions.iter().map(|name| name.as_ptr()).collect();
    let mut enabled = (exposed.adapter).physical_device_features(&extensions, features);
    let first = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(family)
        .queue_priorities(&[1.0])];
    let info = enabled.add_to_device_create(
        vk::DeviceCreateInfo::default()
            .queue_create_infos(&first)
            .enabled_extension_names(&extension_names),
    );
    // SAFETY: as for the instance; the chip is the runtime's own.
    let raw = unsafe {
        let find = std::mem::transmute::<
            vk::PFN_vkGetInstanceProcAddr,
            xr::sys::platform::VkGetInstanceProcAddr,
        >(find);
        let chip = chip.as_raw() as usize as *const std::ffi::c_void;
        runtime.create_vulkan_device(system, find, chip, (&raw const info).cast())
    }
    .map_err(other)?
    .map_err(|error| other(vk::Result::from_raw(error)))?;
    // SAFETY: made just now from this instance, with these extensions and features and one
    // queue of this family; wgpu owns it from here on.
    let open = unsafe {
        let raw = ash::Device::load(
            (instance.shared_instance().raw_instance()).fp_v1_0(),
            vk::Device::from_raw(raw as usize as u64),
        );
        (exposed.adapter).device_from_raw(
            raw,
            None,
            &extensions,
            features,
            &limits,
            &hints,
            family,
            0,
        )
    }
    .map_err(other)?;
    let device_handle = open.device.raw_device().handle();
    // SAFETY: each is made from the one before, all of them above.
    let (device, queue) = unsafe {
        let instance = wgpu::Instance::from_hal::<Api>(instance);
        let adapter = instance.create_adapter_from_hal::<Api>(exposed);
        adapter.create_device_from_hal::<Api>(
            open,
            &wgpu::DeviceDescriptor {
                label: Some("headset"),
                required_features: features,
                required_limits: limits,
                memory_hints: hints,
                ..Default::default()
            },
        )
    }
    .map_err(other)?;
    Ok(Gpu {
        device,
        queue,
        session: xr::vulkan::SessionCreateInfo {
            instance: raw_instance,
            physical_device: chip.as_raw() as usize as *const std::ffi::c_void,
            device: device_handle.as_raw() as usize as *const std::ffi::c_void,
            queue_family_index: family,
            queue_index: 0,
        },
    })
}

/// One of the runtime's own images as one of wgpu's: `size` by `size`, a layer for each
/// eye.
///
/// # Safety
///
/// `image` must be an image of `device` as `descriptor` says, and live until the texture
/// is gone.
pub(crate) unsafe fn image(
    device: &wgpu::Device,
    image: u64,
    descriptor: &wgpu::TextureDescriptor<'_>,
) -> Result<wgpu::Texture, Trouble> {
    let hal_descriptor = wgpu::hal::TextureDescriptor {
        label: descriptor.label,
        size: descriptor.size,
        mip_level_count: descriptor.mip_level_count,
        sample_count: descriptor.sample_count,
        dimension: descriptor.dimension,
        format: descriptor.format,
        usage: wgpu::TextureUses::COLOR_TARGET,
        memory_flags: wgpu::hal::MemoryFlags::empty(),
        view_formats: Vec::new(),
    };
    // SAFETY: the caller's promise. The callback that does nothing keeps wgpu from ending
    // an image that is the runtime's. An image comes ready to be drawn into (the runtime's
    // promise, `XR_KHR_vulkan_enable2`).
    unsafe {
        let texture = {
            let held = device
                .as_hal::<Api>()
                .ok_or_else(|| other("the device is not Vulkan's"))?;
            held.texture_from_raw(
                vk::Image::from_raw(image),
                &hal_descriptor,
                Some(Box::new(|| ())),
                hal::TextureMemory::External,
            )
        };
        Ok(device.create_texture_from_hal::<Api>(
            texture,
            descriptor,
            wgpu::TextureUses::COLOR_TARGET,
        ))
    }
}
