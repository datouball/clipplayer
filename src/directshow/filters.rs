//! Only the interfaces used by the fixed DirectShow graph are exposed here.
//! The COM objects stay on the playback worker's apartment for their lifetime.
use crate::{err, Result};
use std::ffi::c_void;
use windows::Win32::Media::DirectShow::{
    IBaseFilter, IGraphBuilder, IPin, PINDIR_INPUT, PINDIR_OUTPUT, PIN_DIRECTION,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows_core::{
    imp::define_interface, IUnknown_Vtbl, Interface, GUID, HRESULT, HSTRING, PCWSTR,
};

pub const SOURCE: GUID = GUID::from_u128(0xb98d13e7_55db_4385_a33d_09fd1ba26338);
pub const VIDEO: GUID = GUID::from_u128(0xee30215d_164f_4a92_a4eb_9d4c13390f9f);
pub const AUDIO: GUID = GUID::from_u128(0xe8e73b6b_4cb3_44a4_be99_4f7bcb96e491);
pub const MADVR: GUID = GUID::from_u128(0xe1a8b82a_32ce_4b0d_be0d_aa68c772e423);
pub const VOBSUB: GUID = GUID::from_u128(0x93a22e7a_5091_45ef_ba61_6da26156a5d0);

pub fn add(graph: &IGraphBuilder, id: &GUID, name: &str) -> Result<IBaseFilter> {
    unsafe {
        let filter: IBaseFilter = CoCreateInstance(id, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("无法创建 {name}，请确认已安装同位数的组件 ({e})"))?;
        graph
            .AddFilter(&filter, &HSTRING::from(name))
            .map_err(err)?;
        Ok(filter)
    }
}

fn free_pins(filter: &IBaseFilter, direction: PIN_DIRECTION) -> Result<Vec<IPin>> {
    let mut pins = vec![];
    unsafe {
        let iter = filter.EnumPins().map_err(err)?;
        let mut slot = [None];
        while iter.Next(&mut slot, None).is_ok() {
            let Some(pin) = slot[0].take() else { break };
            if pin.QueryDirection().map_err(err)? == direction && pin.ConnectedTo().is_err() {
                pins.push(pin)
            }
        }
    }
    Ok(pins)
}

// ConnectDirect never asks Intelligent Connect to silently substitute another
// decoder, renderer or third-party filter for the requested components.
pub fn connect(
    graph: &IGraphBuilder,
    from: &IBaseFilter,
    to: &IBaseFilter,
    label: &str,
) -> Result<()> {
    let outputs = free_pins(from, PINDIR_OUTPUT)?;
    let inputs = free_pins(to, PINDIR_INPUT)?;
    let mut reason = "找不到可用引脚".to_owned();
    for output in &outputs {
        for input in &inputs {
            match unsafe { graph.ConnectDirect(output, input, None) } {
                Ok(()) => return Ok(()),
                Err(e) => reason = err(e),
            }
        }
    }
    Err(format!("{label} 连接失败：{reason}"))
}

// Stable, partial COM vtables from LAVFilters/include/LAVVideoSettings.h.
// Unused slots are pointer-sized; only the declared methods are ever called.
type This = *mut c_void;
define_interface!(
    LavSettings,
    LavSettingsVtable,
    0xfa40d6e9_4d38_4761_add2_71a9ec5fd32f
);
#[repr(C)]
pub struct LavSettingsVtable {
    base: IUnknown_Vtbl,
    runtime: unsafe extern "system" fn(This, i32) -> HRESULT,
    formats_through_hw_check: [usize; 17],
    set_hw: unsafe extern "system" fn(This, i32) -> HRESULT,
}
define_interface!(
    LavStatus,
    LavStatusVtable,
    0x1cc2385f_36fa_41b1_9942_5024ce0235dc
);
#[repr(C)]
pub struct LavStatusVtable {
    base: IUnknown_Vtbl,
    decoder: unsafe extern "system" fn(This) -> PCWSTR,
}
pub fn configure_video(video: &IBaseFilter, choice: &str) -> Result<()> {
    let mode = match choice {
        "system" => return Ok(()),
        "none" => 0,
        "cuda" => 1,
        "dxva2" => 3,
        "d3d11" => 5,
        _ => return Err("未知的 LAV 硬件解码模式".into()),
    };
    let config: LavSettings = video.cast().map_err(err)?;
    unsafe {
        // Runtime mode is essential: never modify the system LAV preferences.
        (config.vtable().runtime)(config.as_raw(), 1)
            .ok()
            .map_err(err)?;
        (config.vtable().set_hw)(config.as_raw(), mode)
            .ok()
            .map_err(err)
    }
}
pub fn active_decoder(video: &IBaseFilter) -> String {
    let Ok(status) = video.cast::<LavStatus>() else {
        return String::new();
    };
    unsafe {
        let name = (status.vtable().decoder)(status.as_raw());
        if name.is_null() {
            String::new()
        } else {
            name.to_string().unwrap_or_default()
        }
    }
}

// IDirectVobSub, defined in xy-VSFilter's IDirectVobSub.h. The hide flag
// is a one-byte C++ bool, unlike LAV's Win32 BOOL.
define_interface!(VobSub, VobSubVtable, 0xebe1fb08_3957_47ca_af13_5827e5442e56);
#[repr(C)]
pub struct VobSubVtable {
    base: IUnknown_Vtbl,
    get_file: usize,
    put_file: unsafe extern "system" fn(This, *mut u16) -> HRESULT,
    count: unsafe extern "system" fn(This, *mut i32) -> HRESULT,
    name: unsafe extern "system" fn(This, i32, *mut windows_core::PWSTR) -> HRESULT,
    get_selected: usize,
    select: unsafe extern "system" fn(This, i32) -> HRESULT,
    get_hide: usize,
    hide: unsafe extern "system" fn(This, bool) -> HRESULT,
    buffering_through_get_timing: [usize; 15],
    timing: unsafe extern "system" fn(This, i32, i32, i32) -> HRESULT,
}
impl VobSub {
    pub fn visible(&self, on: bool) -> Result<()> {
        unsafe { (self.vtable().hide)(self.as_raw(), !on).ok().map_err(err) }
    }
    pub fn delay(&self, seconds: f64) -> Result<()> {
        unsafe {
            (self.vtable().timing)(self.as_raw(), (seconds * 1000.).round() as i32, 1000, 1000)
                .ok()
                .map_err(err)
        }
    }
    pub fn external(&self, file: &str) -> Result<()> {
        let mut path: Vec<u16> = file.encode_utf16().chain([0]).collect();
        unsafe {
            (self.vtable().put_file)(self.as_raw(), path.as_mut_ptr())
                .ok()
                .map_err(err)?;
            let mut count = 0;
            (self.vtable().count)(self.as_raw(), &mut count)
                .ok()
                .map_err(err)?;
            if count == 0 {
                return Err("DirectVobSub 无法加载这份字幕".into());
            }
            (self.vtable().select)(self.as_raw(), 0).ok().map_err(err)
        }
    }
    pub fn embedded(&self) -> Result<()> {
        unsafe {
            let mut count = 0;
            (self.vtable().count)(self.as_raw(), &mut count)
                .ok()
                .map_err(err)?;
            if count > 0 {
                (self.vtable().select)(self.as_raw(), count - 1)
                    .ok()
                    .map_err(err)?;
            }
        }
        Ok(())
    }
}

// EVR does not expose IBasicVideo. Read the negotiated output format on
// LAV Video's connected pin so frame stepping uses the actual source rate.
pub fn video_rate(video: &IBaseFilter) -> Option<f64> {
    use windows::Win32::{Media::MediaFoundation::*, System::Com::CoTaskMemFree};
    unsafe {
        let iter = video.EnumPins().ok()?;
        let mut slot = [None];
        while iter.Next(&mut slot, None).is_ok() {
            let pin = slot[0].take()?;
            if pin.QueryDirection().ok()? != PINDIR_OUTPUT {
                continue;
            }
            let mut mt = AM_MEDIA_TYPE::default();
            pin.ConnectionMediaType(&mut mt).ok()?;
            let period = if mt.pbFormat.is_null() {
                0
            } else if mt.formattype == FORMAT_VideoInfo
                && mt.cbFormat as usize >= std::mem::size_of::<VIDEOINFOHEADER>()
            {
                mt.pbFormat
                    .cast::<VIDEOINFOHEADER>()
                    .read_unaligned()
                    .AvgTimePerFrame
            } else if mt.formattype == FORMAT_VideoInfo2
                && mt.cbFormat as usize >= std::mem::size_of::<VIDEOINFOHEADER2>()
            {
                mt.pbFormat
                    .cast::<VIDEOINFOHEADER2>()
                    .read_unaligned()
                    .AvgTimePerFrame
            } else {
                0
            };
            std::mem::ManuallyDrop::drop(&mut mt.pUnk);
            CoTaskMemFree(Some(mt.pbFormat.cast()));
            if period > 0 {
                return Some(10_000_000. / period as f64);
            }
        }
    }
    None
}
