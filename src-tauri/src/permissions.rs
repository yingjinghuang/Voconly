//! A status read must never revoke either permission or display a prompt.
/// 静默检查当前进程是否被信任为辅助功能（Accessibility）客户端。
/// `prompt` 为 true 时，未授权会弹出系统引导窗，并把当前二进制注册进
/// 系统设置 → 隐私与安全性 → 辅助功能 列表（开关关闭状态）。
#[cfg(target_os = "macos")]
pub fn ax_is_trusted(prompt: bool) -> bool {
    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::string::{CFString, CFStringRef};

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
        static kAXTrustedCheckOptionPrompt: CFStringRef;
    }

    let key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) };
    let value = if prompt {
        CFBoolean::true_value()
    } else {
        CFBoolean::false_value()
    };
    let options = CFDictionary::from_CFType_pairs(&[(key, value)]);
    let result = unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) };
    log::info!(
        "[Permissions] ax_is_trusted(prompt={}) returned: {}",
        prompt,
        result
    );
    result
}

#[cfg(target_os = "macos")]
pub fn request_input_monitoring() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGRequestListenEventAccess() -> bool;
    }
    unsafe { CGRequestListenEventAccess() }
}

#[cfg(not(target_os = "macos"))]
pub fn ax_is_trusted(_prompt: bool) -> bool {
    true
}

#[cfg(not(target_os = "macos"))]
pub fn request_input_monitoring() -> bool {
    true
}
