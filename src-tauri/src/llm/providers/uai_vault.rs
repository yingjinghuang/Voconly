//! Per-user OS credential storage. No file or command-line fallback.
//! The provider list and JSON configuration contain no u:ai login data.
use super::uai::UaiCredentials;

#[cfg(windows)]
mod native {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_MAX_CREDENTIAL_BLOB_SIZE,
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    fn target() -> Vec<u16> {
        "Voconly/UniversityOfVienna/uai/v1\0"
            .encode_utf16()
            .collect()
    }

    fn not_found() -> bool {
        std::io::Error::last_os_error().raw_os_error() == Some(ERROR_NOT_FOUND as i32)
    }

    pub(super) fn read() -> Result<Option<UaiCredentials>, String> {
        let name = target();
        let mut ptr = std::ptr::null_mut();
        // SAFETY: name is NUL terminated. CredReadW owns the returned allocation
        // until we release it with CredFree after copying its blob.
        if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) } == 0 {
            return if not_found() {
                Ok(None)
            } else {
                Err("uai_vault".into())
            };
        }
        if ptr.is_null() {
            return Err("uai_vault".into());
        }
        let decoded = unsafe {
            let item = &*ptr;
            let size = item.CredentialBlobSize;
            let result = if item.CredentialBlob.is_null()
                || size == 0
                || size > CRED_MAX_CREDENTIAL_BLOB_SIZE
            {
                Err("uai_vault".to_string())
            } else {
                let bytes = std::slice::from_raw_parts(item.CredentialBlob, size as usize);
                UaiCredentials::decode(bytes)
            };
            CredFree(ptr.cast());
            result
        };
        decoded.map(Some)
    }

    pub(super) fn write(value: Option<&UaiCredentials>) -> Result<(), String> {
        let mut name = target();
        let Some(value) = value else {
            // SAFETY: name remains allocated throughout the call.
            if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 && !not_found() {
                return Err("uai_vault".into());
            }
            return Ok(());
        };
        let mut data = value.encode()?;
        if data.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err("uai_credentials".into());
        }
        let mut label: Vec<u16> = "u:ai\0".encode_utf16().collect();
        let item = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            UserName: label.as_mut_ptr(),
            CredentialBlobSize: data.len() as u32,
            CredentialBlob: data.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: all buffers are valid until CredWriteW has copied them.
        let saved = unsafe { CredWriteW(&item, 0) };
        data.fill(0);
        if saved == 0 {
            return Err("uai_vault".into());
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    use security_framework_sys::base::errSecItemNotFound;

    const SERVICE: &str = "com.yingjinghuang.voconly.uai.v1";
    const ACCOUNT: &str = "university-of-vienna";

    pub(super) fn read() -> Result<Option<UaiCredentials>, String> {
        match get_generic_password(SERVICE, ACCOUNT) {
            Ok(mut bytes) => {
                let decoded = UaiCredentials::decode(&bytes);
                bytes.fill(0);
                decoded.map(Some)
            }
            Err(e) if e.code() == errSecItemNotFound => Ok(None),
            Err(_) => Err("uai_vault".into()),
        }
    }

    pub(super) fn write(value: Option<&UaiCredentials>) -> Result<(), String> {
        if let Some(value) = value {
            let mut data = value.encode()?;
            let result = set_generic_password(SERVICE, ACCOUNT, &data);
            data.fill(0);
            result.map_err(|_| "uai_vault".into())
        } else {
            match delete_generic_password(SERVICE, ACCOUNT) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == errSecItemNotFound => Ok(()),
                Err(_) => Err("uai_vault".into()),
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    use super::*;
    pub(super) fn read() -> Result<Option<UaiCredentials>, String> {
        Err("uai_vault".into())
    }
    pub(super) fn write(_: Option<&UaiCredentials>) -> Result<(), String> {
        Err("uai_vault".into())
    }
}

pub(super) fn load() -> Result<UaiCredentials, String> {
    native::read()?.ok_or_else(|| "uai_missing".to_string())
}

// Keep the old login usable if writing the matching settings fails.
pub fn update<T>(
    replacement: Option<&UaiCredentials>,
    save_settings: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let previous = native::read()?;
    native::write(replacement)?;
    match save_settings() {
        Ok(value) => Ok(value),
        Err(error) => {
            native::write(previous.as_ref())?;
            Err(error)
        }
    }
}
