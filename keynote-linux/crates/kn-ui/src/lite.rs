//! Reduce visual effects (#16): for computers whose graphics chip has no usable driver, so the
//! processor draws every pixel (Mesa's llvmpipe / lavapipe, SwiftShader, Windows' Basic Render
//! Driver), and for anyone who turns it on in Settings. Then the glass is drawn flat (no blurred
//! document under the toolbar, no see-through sidebars, no liquid glass), the soft shadows under
//! popovers, menus and windows are left out, and panes, switches and popups change at once instead
//! of animating. On a normal graphics chip with the switch off nothing changes.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static USER: AtomicBool = AtomicBool::new(false);
/// 0 not known yet, 1 a real graphics chip, 2 drawn by the processor
static SOFTWARE: AtomicU8 = AtomicU8::new(0);

/// Settings > Reduce visual effects (each app keeps its own).
pub fn set_reduce_effects(on: bool) {
    USER.store(on, Ordering::Relaxed);
}

/// The graphics are drawn by the processor (found on the first frame).
pub fn software() -> bool {
    SOFTWARE.load(Ordering::Relaxed) == 2
}

/// Effects are reduced now: the Settings switch, or found automatically. KN_LITE=1 / 0 forces it
/// on or off (checks, and a way out if the guess is ever wrong).
pub fn on() -> bool {
    match forced() {
        Some(v) => v,
        None => USER.load(Ordering::Relaxed) || software(),
    }
}

fn forced() -> Option<bool> {
    static F: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    #[cfg(target_arch = "wasm32")]
    return *F.get_or_init(|| None);
    #[cfg(not(target_arch = "wasm32"))]
    *F.get_or_init(|| match std::env::var("KN_LITE").ok().as_deref() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    })
}

/// Whether a graphics adapter (wgpu's name and kind for it) is a software renderer.
pub fn is_software(name: &str, kind: eframe::wgpu::DeviceType) -> bool {
    if kind == eframe::wgpu::DeviceType::Cpu {
        return true;
    }
    let name = name.to_lowercase();
    ["llvmpipe", "lavapipe", "softpipe", "swiftshader", "microsoft basic render", "software rasterizer"].iter().any(|n| name.contains(n))
}

/// Once, early in the first frame: look at the graphics adapter the window got.
pub fn detect(frame: &eframe::Frame) {
    if SOFTWARE.load(Ordering::Relaxed) != 0 {
        return;
    }
    let sw = frame.wgpu_render_state().is_some_and(|rs| {
        let info = rs.adapter.get_info();
        let sw = is_software(&info.name, info.device_type);
        if sw {
            eprintln!("graphics drawn by the processor ({}, {:?}): reducing visual effects", info.name, info.backend);
        }
        sw
    });
    SOFTWARE.store(if sw { 2 } else { 1 }, Ordering::Relaxed);
}

/// A shadow as given, or none with effects reduced.
pub fn shadow(s: egui::Shadow) -> egui::Shadow {
    if on() { egui::Shadow::NONE } else { s }
}

/// An animation's length: none with effects reduced.
pub fn time(t: f32) -> f32 {
    if on() { 0.0 } else { t }
}

/// Once per frame (from begin_frame): with effects reduced, no window, popup or menu shadows and
/// no fades or smooth scrolling, whatever the app's look set.
pub fn frame(ctx: &egui::Context) {
    if !on() {
        return;
    }
    let s = ctx.global_style();
    let v = &s.visuals;
    if v.window_shadow != egui::Shadow::NONE || v.popup_shadow != egui::Shadow::NONE || s.animation_time != 0.0 || s.scroll_animation != egui::style::ScrollAnimation::none() {
        ctx.all_styles_mut(|s| {
            s.visuals.window_shadow = egui::Shadow::NONE;
            s.visuals.popup_shadow = egui::Shadow::NONE;
            s.animation_time = 0.0;
            s.scroll_animation = egui::style::ScrollAnimation::none();
        });
    }
}

/// Settings' "Reduce visual effects" checkbox (each app keeps its own `on`), drawn by `check` (the
/// app's own checkbox). Where the processor draws the graphics it is on by itself: shown ticked
/// and greyed, with why.
pub fn settings_switch(ui: &mut egui::Ui, on: &mut bool, check: impl FnOnce(&mut egui::Ui, &mut bool, &str) -> egui::Response) {
    let label = "Reduce visual effects (flat glass, no shadows or animations)";
    if software() && forced().is_none() {
        ui.add_enabled_ui(false, |ui| check(ui, &mut true, label));
        ui.label(egui::RichText::new("On by itself: the processor draws this computer's graphics (no graphics driver)").small().weak());
    } else {
        check(ui, on, label);
    }
}

#[cfg(test)]
mod tests {
    use super::is_software;
    use eframe::wgpu::DeviceType;

    #[test]
    fn software_adapters_found() {
        assert!(is_software("llvmpipe (LLVM 15.0.7, 128 bits)", DeviceType::Cpu));
        // (the GL backend reports llvmpipe as Other)
        assert!(is_software("llvmpipe (LLVM 15.0.7, 128 bits)", DeviceType::Other));
        assert!(is_software("Microsoft Basic Render Driver", DeviceType::IntegratedGpu));
        assert!(is_software("SwiftShader Device (Subzero)", DeviceType::Other));
        assert!(!is_software("Mesa Intel(R) Graphics (ADL GT2)", DeviceType::IntegratedGpu));
        assert!(!is_software("NVIDIA GeForce RTX 3060", DeviceType::DiscreteGpu));
    }
}
