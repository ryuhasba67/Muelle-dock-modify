//! Output devices and master volume for the dock's speaker button.
use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Media::Audio::{Endpoints::IAudioEndpointVolume, *},
    System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ},
};
use windows::core::{GUID, PCWSTR};
use windows_core::{HRESULT, IUnknown, IUnknown_Vtbl};

pub struct Device {
    pub id: String,
    pub name: String,
    pub current: bool,
}

// Undocumented but long-standing: the only way to set the default device.
// Only the last method is called; the others hold their vtable slots.
#[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn slot0(&self) -> HRESULT;
    unsafe fn slot1(&self) -> HRESULT;
    unsafe fn slot2(&self) -> HRESULT;
    unsafe fn slot3(&self) -> HRESULT;
    unsafe fn slot4(&self) -> HRESULT;
    unsafe fn slot5(&self) -> HRESULT;
    unsafe fn slot6(&self) -> HRESULT;
    unsafe fn slot7(&self) -> HRESULT;
    unsafe fn slot8(&self) -> HRESULT;
    unsafe fn slot9(&self) -> HRESULT;
    unsafe fn set_default(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    // SAFETY: COM is initialized on the dock's thread.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn id_of(device: &IMMDevice) -> Option<String> {
    // SAFETY: The returned string is owned by us and freed once copied.
    unsafe {
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        id
    }
}

fn endpoint() -> Option<IAudioEndpointVolume> {
    // SAFETY: Plain COM calls on live objects.
    unsafe {
        let device = enumerator().ok()?.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        device.Activate(CLSCTX_ALL, None).ok()
    }
}

/// Percent and mute state of the default output.
pub fn volume() -> Option<(u8, bool)> {
    let endpoint = endpoint()?;
    // SAFETY: Plain queries.
    unsafe {
        let level = endpoint.GetMasterVolumeLevelScalar().ok()?;
        let muted = endpoint.GetMute().ok()?.as_bool();
        Some(((level * 100.0).round() as u8, muted))
    }
}

pub fn set_volume(percent: u8) {
    if let Some(endpoint) = endpoint() {
        // SAFETY: A null event context is allowed.
        unsafe {
            let _ = endpoint.SetMasterVolumeLevelScalar(f32::from(percent) / 100.0, std::ptr::null());
            let _ = endpoint.SetMute(false, std::ptr::null());
        }
    }
}

pub fn toggle_mute() {
    if let (Some(endpoint), Some((_, muted))) = (endpoint(), volume()) {
        // SAFETY: A null event context is allowed.
        unsafe {
            let _ = endpoint.SetMute(!muted, std::ptr::null());
        }
    }
}

pub fn devices() -> Vec<Device> {
    let list = || -> windows::core::Result<Vec<Device>> {
        // SAFETY: Plain COM calls on live objects.
        unsafe {
            let all = enumerator()?;
            let current = all
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()
                .and_then(|device| id_of(&device));
            let active = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut found = Vec::new();
            for index in 0..active.GetCount()? {
                let device = active.Item(index)?;
                let Some(id) = id_of(&device) else { continue };
                let store = device.OpenPropertyStore(STGM_READ)?;
                let name = store.GetValue(&PKEY_Device_FriendlyName)?.to_string();
                let is_current = current.as_ref() == Some(&id);
                found.push(Device { id, name, current: is_current });
            }
            Ok(found)
        }
    };
    list().unwrap_or_default()
}

pub fn set_default(id: &str) -> windows::core::Result<()> {
    let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
    // SAFETY: `id` is NUL-terminated and outlives the calls.
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
        for role in [eConsole, eMultimedia, eCommunications] {
            policy.set_default(PCWSTR(id.as_ptr()), role).ok()?;
        }
    }
    Ok(())
}
