//! GPU device creation planning, recovered from decompilation of the
//! reference renderer's device-creation path in the authorized local
//! `CryRenderD3D10.dll` (Ghidra pseudo-C + disassembly cross-checked;
//! artifacts in `analysis/decompilation/CryRender-device*`):
//!
//! - `FUN_381c99b0` lazily loads system `d3d10.dll`/`dxgi.dll` and
//!   resolves create-function pointers; on failure its wrapper
//!   `FUN_381c9cf0` returns `E_FAIL` (`0x80004005`).
//! - `FUN_381c4480` enumerates the adapter by the settings ordinal
//!   (`EnumAdapters`, vtable +0x38), then calls the wrapper with the
//!   settings driver type and flags; any failure maps to
//!   `0x80040905` ("Failed creating the Direct3D device").
//! - `FUN_381c7d80` tries driver types in the order hardware (0),
//!   then reference (1), passing a null adapter for reference.
//! - Error strings come from `FUN_381c0870`'s switch on the
//!   `0x800409xx` codes (see `device_error_message`).
//!
//! This module is the pure planning half of that flow: given adapter
//! descriptions and settings, decide exactly what would be requested
//! (adapter index, driver type, flags, feature level, SDK version).
//! Actual graphics-API calls stay in the presentation layer.

/// `D3D_FEATURE_LEVEL_10_0`.
pub const FEATURE_LEVEL_10_0: u32 = 0x1000;
/// `D3D10_SDK_VERSION`.
pub const D3D10_SDK_VERSION: u32 = 0x3000;
/// HRESULT `E_FAIL`, returned by the loader wrapper when the D3D10 or
/// DXGI module/function could not be loaded.
pub const E_FAIL: u32 = 0x8000_4005;
/// DXUT-style code for "Failed creating the Direct3D device."
pub const FAILED_CREATING_DEVICE: u32 = 0x8004_0905;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum DriverType {
    Hardware = 0,
    Reference = 1,
}

/// DXGI adapter description subset used by device planning
/// (mirrors the fields read via `GetDesc` in the reference paths).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterInfo {
    pub vendor_id: u32,
    pub device_id: u32,
    pub dedicated_video_memory: u64,
    /// Whether the adapter exposes at least one output.
    pub has_output: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceSettings {
    /// Adapter ordinal passed to `EnumAdapters`.
    pub adapter_ordinal: u32,
    pub driver_type: DriverType,
    /// Creation flags word from settings (forwarded verbatim).
    pub flags: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceCreationPlan {
    /// Index into the adapter list, or `None` for the reference path
    /// in `FUN_381c7d80` where the adapter argument is null.
    pub adapter_index: Option<usize>,
    pub adapter_ordinal: u32,
    pub driver_type: DriverType,
    pub flags: u32,
    pub feature_level: u32,
    pub sdk_version: u32,
    /// The software module argument is always null in the wrapper
    /// (`R8D = 0` in disassembly): hardware/reference only.
    pub software_module_is_null: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceError {
    /// Adapter enumeration by ordinal failed (no such adapter).
    AdapterNotFound { ordinal: u32 },
    /// D3D10/DXGI module or create-function could not be loaded.
    DllLoadFailed,
}

impl DeviceError {
    pub fn hresult(&self) -> u32 {
        match self {
            Self::AdapterNotFound { .. } => FAILED_CREATING_DEVICE,
            Self::DllLoadFailed => E_FAIL,
        }
    }
}

/// Driver-type fallback order recovered from `FUN_381c7d80`'s
/// two-entry loop array `[0, 1]`.
pub fn fallback_driver_types() -> [DriverType; 2] {
    [DriverType::Hardware, DriverType::Reference]
}

/// Select an adapter by ordinal (the `EnumAdapters(ordinal)` step).
/// Out-of-range ordinals are `AdapterNotFound`, which the reference
/// maps to `FAILED_CREATING_DEVICE`.
pub fn select_adapter<'a>(
    adapters: &'a [AdapterInfo],
    ordinal: u32,
) -> Result<&'a AdapterInfo, DeviceError> {
    adapters
        .get(ordinal as usize)
        .ok_or(DeviceError::AdapterNotFound { ordinal })
}

/// Build the creation plan for one attempt, mirroring the main
/// creation path (`FUN_381c4480`): enumerate by ordinal first
/// (failure → `FAILED_CREATING_DEVICE`), then create with the
/// settings driver type/flags at feature level 10.0.
pub fn plan_device_creation(
    settings: &DeviceSettings,
    adapters: &[AdapterInfo],
) -> Result<DeviceCreationPlan, DeviceError> {
    let index = match select_adapter(adapters, settings.adapter_ordinal) {
        Ok(_) => settings.adapter_ordinal as usize,
        Err(e) => return Err(e),
    };
    Ok(DeviceCreationPlan {
        adapter_index: Some(index),
        adapter_ordinal: settings.adapter_ordinal,
        driver_type: settings.driver_type,
        flags: settings.flags,
        feature_level: FEATURE_LEVEL_10_0,
        sdk_version: D3D10_SDK_VERSION,
        software_module_is_null: true,
    })
}

