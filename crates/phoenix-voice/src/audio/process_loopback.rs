use std::mem::{ManuallyDrop, size_of};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize, IAgileObject, IAgileObject_Impl,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, WaitForSingleObject,
};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{Interface, Ref, Result, implement};

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopbackFilter {
    ExcludeSelf,
    IncludePid(u32),
}

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct ActivationHandler {
    state: Arc<(Mutex<Option<Result<IAudioClient>>>, Condvar)>,
}

impl IAgileObject_Impl for ActivationHandler_Impl {}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        activateoperation: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> Result<()> {
        let res = (|| -> Result<IAudioClient> {
            let op = activateoperation.as_ref().ok_or_else(|| {
                windows::core::Error::from_hresult(windows::Win32::Foundation::E_POINTER)
            })?;
            let mut activate_hr = windows::core::HRESULT(0);
            let mut activated = None;
            // SAFETY: op is a valid COM interface pointer provided by ActivateAudioInterfaceAsync.
            unsafe {
                op.GetActivateResult(&mut activate_hr, &mut activated)?;
            }
            activate_hr.ok()?;
            let unk = activated.ok_or_else(|| {
                windows::core::Error::from_hresult(windows::Win32::Foundation::E_NOINTERFACE)
            })?;
            unk.cast::<IAudioClient>()
        })();
        let (lock, cv) = &*self.state;
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(res);
            cv.notify_all();
        }
        Ok(())
    }
}

struct EventHandle(HANDLE);

impl Drop for EventHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Owned Win32 event handle created by CreateEventW.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Balanced with successful CoInitializeEx on this dedicated thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub fn run(
    filter: LoopbackFilter,
    stop: &AtomicBool,
    send: &mut dyn FnMut(&[f32]) -> bool,
) -> std::result::Result<(), String> {
    // SAFETY: Run process loopback on a dedicated MTA thread (never on cpal's STA thread).
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com = ComGuard(init.is_ok());
    if let Err(e) = init.ok() {
        return Err(format!("CoInitializeEx(MTA): {e}"));
    }

    let (target_pid, mode) = match filter {
        // SAFETY: Always safe to query current process id.
        LoopbackFilter::ExcludeSelf => (
            unsafe { GetCurrentProcessId() },
            PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
        ),
        LoopbackFilter::IncludePid(pid) => {
            (pid, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)
        }
    };

    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: target_pid,
                ProcessLoopbackMode: mode,
            },
        },
    };

    let mut prop = PROPVARIANT::default();
    prop.Anonymous.Anonymous = ManuallyDrop::new(
        windows::Win32::System::Com::StructuredStorage::PROPVARIANT_0_0 {
            vt: VT_BLOB,
            wReserved1: 0,
            wReserved2: 0,
            wReserved3: 0,
            Anonymous: windows::Win32::System::Com::StructuredStorage::PROPVARIANT_0_0_0 {
                blob: BLOB {
                    cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                    pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS).cast(),
                },
            },
        },
    );

    let prop = ManuallyDrop::new(prop);

    let state = Arc::new((Mutex::new(None), Condvar::new()));
    let handler: IActivateAudioInterfaceCompletionHandler =
        ActivationHandler { state: state.clone() }.into();

    // SAFETY: params and prop stay alive until ActivateCompleted fires below.
    // ManuallyDrop prevents PROPVARIANT::drop from calling CoTaskMemFree on stack `params`.
    let _op = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*prop),
            &handler,
        )
    }
    .map_err(|e| format!("ActivateAudioInterfaceAsync: {e}"))?;

    let audio_client = {
        let (lock, cv) = &*state;
        let guard = lock.lock().map_err(|_| "activation mutex poisoned".to_string())?;
        let (guard, timeout) = cv
            .wait_timeout_while(guard, Duration::from_secs(3), |s| s.is_none())
            .map_err(|_| "activation wait failed".to_string())?;
        if timeout.timed_out() {
            return Err("process loopback activation timed out".into());
        }
        guard
            .as_ref()
            .expect("condvar exited with Some")
            .clone()
            .map_err(|e| format!("process loopback activation failed: {e}"))?
    };

    let wfx = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * u32::from(CHANNELS) * 4,
        nBlockAlign: CHANNELS * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };

    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
        | AUDCLNT_STREAMFLAGS_EVENTCALLBACK;

    // 20 ms buffer in 100-ns units.
    unsafe {
        audio_client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 200_000, 0, &wfx, None)
            .map_err(|e| format!("IAudioClient::Initialize: {e}"))?;
    }

    let event = EventHandle(
        unsafe { CreateEventW(None, false, false, None) }
            .map_err(|e| format!("CreateEventW: {e}"))?,
    );
    unsafe {
        audio_client
            .SetEventHandle(event.0)
            .map_err(|e| format!("SetEventHandle: {e}"))?;
    }

    let capture: IAudioCaptureClient = unsafe { audio_client.GetService() }
        .map_err(|e| format!("GetService<IAudioCaptureClient>: {e}"))?;

    unsafe {
        audio_client
            .Start()
            .map_err(|e| format!("IAudioClient::Start: {e}"))?;
    }

    let mut scratch: Vec<f32> = Vec::new();
    let silent_flag = AUDCLNT_BUFFERFLAGS_SILENT.0 as u32;
    while !stop.load(Ordering::Relaxed) {
        let waited = unsafe { WaitForSingleObject(event.0, 20) };
        if waited != WAIT_OBJECT_0 {
            continue;
        }
        loop {
            let next_frames = match unsafe { capture.GetNextPacketSize() } {
                Ok(n) => n,
                Err(e) => {
                    let _ = unsafe { audio_client.Stop() };
                    return Err(format!("GetNextPacketSize: {e}"));
                }
            };
            if next_frames == 0 {
                break;
            }
            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut frames_read = 0u32;
            let mut buf_flags = 0u32;
            if let Err(e) = unsafe {
                capture.GetBuffer(&mut data_ptr, &mut frames_read, &mut buf_flags, None, None)
            } {
                let _ = unsafe { audio_client.Stop() };
                return Err(format!("GetBuffer: {e}"));
            }
            let samples = frames_read as usize * usize::from(CHANNELS);
            if samples > 0 {
                scratch.clear();
                if buf_flags & silent_flag != 0 || data_ptr.is_null() {
                    scratch.resize(samples, 0.0);
                } else {
                    // SAFETY: WASAPI guarantees data_ptr holds frames_read * nBlockAlign bytes of f32 samples until ReleaseBuffer.
                    let slice = unsafe {
                        std::slice::from_raw_parts(data_ptr.cast::<f32>(), samples)
                    };
                    scratch.extend_from_slice(slice);
                }
            }
            let _ = unsafe { capture.ReleaseBuffer(frames_read) };
            if samples > 0 && !send(&scratch) {
                let _ = unsafe { audio_client.Stop() };
                return Ok(());
            }
        }
    }

    let _ = unsafe { audio_client.Stop() };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclude_self_process_loopback_starts_and_stops_on_windows() {
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut packets = 0usize;
            let res = run(LoopbackFilter::ExcludeSelf, &s2, &mut |_| {
                packets += 1;
                true
            });
            (res, packets)
        });
        std::thread::sleep(Duration::from_millis(120));
        stop.store(true, Ordering::Relaxed);
        let (res, _packets) = handle.join().unwrap();
        assert!(res.is_ok(), "process loopback failed: {res:?}");
    }
}
