#[cfg(not(windows))]
use std::io::Read;
#[cfg(not(windows))]
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use super::AudioEncoder;
use super::opus::{FRAME_SAMPLES, OpusEncoder};
use crate::connection::AudioOut;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Tone,
    Monitor,
    #[cfg(windows)]
    Process(u32),
}

pub const BITRATE: i32 = 128_000;

pub struct Soundshare {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[cfg(not(windows))]
struct Parec(Child);

#[cfg(not(windows))]
impl Drop for Parec {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn tone_frame(n: u64) -> Vec<i16> {
    let mut pcm = Vec::with_capacity(FRAME_SAMPLES * 2);
    for i in 0..FRAME_SAMPLES as u64 {
        let t = (n * FRAME_SAMPLES as u64 + i) as f32 / 48_000.;
        let s = ((t * 330. * std::f32::consts::TAU).sin() * 1200.) as i16;
        pcm.extend_from_slice(&[s, s]);
    }
    pcm
}

impl Soundshare {
    pub fn start(source: Source, out: UnboundedSender<AudioOut>) -> Result<Self> {
        let mut enc = OpusEncoder::new_audio(true, BITRATE)?;
        let feed = match source {
            Source::Monitor => monitor_feed()?,
            #[cfg(windows)]
            Source::Process(pid) => process_feed(pid)?,
            Source::Tone => Feed::Tone,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("phoenix-soundshare".into())
            .spawn(move || {
                let mut silent_frames = 0u32;
                let mut send = |pcm: &[i16]| {
                    let is_silent = pcm.iter().all(|s| s.unsigned_abs() < 8);
                    let frame = if is_silent {
                        silent_frames = silent_frames.saturating_add(1);
                        if silent_frames >= 15 {
                            AudioOut::End
                        } else {
                            match enc.encode(pcm) {
                                Ok(f) => AudioOut::Frame(f),
                                Err(_) => return true,
                            }
                        }
                    } else {
                        silent_frames = 0;
                        match enc.encode(pcm) {
                            Ok(f) => AudioOut::Frame(f),
                            Err(_) => return true,
                        }
                    };
                    out.send(frame).is_ok()
                };
                match feed {
                    #[cfg(not(windows))]
                    Feed::Parec(mut parec) => {
                        let Some(mut stdout) = parec.0.stdout.take() else { return };
                        let mut buf = vec![0u8; FRAME_SAMPLES * 4];
                        while !s2.load(Ordering::Relaxed) {
                            if stdout.read_exact(&mut buf).is_err() {
                                break;
                            }
                            let pcm: Vec<i16> = buf.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                            if !send(&pcm) {
                                break;
                            }
                        }
                        drop(parec);
                    }
                    Feed::Tone => {
                        let mut next = Instant::now();
                        let mut n = 0u64;
                        while !s2.load(Ordering::Relaxed) {
                            next += Duration::from_millis(20);
                            let now = Instant::now();
                            if next > now {
                                std::thread::sleep(next - now);
                            } else {
                                next = now;
                            }
                            if !send(&tone_frame(n)) {
                                break;
                            }
                            n += 1;
                        }
                    }
                    #[cfg(feature = "audio")]
                    Feed::Loopback(pid) => loopback_loop(pid, &s2, &mut send),
                }
            })
            .map_err(Error::Io)?;
        Ok(Self { stop, thread: Some(thread) })
    }
}

enum Feed {
    #[cfg(not(windows))]
    Parec(Parec),
    Tone,
    #[cfg(feature = "audio")]
    Loopback(Option<u32>),
}

#[cfg(windows)]
fn monitor_feed() -> Result<Feed> {
    #[cfg(feature = "audio")]
    {
        Ok(Feed::Loopback(None))
    }
    #[cfg(not(feature = "audio"))]
    {
        Err(Error::Encoder("wasapi loopback requires audio feature".into()))
    }
}

#[cfg(windows)]
fn process_feed(pid: u32) -> Result<Feed> {
    #[cfg(feature = "audio")]
    {
        Ok(Feed::Loopback(Some(pid)))
    }
    #[cfg(not(feature = "audio"))]
    {
        let _ = pid;
        Err(Error::Encoder("wasapi process loopback requires audio feature".into()))
    }
}

#[cfg(not(windows))]
fn monitor_feed() -> Result<Feed> {
    match Command::new("parec")
        .args(["--device=@DEFAULT_MONITOR@", "--format=s16le", "--rate=48000", "--channels=2", "--latency-msec=20"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => Ok(Feed::Parec(Parec(child))),
        Err(e) => loopback_or(e),
    }
}

#[cfg(all(not(windows), feature = "audio"))]
fn loopback_or(_: std::io::Error) -> Result<Feed> {
    Ok(Feed::Loopback(None))
}

#[cfg(all(not(windows), not(feature = "audio")))]
fn loopback_or(e: std::io::Error) -> Result<Feed> {
    Err(Error::Encoder(format!("parec: {e}")))
}

#[cfg(feature = "audio")]
fn loopback_loop(pid: Option<u32>, stop: &AtomicBool, send: &mut dyn FnMut(&[i16]) -> bool) {
    use crate::audio::dsp::{Resampler, to_i16};
    #[cfg(windows)]
    {
        use crate::audio::process_loopback::{LoopbackFilter, run as run_process_loopback};
        let filter = match pid {
            Some(p) if p > 0 => LoopbackFilter::IncludePid(p),
            _ => LoopbackFilter::ExcludeSelf,
        };
        let mut retries = 0u32;
        while !stop.load(Ordering::Relaxed) {
            let mut pending: Vec<f32> = Vec::new();
            let mut emitted = false;
            let res = run_process_loopback(filter, stop, &mut |chunk| {
                emitted = true;
                pending.extend_from_slice(chunk);
                let mut sent = 0;
                while pending.len() - sent >= FRAME_SAMPLES * 2 {
                    if !send(&to_i16(&pending[sent..sent + FRAME_SAMPLES * 2])) {
                        return false;
                    }
                    sent += FRAME_SAMPLES * 2;
                }
                pending.drain(..sent);
                true
            });
            match res {
                Ok(()) => {
                    tracing::info!(?filter, emitted, "stream audio process loopback ended");
                    return;
                }
                Err(e) => {
                    if !stop.load(Ordering::Relaxed) && retries < 3 {
                        retries += 1;
                        tracing::warn!(?filter, retries, error = %e, "process loopback error, retrying");
                        std::thread::sleep(Duration::from_millis(300));
                        continue;
                    }
                    tracing::warn!(?filter, error = %e, "process loopback unavailable, falling back to device loopback");
                    break;
                }
            }
        }
        if stop.load(Ordering::Relaxed) {
            return;
        }
    }
    let _ = pid;
    let (tx, rx) = std::sync::mpsc::channel();
    let Some((stream, rate)) = crate::audio::device::open_loopback(tx) else {
        tracing::warn!("no output loopback for the stream sound");
        return;
    };
    tracing::info!(rate, "stream audio loopback started");
    let mut rs = Resampler::new(rate, 48_000, 2);
    let mut pending: Vec<f32> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => rs.process(&chunk, &mut pending),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let mut sent = 0;
        while pending.len() - sent >= FRAME_SAMPLES * 2 {
            if !send(&to_i16(&pending[sent..sent + FRAME_SAMPLES * 2])) {
                drop(stream);
                return;
            }
            sent += FRAME_SAMPLES * 2;
        }
        pending.drain(..sent);
    }
    drop(stream);
}

impl Drop for Soundshare {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tone_frames_are_20ms_stereo() {
        let f = super::tone_frame(3);
        assert_eq!(f.len(), super::FRAME_SAMPLES * 2);
        assert!(f.iter().any(|s| *s != 0));
    }

    #[cfg(all(windows, feature = "audio"))]
    #[test]
    fn windows_monitor_uses_wasapi_loopback_directly() {
        assert!(matches!(super::monitor_feed(), Ok(super::Feed::Loopback(None))));
        assert!(matches!(super::process_feed(1234), Ok(super::Feed::Loopback(Some(1234)))));
    }
}
