//! Starting on a graphics system that works: when the window can't be created on the one wgpu
//! picked (DirectX 12 under Wine, or with an old driver), the app starts again on the next one,
//! Vulkan and then OpenGL, with the same files.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuPowerPref {
    Auto,
    HighPerformance,
    LowPower,
}

impl GpuPowerPref {
    pub fn from_key(k: &str) -> Self {
        match k {
            "high" => Self::HighPerformance,
            "low" => Self::LowPower,
            _ => Self::Auto,
        }
    }

    pub fn to_wgpu(self) -> eframe::wgpu::PowerPreference {
        match self {
            Self::Auto | Self::HighPerformance => eframe::wgpu::PowerPreference::HighPerformance,
            Self::LowPower => eframe::wgpu::PowerPreference::LowPower,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuBackendPref {
    Auto,
    Dx12,
    Vulkan,
    Gl,
}

impl GpuBackendPref {
    pub fn from_key(k: &str) -> Self {
        match k {
            "dx12" => Self::Dx12,
            "vulkan" => Self::Vulkan,
            "gl" => Self::Gl,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuRuntimeInfo {
    pub adapter_name: String,
    pub backend: String,
    pub device_type: String,
    pub is_software: bool,
}

static RUNTIME_INFO: OnceLock<GpuRuntimeInfo> = OnceLock::new();

pub fn capture_runtime_info(frame: &eframe::Frame) {
    if RUNTIME_INFO.get().is_some() {
        return;
    }
    if let Some(rs) = frame.wgpu_render_state() {
        let info = rs.adapter.get_info();
        let _ = RUNTIME_INFO.set(GpuRuntimeInfo {
            adapter_name: info.name.clone(),
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
            is_software: crate::lite::is_software(&info.name, info.device_type),
        });
    }
}

pub fn runtime_info() -> Option<GpuRuntimeInfo> {
    RUNTIME_INFO.get().cloned()
}

pub fn build_wgpu_options(power: GpuPowerPref, backend: GpuBackendPref) -> eframe::egui_wgpu::WgpuConfiguration {
    let mut cfg = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut cfg.wgpu_setup {
        create.power_preference = power.to_wgpu();
        #[cfg(target_os = "windows")]
        if std::env::var_os("WGPU_BACKEND").is_none() {
            match backend {
                GpuBackendPref::Auto => {}
                GpuBackendPref::Dx12 => create.instance_descriptor.backends = eframe::wgpu::Backends::DX12,
                GpuBackendPref::Vulkan => create.instance_descriptor.backends = eframe::wgpu::Backends::VULKAN,
                GpuBackendPref::Gl => create.instance_descriptor.backends = eframe::wgpu::Backends::GL,
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = backend;
    }
    cfg
}

/// Pass the app's `eframe::run_native` result through this.
pub fn retry_other_backend(r: eframe::Result) -> eframe::Result {
    #[cfg(target_arch = "wasm32")]
    {
        r
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Err(e) = &r else { return r };
        let next = match std::env::var("WGPU_BACKEND").ok().as_deref() {
            None => "vulkan",
            Some("vulkan") => "gl",
            _ => return r,
        };
        eprintln!("couldn't start the window ({e}); trying {next}");
        let Ok(exe) = std::env::current_exe() else { return r };
        match std::process::Command::new(exe).args(std::env::args_os().skip(1)).env("WGPU_BACKEND", next).status() {
            Ok(s) => std::process::exit(s.code().unwrap_or(1)),
            Err(_) => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wgpu_options_mapping_power_preferences() {
        assert_eq!(GpuPowerPref::from_key("auto").to_wgpu(), eframe::wgpu::PowerPreference::HighPerformance);
        assert_eq!(GpuPowerPref::from_key("high").to_wgpu(), eframe::wgpu::PowerPreference::HighPerformance);
        assert_eq!(GpuPowerPref::from_key("low").to_wgpu(), eframe::wgpu::PowerPreference::LowPower);
        assert_eq!(GpuPowerPref::from_key("invalid").to_wgpu(), eframe::wgpu::PowerPreference::HighPerformance);

        let cfg = build_wgpu_options(GpuPowerPref::LowPower, GpuBackendPref::Auto);
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = cfg.wgpu_setup {
            assert_eq!(create.power_preference, eframe::wgpu::PowerPreference::LowPower);
        } else {
            panic!("expected WgpuSetup::CreateNew");
        }
    }
}