/// Error-message mapping recovered from `FUN_381c0870`'s switch.
/// `d3d9_context` selects the Direct3D 9 text for `0x80040901`
/// (the reference chooses via two probe calls; the D3D10 text is
/// the fallback). `remote_session` selects the remote-session text
/// for `0x80040902`. Unknown codes return `None` (the reference
/// leaves the message unset on its default path).
pub fn device_error_message(code: u32, d3d9_context: bool, remote_session: bool) -> Option<&'static str> {
    match code {
        0x8004_0901 => Some(if d3d9_context {
            "Could not initialize Direct3D 9. Check that the latest version of DirectX is correctly installed on your system.  Also make sure that this program was compiled with header files that match the installed DirectX DLLs."
        } else {
            "Could not initialize Direct3D 10. This application requires a Direct3D 10 class\ndevice (hardware or reference rasterizer) running on Windows Vista (or later)."
        }),
        0x8004_0902 => Some(if remote_session {
            "Direct3D does not work over a remote session."
        } else {
            "Could not find any compatible Direct3D devices."
        }),
        0x8004_0903 => Some("Could not find required media."),
        0x8004_0904 => Some("The Direct3D device has a non-zero reference count, meaning some objects were not released."),
        0x8004_0905 => Some("Failed creating the Direct3D device."),
        0x8004_0906 => Some("Failed resetting the Direct3D device."),
        0x8004_0907 => Some("An error occurred in the device create callback function."),
        0x8004_0908 => Some("An error occurred in the device reset callback function."),
        0x8004_090a => Some("The Direct3D device was removed."),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapters() -> [AdapterInfo; 2] {
        [
            AdapterInfo { vendor_id: 0x1002, device_id: 0x67DF, dedicated_video_memory: 8 << 30, has_output: true },
            AdapterInfo { vendor_id: 0x8086, device_id: 0x3E9B, dedicated_video_memory: 0, has_output: true },
        ]
    }

    #[test]
    fn select_adapter_by_ordinal_and_bounds() {
        let ads = adapters();
        assert_eq!(select_adapter(&ads, 0).unwrap().vendor_id, 0x1002);
        assert_eq!(select_adapter(&ads, 1).unwrap().vendor_id, 0x8086);
        assert_eq!(
            select_adapter(&ads, 2),
            Err(DeviceError::AdapterNotFound { ordinal: 2 })
        );
        assert_eq!(
            DeviceError::AdapterNotFound { ordinal: 2 }.hresult(),
            FAILED_CREATING_DEVICE
        );
        assert_eq!(DeviceError::DllLoadFailed.hresult(), E_FAIL);
    }

    #[test]
    fn plan_hardware_uses_settings_verbatim() {
        let ads = adapters();
        let settings = DeviceSettings { adapter_ordinal: 1, driver_type: DriverType::Hardware, flags: 0x20 };
        let plan = plan_device_creation(&settings, &ads).unwrap();
        assert_eq!(plan.adapter_index, Some(1));
        assert_eq!(plan.adapter_ordinal, 1);
        assert_eq!(plan.driver_type, DriverType::Hardware);
        assert_eq!(plan.flags, 0x20);
        assert_eq!(plan.feature_level, FEATURE_LEVEL_10_0);
        assert_eq!(plan.sdk_version, D3D10_SDK_VERSION);
        assert!(plan.software_module_is_null);
    }

    #[test]
    fn plan_rejects_out_of_range_ordinal() {
        let ads = adapters();
        let settings = DeviceSettings { adapter_ordinal: 7, driver_type: DriverType::Reference, flags: 0 };
        assert_eq!(
            plan_device_creation(&settings, &ads),
            Err(DeviceError::AdapterNotFound { ordinal: 7 })
        );
    }

    #[test]
    fn fallback_order_is_hardware_then_reference() {
        assert_eq!(
            fallback_driver_types(),
            [DriverType::Hardware, DriverType::Reference]
        );
        assert_eq!(DriverType::Hardware as u32, 0);
        assert_eq!(DriverType::Reference as u32, 1);
    }

    #[test]
    fn error_messages_match_recovered_switch() {
        assert!(device_error_message(0x8004_0905, false, false)
            .unwrap()
            .contains("Failed creating the Direct3D device"));
        assert!(device_error_message(0x8004_0901, true, false)
            .unwrap()
            .starts_with("Could not initialize Direct3D 9"));
        assert!(device_error_message(0x8004_0901, false, false)
            .unwrap()
            .starts_with("Could not initialize Direct3D 10"));
        assert!(device_error_message(0x8004_0902, false, true)
            .unwrap()
            .contains("remote session"));
        assert!(device_error_message(0x8004_0902, false, false)
            .unwrap()
            .contains("Could not find any compatible"));
        assert_eq!(
            device_error_message(0x8004_090a, false, false),
            Some("The Direct3D device was removed.")
        );
        assert_eq!(device_error_message(0x8004_0999, false, false), None);
        assert_eq!(device_error_message(0x8000_4005, false, false), None);
    }
}
