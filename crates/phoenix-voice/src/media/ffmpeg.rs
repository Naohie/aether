use std::collections::VecDeque;
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{OnceLock, mpsc};

use super::{EncodedVideo, VideoEncoder, VideoFrame};
use crate::codec::{Codec, H264Profile, VideoEncoderConfig};
use crate::rtp::h264;
use crate::{Error, Result};

pub fn ffmpeg_command() -> Command {
    #[cfg(windows)]
    let bin = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("ffmpeg.exe")))
        .filter(|p| p.is_file())
        .map(std::ffi::OsString::from)
        .unwrap_or_else(|| std::ffi::OsString::from("ffmpeg"));
    #[cfg(not(windows))]
    let bin = std::ffi::OsString::from("ffmpeg");
    #[allow(unused_mut)]
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        ffmpeg_command().arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    })
}

fn spawn_stderr_drain(stderr: Option<std::process::ChildStderr>, label: &'static str) {
    let Some(stderr) = stderr else { return };
    let _ = std::thread::Builder::new().name("phoenix-ffmpeg-err".into()).spawn(move || {
        use std::io::BufRead;
        let reader = std::io::BufReader::new(stderr);
        for (i, line) in reader.lines().enumerate() {
            let Ok(line) = line else { break };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if i < 20 {
                tracing::warn!("{label}: {trimmed}");
            }
        }
    });
}

pub fn parse_nvenc_available(out: &str) -> bool {
    out.lines().any(|line| {
        let mut parts = line.split_whitespace();
        let (Some(flags), Some(name)) = (parts.next(), parts.next()) else { return false };
        flags.starts_with('V') && name == "h264_nvenc"
    })
}

pub fn nvenc_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        ffmpeg_command()
            .args(["-hide_banner", "-encoders"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .is_some_and(|o| parse_nvenc_available(&String::from_utf8_lossy(&o.stdout)))
    })
}

pub fn split_access_units(buf: &mut Vec<u8>, out: &mut Vec<Vec<u8>>) {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 4 <= buf.len() {
        if i + 5 <= buf.len() && buf[i] == 0 && buf[i + 1] == 0 && buf[i + 2] == 0 && buf[i + 3] == 1 && (buf[i + 4] & 0x1f) == 9 {
            starts.push(i);
            i += 5;
        } else if buf[i] == 0 && buf[i + 1] == 0 && buf[i + 2] == 1 && (buf[i + 3] & 0x1f) == 9 {
            starts.push(i);
            i += 4;
        } else {
            i += 1;
        }
    }
    if starts.len() < 2 {
        return;
    }
    for w in starts.windows(2) {
        out.push(buf[w[0]..w[1]].to_vec());
    }
    let last = *starts.last().unwrap_or(&0);
    buf.drain(..last);
}

pub struct FfmpegH264 {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Vec<u8>>,
    config: VideoEncoderConfig,
    frames: u64,
    pending: AccessUnitQueue,
    using_nvenc: bool,
}

static NVENC_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn mark_nvenc_failed() {
    NVENC_FAILED.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn nvenc_failed() -> bool {
    NVENC_FAILED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn parse_ddagrab_available(out: &str) -> bool {
    out.lines().any(|line| line.split_whitespace().nth(1) == Some("ddagrab"))
}

pub fn ddagrab_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        ffmpeg_command()
            .args(["-hide_banner", "-filters"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .is_some_and(|o| parse_ddagrab_available(&String::from_utf8_lossy(&o.stdout)))
    })
}

fn spawn_au_reader(mut stdout: std::process::ChildStdout, name: &'static str) -> Result<mpsc::Receiver<Vec<u8>>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let mut buf = Vec::new();
            let mut chunk = vec![0u8; 64 * 1024];
            let mut aus = Vec::new();
            while let Ok(n) = stdout.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
                split_access_units(&mut buf, &mut aus);
                for au in aus.drain(..) {
                    if tx.send(au).is_err() {
                        return;
                    }
                }
            }
            if !buf.is_empty() {
                let _ = tx.send(buf);
            }
        })
        .map_err(Error::Io)?;
    Ok(rx)
}

#[derive(Default)]
pub struct AccessUnitQueue {
    pts: VecDeque<u64>,
    units: VecDeque<Vec<u8>>,
}

impl AccessUnitQueue {
    pub fn submitted(&mut self, pts_us: u64) {
        self.pts.push_back(pts_us);
    }

    pub fn received(&mut self, au: Vec<u8>) {
        self.units.push_back(au);
    }

    pub fn next(&mut self, fallback_pts: u64) -> Option<EncodedVideo> {
        let data = self.units.pop_front()?;
        let pts_us = self.pts.pop_front().unwrap_or(fallback_pts);
        Some(EncodedVideo { codec: Codec::H264, keyframe: h264::is_keyframe(&data), data, pts_us })
    }

    pub fn drain(&mut self) -> Vec<EncodedVideo> {
        let mut out = Vec::new();
        while let Some(e) = self.next(0) {
            out.push(e);
        }
        out
    }
}

pub fn x264_threads(width: u32, height: u32, fps: u32) -> u32 {
    if u64::from(width) * u64::from(height) * u64::from(fps) <= 1920 * 1080 * 60 { 1 } else { 2 }
}

pub fn x264_rate_args(config: &VideoEncoderConfig) -> Vec<String> {
    let max = (config.bitrate_bps / 1000).max(100);
    let min = (config.min_bitrate_bps / 1000).min(max);
    vec!["-b:v".into(), format!("{max}k"), "-minrate".into(), format!("{min}k"), "-maxrate".into(), format!("{max}k"), "-bufsize".into(), format!("{}k", max * 2)]
}

fn h264_profile_name(config: &VideoEncoderConfig) -> &'static str {
    match config.h264_profile.unwrap_or(H264Profile::ConstrainedBaseline) {
        H264Profile::ConstrainedBaseline => "baseline",
        H264Profile::Main => "main",
    }
}

pub fn nvenc_args(config: &VideoEncoderConfig) -> Vec<String> {
    let max = (config.bitrate_bps / 1000).max(100);
    let buf = max.max(1000);
    let profile = h264_profile_name(config);
    vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "rgba".into(),
        "-s".into(),
        format!("{}x{}", config.width, config.height),
        "-r".into(),
        config.fps.to_string(),
        "-i".into(),
        "-".into(),
        "-c:v".into(),
        "h264_nvenc".into(),
        "-preset".into(),
        "p3".into(),
        "-tune".into(),
        "ull".into(),
        "-rc".into(),
        "cbr".into(),
        "-zerolatency".into(),
        "1".into(),
        "-profile:v".into(),
        profile.into(),
        "-bf".into(),
        "0".into(),
        "-g".into(),
        config.keyframe_interval.max(1).to_string(),
        "-forced-idr".into(),
        "1".into(),
        "-aud".into(),
        "1".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-b:v".into(),
        format!("{max}k"),
        "-maxrate".into(),
        format!("{max}k"),
        "-bufsize".into(),
        format!("{buf}k"),
        "-bsf:v".into(),
        "dump_extra".into(),
        "-f".into(),
        "h264".into(),
        "-".into(),
    ]
}

pub fn ddagrab_args(output_idx: u32, config: &VideoEncoderConfig, native_size: Option<(u32, u32)>, use_nvenc: bool) -> Vec<String> {
    let max = (config.bitrate_bps / 1000).max(100);
    let buf = max.max(1000);
    let profile = h264_profile_name(config);
    let gop = config.keyframe_interval.max(1).to_string();
    let is_native = native_size == Some((config.width, config.height));
    let mut args = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-filter_threads".into(),
        host_filter_threads().to_string(),
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        format!("ddagrab=output_idx={output_idx}:framerate={}:draw_mouse=1", config.fps.max(1)),
    ];
    if use_nvenc {
        let vf = if is_native {
            "hwdownload,format=bgra,format=nv12".to_string()
        } else {
            format!(
                "hwdownload,format=bgra,scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=bilinear,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,format=nv12",
                w = config.width,
                h = config.height,
            )
        };
        args.extend(["-vf".into(), vf]);
        args.extend([
            "-c:v".into(),
            "h264_nvenc".into(),
            "-preset".into(),
            "p3".into(),
            "-tune".into(),
            "ull".into(),
            "-rc".into(),
            "cbr".into(),
            "-zerolatency".into(),
            "1".into(),
            "-profile:v".into(),
            profile.into(),
            "-bf".into(),
            "0".into(),
            "-g".into(),
            gop,
            "-forced-idr".into(),
            "1".into(),
            "-aud".into(),
            "1".into(),
            "-b:v".into(),
            format!("{max}k"),
            "-maxrate".into(),
            format!("{max}k"),
            "-bufsize".into(),
            format!("{buf}k"),
            "-bsf:v".into(),
            "dump_extra".into(),
            "-f".into(),
            "h264".into(),
            "-".into(),
        ]);
    } else {
        let vf = if is_native {
            "hwdownload,format=bgra,format=yuv420p".to_string()
        } else {
            format!(
                "hwdownload,format=bgra,scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=bilinear,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,format=yuv420p",
                w = config.width,
                h = config.height,
            )
        };
        args.extend([
            "-vf".into(),
            vf,
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "ultrafast".into(),
            "-tune".into(),
            "zerolatency".into(),
            "-profile:v".into(),
            profile.into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-bf".into(),
            "0".into(),
            "-g".into(),
            gop,
        ]);
        args.extend(x264_rate_args(config));
        args.extend([
            "-x264-params".into(),
            format!("aud=1:repeat-headers=1:sliced-threads=0:threads={}", x264_threads(config.width, config.height, config.fps)),
            "-f".into(),
            "h264".into(),
            "-".into(),
        ]);
    }
    args
}

#[cfg(windows)]
pub struct FfmpegDirectH264 {
    child: Child,
    rx: mpsc::Receiver<Vec<u8>>,
    using_nvenc: bool,
}

#[cfg(windows)]
impl FfmpegDirectH264 {
    pub fn spawn(output_idx: u32, config: &VideoEncoderConfig, native_size: Option<(u32, u32)>) -> Result<Self> {
        let use_nvenc = nvenc_available() && !nvenc_failed();
        if use_nvenc
            && let Ok(direct) = Self::spawn_with_encoder(output_idx, config, native_size, true)
        {
            return Ok(direct);
        }
        Self::spawn_with_encoder(output_idx, config, native_size, false)
    }

    pub fn spawn_with_encoder(output_idx: u32, config: &VideoEncoderConfig, native_size: Option<(u32, u32)>, use_nvenc: bool) -> Result<Self> {
        let mut child = ffmpeg_command()
            .args(ddagrab_args(output_idx, config, native_size, use_nvenc))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Encoder(format!("ffmpeg ddagrab: {e}")))?;
        spawn_stderr_drain(child.stderr.take(), "ffmpeg ddagrab");
        if !matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Encoder("ffmpeg ddagrab exited immediately".into()));
        }
        let stdout = child.stdout.take().ok_or(Error::Encoder("ffmpeg ddagrab stdout".into()))?;
        let rx = match spawn_au_reader(stdout, "phoenix-ddagrab-out") {
            Ok(rx) => rx,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };
        Ok(Self { child, rx, using_nvenc: use_nvenc })
    }

    pub fn recv_timeout(&self, timeout: std::time::Duration) -> std::result::Result<Vec<u8>, mpsc::RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }

    pub fn using_nvenc(&self) -> bool {
        self.using_nvenc
    }
}

#[cfg(windows)]
impl Drop for FfmpegDirectH264 {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(windows)]
fn try_spawn_nvenc(config: &VideoEncoderConfig) -> Option<Child> {
    if !nvenc_available() || nvenc_failed() {
        return None;
    }
    let mut child = ffmpeg_command()
        .args(nvenc_args(config))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    spawn_stderr_drain(child.stderr.take(), "ffmpeg h264_nvenc");
    if matches!(child.try_wait(), Ok(None)) {
        Some(child)
    } else {
        let _ = child.kill();
        let _ = child.wait();
        None
    }
}

fn spawn_x264(config: &VideoEncoderConfig) -> Result<Child> {
    let profile = h264_profile_name(config);
    let high_res_fps = u64::from(config.width) * u64::from(config.height) * u64::from(config.fps) > 1920 * 1080 * 30;
    let preset = if !high_res_fps && config.h264_profile == Some(H264Profile::Main) { "veryfast" } else { "ultrafast" };
    let mut child = ffmpeg_command()
        .args(["-hide_banner", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
        .arg(format!("{}x{}", config.width, config.height))
        .args(["-r", &config.fps.to_string(), "-i", "-", "-c:v", "libx264", "-preset", preset, "-tune", "zerolatency", "-profile:v", profile])
        .args(["-pix_fmt", "yuv420p", "-bf", "0", "-g", &config.keyframe_interval.max(1).to_string()])
        .args(x264_rate_args(config))
        .args(["-x264-params", &format!("aud=1:repeat-headers=1:sliced-threads=0:threads={}", x264_threads(config.width, config.height, config.fps))])
        .args(["-f", "h264", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Encoder(format!("ffmpeg: {e}")));
    if let Ok(c) = &mut child {
        spawn_stderr_drain(c.stderr.take(), "ffmpeg libx264");
    }
    child
}

impl FfmpegH264 {
    fn from_child(mut child: Child, config: &VideoEncoderConfig, using_nvenc: bool) -> Result<Self> {
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or(Error::Encoder("ffmpeg stdout".into()))?;
        let rx = spawn_au_reader(stdout, "phoenix-h264-out")?;
        Ok(Self { child, stdin, rx, config: config.clone(), frames: 0, pending: AccessUnitQueue::default(), using_nvenc })
    }

    pub fn spawn(config: &VideoEncoderConfig) -> Result<Self> {
        #[cfg(windows)]
        let (child, using_nvenc) = match try_spawn_nvenc(config) {
            Some(c) => (c, true),
            None => (spawn_x264(config)?, false),
        };
        #[cfg(not(windows))]
        let (child, using_nvenc) = (spawn_x264(config)?, false);
        Self::from_child(child, config, using_nvenc)
    }

    fn spawn_x264_only(config: &VideoEncoderConfig) -> Result<Self> {
        Self::from_child(spawn_x264(config)?, config, false)
    }
}

impl Drop for FfmpegH264 {
    fn drop(&mut self) {
        self.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl VideoEncoder for FfmpegH264 {
    fn codec(&self) -> Codec {
        Codec::H264
    }

    fn encode(&mut self, frame: &VideoFrame, _force_keyframe: bool) -> Result<Option<EncodedVideo>> {
        if frame.width != self.config.width || frame.height != self.config.height {
            return Err(Error::Encoder("frame size changed".into()));
        }
        let write_result = self
            .stdin
            .as_mut()
            .ok_or_else(|| Error::Encoder("ffmpeg closed".into()))
            .and_then(|stdin| stdin.write_all(&frame.data).map_err(|e| Error::Encoder(format!("ffmpeg write: {e}"))));
        if let Err(err) = write_result {
            if self.using_nvenc && self.frames <= 5 {
                mark_nvenc_failed();
                tracing::warn!(error = %err, "h264_nvenc failed, falling back to libx264");
                *self = Self::spawn_x264_only(&self.config)?;
                let stdin = self.stdin.as_mut().ok_or_else(|| Error::Encoder("ffmpeg closed".into()))?;
                stdin.write_all(&frame.data).map_err(|e| Error::Encoder(format!("ffmpeg write: {e}")))?;
            } else {
                return Err(err);
            }
        }
        self.frames += 1;
        self.pending.submitted(frame.pts_us);
        while let Ok(au) = self.rx.try_recv() {
            self.pending.received(au);
        }
        Ok(self.pending.next(frame.pts_us))
    }

    fn drain(&mut self) -> Vec<EncodedVideo> {
        while let Ok(au) = self.rx.try_recv() {
            self.pending.received(au);
        }
        self.pending.drain()
    }

    fn set_bitrate(&mut self, bps: u32) -> Result<()> {
        self.config.bitrate_bps = bps.max(self.config.min_bitrate_bps);
        Ok(())
    }
}

pub const CAMERA_MAX: (u32, u32) = (1280, 720);
pub const STREAM_MAX: (u32, u32) = (2560, 1440);

#[cfg(target_os = "macos")]
const PLATFORM_HWACCEL: Option<&str> = Some("videotoolbox");
#[cfg(target_os = "windows")]
const PLATFORM_HWACCEL: Option<&str> = Some("d3d11va");
#[cfg(target_os = "linux")]
const PLATFORM_HWACCEL: Option<&str> = Some("auto");
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
const PLATFORM_HWACCEL: Option<&str> = None;

pub fn hwaccel() -> Option<String> {
    match std::env::var("PHOENIX_VIDEO_HWACCEL") {
        Ok(v) if v.is_empty() || v == "none" || v == "0" => None,
        Ok(v) => Some(v),
        Err(_) => PLATFORM_HWACCEL.map(str::to_string),
    }
}

pub fn decoder_hwaccel(codec: Codec) -> Option<String> {
    if matches!(codec, Codec::Av1 | Codec::Vp8) && std::env::var_os("PHOENIX_VIDEO_HWACCEL").is_none() {
        return None;
    }
    hwaccel()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecoderSupport {
    pub codecs: Vec<Codec>,
    pub dav1d: bool,
}

pub fn parse_decoder_list(out: &str) -> DecoderSupport {
    let mut d = DecoderSupport::default();
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        let (Some(flags), Some(name)) = (parts.next(), parts.next()) else { continue };
        if !flags.starts_with('V') {
            continue;
        }
        let codec = match name {
            "h264" => Some(Codec::H264),
            "vp8" | "libvpx" => Some(Codec::Vp8),
            "av1" | "libdav1d" | "libaom-av1" => Some(Codec::Av1),
            _ => None,
        };
        if name == "libdav1d" {
            d.dav1d = true;
        }
        if let Some(c) = codec
            && !d.codecs.contains(&c)
        {
            d.codecs.push(c);
        }
    }
    d.codecs.sort_by_key(|c| match c {
        Codec::Av1 => 0,
        Codec::H264 => 1,
        _ => 2,
    });
    d
}

pub fn decoder_support() -> &'static DecoderSupport {
    static S: std::sync::OnceLock<DecoderSupport> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        ffmpeg_command()
            .args(["-hide_banner", "-decoders"])
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| parse_decoder_list(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    })
}

pub fn ivf_fourcc(codec: Codec) -> Option<&'static [u8; 4]> {
    match codec {
        Codec::H264 => Some(b"H264"),
        Codec::Vp8 => Some(b"VP80"),
        Codec::Av1 => Some(b"AV01"),
        _ => None,
    }
}

pub fn ivf_header(codec: Codec, width: u16, height: u16) -> Option<[u8; 32]> {
    let mut h = [0u8; 32];
    h[0..4].copy_from_slice(b"DKIF");
    h[6..8].copy_from_slice(&32u16.to_le_bytes());
    h[8..12].copy_from_slice(ivf_fourcc(codec)?);
    h[12..14].copy_from_slice(&width.to_le_bytes());
    h[14..16].copy_from_slice(&height.to_le_bytes());
    h[16..20].copy_from_slice(&90_000u32.to_le_bytes());
    h[20..24].copy_from_slice(&1u32.to_le_bytes());
    Some(h)
}

pub fn ivf_frame(codec: Codec, frame: &[u8], pts: u64) -> Result<Vec<u8>> {
    let body = match codec {
        Codec::Av1 => {
            let mut v = vec![(crate::rtp::av1::OBU_TEMPORAL_DELIMITER << 3) | 0x02, 0];
            v.extend_from_slice(&crate::rtp::av1::with_obu_sizes(frame)?);
            std::borrow::Cow::Owned(v)
        }
        _ => std::borrow::Cow::Borrowed(frame),
    };
    let mut out = Vec::with_capacity(body.len() + 12);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&pts.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

pub fn adaptive_filter_threads(cores: usize) -> u32 {
    (cores / 2).clamp(1, 4) as u32
}

pub fn host_cores() -> usize {
    std::thread::available_parallelism().map(usize::from).unwrap_or(2)
}

pub fn host_filter_threads() -> u32 {
    adaptive_filter_threads(host_cores())
}

pub fn software_av1_max(requested: (u32, u32), cores: usize) -> (u32, u32) {
    if cores >= 8 {
        requested
    } else if cores >= 6 {
        (requested.0.min(1920), requested.1.min(1080))
    } else {
        (requested.0.min(1280), requested.1.min(720))
    }
}

pub fn decode_args(codec: Codec, max: (u32, u32), hwaccel: Option<&str>, dav1d: bool) -> Vec<String> {
    decode_args_for_cores(codec, max, hwaccel, dav1d, host_cores())
}

pub fn decode_args_for_cores(codec: Codec, max: (u32, u32), hwaccel: Option<&str>, dav1d: bool, cores: usize) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error"].map(String::from).to_vec();
    let software_av1 = codec == Codec::Av1 && hwaccel.is_none();
    let max = if software_av1 { software_av1_max(max, cores) } else { max };
    if let Some(h) = hwaccel {
        a.extend(["-hwaccel".into(), h.into()]);
    }
    let filter_threads = adaptive_filter_threads(cores).to_string();
    let threads = if software_av1 { (cores / 2).clamp(2, 6).to_string() } else { (cores / 4).clamp(2, 4).to_string() };
    a.extend(["-filter_threads", &filter_threads, "-threads", &threads, "-probesize", "32", "-analyzeduration", "0", "-flags", "low_delay"].map(String::from));
    if codec == Codec::Av1 {
        if hwaccel.is_some() {
            a.extend(["-c:v", "av1"].map(String::from));
        } else if dav1d {
            a.extend(["-c:v", "libdav1d", "-max_frame_delay", "3"].map(String::from));
        }
    }
    a.extend(["-f", "ivf", "-i", "-", "-vf"].map(String::from));
    a.push(format!(
        "scale=w='min(iw,{})':h='min(ih,{})':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=bilinear,format=bgra,vflip",
        max.0, max.1
    ));
    a.extend(["-fps_mode", "passthrough", "-flush_packets", "1", "-f", "image2pipe", "-c:v", "bmp", "-threads", "1", "-pix_fmt", "bgra", "-"].map(String::from));
    a
}

fn read_video_bitmap(input: &mut impl Read) -> Option<(u32, u32, Vec<u8>)> {
    let mut header = [0; 54];
    input.read_exact(&mut header).ok()?;
    if &header[..2] != b"BM" || header[26..34] != [1, 0, 32, 0, 0, 0, 0, 0] {
        return None;
    }
    let field = |i| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    let (width, height) = (field(18), field(22));
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        return None;
    }
    let bytes = width as usize * height as usize * 4;
    if field(10) != 54 || field(2) as usize != 54 + bytes {
        return None;
    }
    let mut pixels = vec![0; bytes];
    input.read_exact(&mut pixels).ok()?;
    Some((width, height, pixels))
}

pub fn read_pam(r: &mut impl std::io::BufRead) -> Option<(u32, u32, Vec<u8>)> {
    let (mut w, mut h, mut depth) = (0u32, 0u32, 0u32);
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let mut it = line.split_whitespace();
        match (it.next(), it.next()) {
            (Some("WIDTH"), Some(v)) => w = v.parse().ok()?,
            (Some("HEIGHT"), Some(v)) => h = v.parse().ok()?,
            (Some("DEPTH"), Some(v)) => depth = v.parse().ok()?,
            (Some("ENDHDR"), _) => break,
            _ => {}
        }
    }
    if depth != 4 || w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let mut buf = vec![0u8; (w * h * 4) as usize];
    r.read_exact(&mut buf).ok()?;
    for px in buf.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Some((w, h, buf))
}

fn encode_lavfi(args: &[&str]) -> Option<Vec<u8>> {
    let o = ffmpeg_command()
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    (o.status.success() && !o.stdout.is_empty()).then_some(o.stdout)
}

pub fn ivf_payloads(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut o = 32;
    while o + 12 <= data.len() {
        let n = u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
        let Some(f) = data.get(o + 12..o + 12 + n) else { break };
        out.push(f.to_vec());
        o += 12 + n;
    }
    out
}

pub fn synthetic_frames(codec: Codec, source: &str, frames: u32) -> Option<Vec<Vec<u8>>> {
    let n = frames.to_string();
    let n = n.as_str();
    match codec {
        Codec::H264 => {
            let mut buf = encode_lavfi(&[source, "-frames:v", n, "-c:v", "libx264", "-bf", "0", "-pix_fmt", "yuv420p", "-x264-params", "aud=1", "-f", "h264", "-"])?;
            buf.extend_from_slice(&[0, 0, 0, 1, 9, 0xf0]);
            let mut out = Vec::new();
            split_access_units(&mut buf, &mut out);
            Some(out)
        }
        Codec::Vp8 => encode_lavfi(&[source, "-frames:v", n, "-c:v", "libvpx", "-deadline", "realtime", "-f", "ivf", "-"]).map(|d| ivf_payloads(&d)),
        Codec::Av1 => encode_lavfi(&[source, "-frames:v", n, "-c:v", "libaom-av1", "-cpu-used", "8", "-usage", "realtime", "-f", "ivf", "-"])
            .or_else(|| encode_lavfi(&[source, "-frames:v", n, "-c:v", "libsvtav1", "-preset", "12", "-f", "ivf", "-"]))
            .map(|d| ivf_payloads(&d)),
        _ => None,
    }
    .filter(|f| !f.is_empty())
}

pub type FrameSink = std::sync::Arc<dyn Fn(&VideoFrame, Vec<u8>) + Send + Sync>;

static FRAME_SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushStatus {
    Pushed,
    Full,
}

const DECODER_STALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);
const DECODER_PLI_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

#[derive(Default)]
struct DecoderBackpressure {
    stalled_since: Option<(std::time::Instant, u64)>,
    awaiting_keyframe: bool,
    last_pli: Option<std::time::Instant>,
}

impl DecoderBackpressure {
    fn try_push<F>(
        &mut self,
        input: &mpsc::SyncSender<Vec<u8>>,
        codec: Codec,
        pts: &mut u64,
        frame: &[u8],
        keyframe: bool,
        decoded: u64,
        now: std::time::Instant,
        alive: F,
    ) -> Result<PushStatus>
    where
        F: FnOnce() -> bool,
    {
        if self.awaiting_keyframe && !keyframe {
            if !alive() {
                return Err(Error::Encoder("ffmpeg decoder exited".into()));
            }
            if let Some((since, prev)) = self.stalled_since {
                if prev == decoded && now.saturating_duration_since(since) >= DECODER_STALL_TIMEOUT {
                    return Err(Error::Encoder("ffmpeg decoder stalled while awaiting keyframe for 4s".into()));
                }
            } else {
                self.stalled_since = Some((now, decoded));
            }
            return Ok(PushStatus::Full);
        }
        let packet = ivf_frame(codec, frame, *pts)?;
        match input.try_send(packet) {
            Ok(()) => {
                *pts += 1;
                self.stalled_since = None;
                self.awaiting_keyframe = false;
                Ok(PushStatus::Pushed)
            }
            Err(mpsc::TrySendError::Full(_)) => {
                if !alive() {
                    return Err(Error::Encoder("ffmpeg decoder exited".into()));
                }
                let since = match self.stalled_since {
                    Some((t, prev)) if prev == decoded => t,
                    _ => {
                        self.stalled_since = Some((now, decoded));
                        now
                    }
                };
                self.awaiting_keyframe = true;
                if now.saturating_duration_since(since) >= DECODER_STALL_TIMEOUT {
                    return Err(Error::Encoder("ffmpeg decoder stalled: input queue full for 4s".into()));
                }
                Ok(PushStatus::Full)
            }
            Err(mpsc::TrySendError::Disconnected(_)) => Err(Error::Encoder("ffmpeg decoder closed".into())),
        }
    }

    fn take_pli_request(&mut self, now: std::time::Instant) -> bool {
        if self.last_pli.is_some_and(|t| now.saturating_duration_since(t) < DECODER_PLI_INTERVAL) {
            return false;
        }
        self.last_pli = Some(now);
        true
    }
}

pub fn keyframe_stream_config(codec: Codec, frame: &[u8]) -> Option<Vec<u8>> {
    match codec {
        Codec::H264 => h264::split_annex_b(frame)
            .into_iter()
            .find(|nal| h264::nal_type(nal) == h264::NAL_SPS)
            .map(<[u8]>::to_vec),
        Codec::Vp8 => (frame.len() >= 10 && frame[3..6] == [0x9d, 0x01, 0x2a]).then(|| frame[6..10].to_vec()),
        Codec::Av1 => crate::rtp::av1::parse_obus(frame)
            .ok()?
            .into_iter()
            .find(|o| o.obu_type() == crate::rtp::av1::OBU_SEQUENCE_HEADER)
            .map(|o| o.payload.to_vec()),
        _ => None,
    }
}

pub struct FfmpegDecoder {
    child: Child,
    input: mpsc::SyncSender<Vec<u8>>,
    codec: Codec,
    pts: u64,
    hwaccel: bool,
    stream_config: Option<Vec<u8>>,
    pub latest: std::sync::Arc<std::sync::Mutex<Option<VideoFrame>>>,
    decoded: std::sync::Arc<std::sync::atomic::AtomicU64>,
    sink: std::sync::Arc<std::sync::Mutex<Option<FrameSink>>>,
    backpressure: DecoderBackpressure,
}

impl FfmpegDecoder {
    pub fn spawn(codec: Codec, max: (u32, u32)) -> Result<Self> {
        Self::spawn_with(codec, max, decoder_hwaccel(codec).as_deref())
    }

    pub fn spawn_with(codec: Codec, max: (u32, u32), hwaccel: Option<&str>) -> Result<Self> {
        let header = ivf_header(codec, max.0 as u16, max.1 as u16).ok_or_else(|| Error::Unsupported(format!("no {} decoder", codec.name())))?;
        let mut child = ffmpeg_command()
            .args(decode_args(codec, max, hwaccel, decoder_support().dav1d))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Encoder(format!("ffmpeg decoder: {e}")))?;
        spawn_stderr_drain(child.stderr.take(), "ffmpeg decoder");
        let mut stdin = child.stdin.take().ok_or(Error::Encoder("ffmpeg decoder stdin".into()))?;
        let stdout = child.stdout.take().ok_or(Error::Encoder("ffmpeg decoder stdout".into()))?;
        let (input, pending) = mpsc::sync_channel::<Vec<u8>>(64);
        let writer = std::thread::Builder::new().name("phoenix-video-out".into()).spawn(move || {
            if stdin.write_all(&header).is_ok() {
                for packet in pending {
                    if stdin.write_all(&packet).is_err() {
                        break;
                    }
                }
            }
        });
        if let Err(e) = writer {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Io(e));
        }
        let latest: std::sync::Arc<std::sync::Mutex<Option<VideoFrame>>> = Default::default();
        let decoded: std::sync::Arc<std::sync::atomic::AtomicU64> = Default::default();
        let sink: std::sync::Arc<std::sync::Mutex<Option<FrameSink>>> = Default::default();
        let (slot, count, hook) = (latest.clone(), decoded.clone(), sink.clone());
        let reader = std::thread::Builder::new()
            .name("phoenix-video-in".into())
            .spawn(move || {
                let mut r = std::io::BufReader::with_capacity(1 << 20, stdout);
                while let Some((w, h, buf)) = read_video_bitmap(&mut r) {
                    let serial = FRAME_SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let hook = hook.lock().ok().and_then(|h| h.clone());
                    let frame = match hook {
                        Some(hook) => {
                            let frame = VideoFrame { width: w, height: h, pts_us: serial, data: std::sync::Arc::from(buf.as_slice()) };
                            hook(&frame, buf);
                            frame
                        }
                        None => VideoFrame { width: w, height: h, pts_us: serial, data: std::sync::Arc::from(buf) },
                    };
                    if let Ok(mut s) = slot.lock() {
                        let previous = s.replace(frame);
                        drop(s);
                        drop(previous);
                    }
                    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            });
        if let Err(e) = reader {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Io(e));
        }
        Ok(Self {
            child,
            input,
            codec,
            pts: 0,
            hwaccel: hwaccel.is_some(),
            stream_config: None,
            latest,
            decoded,
            sink,
            backpressure: DecoderBackpressure::default(),
        })
    }

    pub fn stream_config(&self) -> Option<&[u8]> {
        self.stream_config.as_deref()
    }

    pub fn set_stream_config(&mut self, cfg: Option<Vec<u8>>) {
        self.stream_config = cfg;
    }

    pub fn codec(&self) -> Codec {
        self.codec
    }

    pub fn set_sink(&self, sink: FrameSink) {
        if let Ok(mut s) = self.sink.lock() {
            *s = Some(sink);
        }
    }

    pub fn hwaccel(&self) -> bool {
        self.hwaccel
    }

    pub fn decoded(&self) -> u64 {
        self.decoded.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn pushed(&self) -> u64 {
        self.pts
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn push(&mut self, frame: &[u8]) -> Result<()> {
        let packet = ivf_frame(self.codec, frame, self.pts)?;
        self.input.send(packet).map_err(|_| Error::Encoder("ffmpeg decoder closed".into()))?;
        self.pts += 1;
        Ok(())
    }

    pub fn try_push(&mut self, frame: &[u8]) -> Result<()> {
        let packet = ivf_frame(self.codec, frame, self.pts)?;
        self.input.try_send(packet).map_err(|e| Error::Encoder(format!("ffmpeg decoder input: {e}")))?;
        self.pts += 1;
        Ok(())
    }

    pub fn try_push_frame(&mut self, frame: &[u8], keyframe: bool) -> Result<PushStatus> {
        let decoded = self.decoded();
        let now = std::time::Instant::now();
        let child = &mut self.child;
        self.backpressure.try_push(&self.input, self.codec, &mut self.pts, frame, keyframe, decoded, now, || matches!(child.try_wait(), Ok(None)))
    }

    pub fn take_pli_request(&mut self) -> bool {
        self.backpressure.take_pli_request(std::time::Instant::now())
    }
}

impl Drop for FfmpegDecoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x264_gets_the_client_min_and_max_bitrates() {
        let screen = VideoEncoderConfig::new(crate::codec::Codec::H264, 1920, 1080, 30, 9_000_000, true);
        assert_eq!((screen.min_bitrate_bps, screen.target_bitrate_bps), (2_500_000, 8_000_000));
        assert_eq!(x264_rate_args(&screen), ["-b:v", "9000k", "-minrate", "2500k", "-maxrate", "9000k", "-bufsize", "18000k"]);
        let cam = VideoEncoderConfig::new(crate::codec::Codec::H264, 1280, 720, 30, 2_500_000, false);
        assert_eq!(cam.min_bitrate_bps, 150_000);
        assert_eq!(x264_rate_args(&cam)[3], "150k");
    }

    #[test]
    fn nvenc_encoder_detection_and_args() {
        let encoders = " V..... libx264              libx264 H.264\n V....D h264_nvenc           NVIDIA NVENC H.264 encoder\n A..... libopus              libopus Opus\n";
        assert!(parse_nvenc_available(encoders));
        assert!(!parse_nvenc_available(" V..... libx264  libx264\n A..... h264_nvenc fake_audio\n"));
        let cfg = VideoEncoderConfig::new(Codec::H264, 1920, 1080, 60, 15_000_000, true);
        let args = nvenc_args(&cfg);
        assert!(args.windows(2).any(|w| w == ["-c:v", "h264_nvenc"]));
        assert!(args.windows(2).any(|w| w == ["-preset", "p3"]));
        assert!(args.windows(2).any(|w| w == ["-tune", "ull"]));
        assert!(args.windows(2).any(|w| w == ["-rc", "cbr"]));
        assert!(!args.iter().any(|a| a == "-ldkfs"));
        assert!(args.windows(2).any(|w| w == ["-b:v", "15000k"]));
        assert!(args.windows(2).any(|w| w == ["-maxrate", "15000k"]));
        assert!(args.windows(2).any(|w| w == ["-bufsize", "15000k"]));
        assert!(args.windows(2).any(|w| w == ["-bsf:v", "dump_extra"]));
        assert!(args.windows(2).any(|w| w == ["-aud", "1"]));
        assert!(args.windows(2).any(|w| w == ["-profile:v", "main"]));
    }

    #[test]
    fn ddagrab_detection_and_args() {
        let filters = " .. hwupload          V->V       Upload\n .. ddagrab           |->V       Grab Windows Desktop images\n";
        assert!(parse_ddagrab_available(filters));
        assert!(!parse_ddagrab_available(" .. scale             V->V       Scale\n"));

        let cfg = VideoEncoderConfig::new(Codec::H264, 2560, 1440, 60, 15_000_000, true);
        let native_nvenc = ddagrab_args(0, &cfg, Some((2560, 1440)), true);
        assert!(native_nvenc.iter().any(|a| a == "ddagrab=output_idx=0:framerate=60:draw_mouse=1"));
        assert!(native_nvenc.windows(2).any(|w| w == ["-vf", "hwdownload,format=bgra,format=nv12"]));
        assert!(!native_nvenc.iter().any(|a| a == "-pix_fmt"));
        assert!(native_nvenc.windows(2).any(|w| w == ["-c:v", "h264_nvenc"]));
        assert!(native_nvenc.windows(2).any(|w| w == ["-preset", "p3"]));
        assert!(native_nvenc.windows(2).any(|w| w == ["-rc", "cbr"]));
        assert!(!native_nvenc.iter().any(|a| a == "-ldkfs"));
        assert!(native_nvenc.windows(2).any(|w| w == ["-bufsize", "15000k"]));
        assert!(native_nvenc.windows(2).any(|w| w == ["-bsf:v", "dump_extra"]));
        assert!(native_nvenc.windows(2).any(|w| w[0] == "-filter_threads"));
        assert!(native_nvenc.windows(2).any(|w| w == ["-profile:v", "main"]));
        assert!(native_nvenc.windows(2).any(|w| w == ["-aud", "1"]));

        let native_x264 = ddagrab_args(1, &cfg, Some((2560, 1440)), false);
        assert!(native_x264.windows(2).any(|w| w == ["-vf", "hwdownload,format=bgra,format=yuv420p"]));
        assert!(native_x264.windows(2).any(|w| w == ["-c:v", "libx264"]));
        assert!(native_x264.windows(2).any(|w| w == ["-preset", "ultrafast"]));
        assert!(native_x264.windows(2).any(|w| w == ["-profile:v", "main"]));

        let scaled_cfg = VideoEncoderConfig::new(Codec::H264, 1920, 1080, 60, 15_000_000, true);
        let scaled = ddagrab_args(0, &scaled_cfg, Some((2560, 1440)), true);
        let vf = scaled.windows(2).find(|w| w[0] == "-vf").map(|w| w[1].as_str()).unwrap();
        assert!(vf.contains("scale=1920:1080"));
        assert!(vf.contains("pad=1920:1080"));
        assert!(vf.contains("format=nv12"));
    }

    #[test]
    fn pending_access_units_all_leave_with_their_capture_time() {
        let mut q = AccessUnitQueue::default();
        for pts in [10, 20, 30, 40] {
            q.submitted(pts);
        }
        for _ in 0..3 {
            q.received(vec![0, 0, 0, 1, 0x41]);
        }
        assert_eq!(q.next(0).map(|e| e.pts_us), Some(10));
        assert_eq!(q.drain().iter().map(|e| e.pts_us).collect::<Vec<_>>(), vec![20, 30]);
        assert!(q.drain().is_empty());
        assert_eq!((x264_threads(1280, 720, 30), x264_threads(1920, 1080, 60), x264_threads(2560, 1440, 60)), (1, 1, 2));
    }

    #[test]
    fn splits_on_access_unit_delimiters() {
        let mut buf = vec![0, 0, 0, 1, 9, 0x10, 0, 0, 0, 1, 0x65, 1, 2, 0, 0, 0, 1, 9, 0x10, 0, 0, 0, 1, 0x41, 3];
        let mut out = Vec::new();
        split_access_units(&mut buf, &mut out);
        assert_eq!(out.len(), 1);
        assert!(h264::is_keyframe(&out[0]));
        assert_eq!(buf[..5], [0, 0, 0, 1, 9]);
    }

    #[test]
    fn decoder_list_and_arguments() {
        let list = " V....D libdav1d             dav1d AV1 decoder\n VFS..D h264                 H.264\n A....D opus  Opus\n VFS..D vp8                  On2 VP8\n V....D av1                  AV1\n";
        let d = parse_decoder_list(list);
        assert_eq!(d.codecs, vec![Codec::Av1, Codec::H264, Codec::Vp8]);
        assert!(d.dav1d);
        assert!(parse_decoder_list(" A....D opus x\n").codecs.is_empty());
        let a = decode_args(Codec::Av1, (1280, 720), Some("auto"), true);
        let pos = |k: &str| a.iter().position(|x| x == k).unwrap();
        assert!(pos("-hwaccel") < pos("-i"));
        assert!(pos("av1") < pos("-i"));
        assert!(!a.iter().any(|x| x == "libdav1d"));
        let software_12 = decode_args_for_cores(Codec::Av1, (2560, 1440), None, true, 12);
        assert!(software_12.windows(2).any(|pair| pair == ["-c:v", "libdav1d"]));
        assert!(software_12.windows(2).any(|pair| pair == ["-threads", "6"]));
        assert!(software_12.windows(2).any(|pair| pair == ["-filter_threads", "4"]));
        assert!(software_12.iter().any(|x| x.contains("min(iw,2560)")));
        let software_6 = decode_args_for_cores(Codec::Av1, (2560, 1440), None, true, 6);
        assert!(software_6.iter().any(|x| x.contains("min(iw,1920)")));
        let software_4 = decode_args_for_cores(Codec::Av1, (2560, 1440), None, true, 4);
        assert!(software_4.iter().any(|x| x.contains("min(iw,1280)")));
        assert!(software_4.windows(2).any(|pair| pair == ["-filter_threads", "2"]));
        assert_eq!(a[pos("-f") + 1], "ivf");
        assert!(a.iter().any(|x| x.contains("min(iw,1280)") && x.contains("force_original_aspect_ratio=decrease")));
        assert!(!decode_args(Codec::Vp8, (640, 360), None, true).iter().any(|x| x == "-hwaccel" || x == "libdav1d"));
    }

    #[test]
    fn ivf_framing() {
        let h = ivf_header(Codec::Vp8, 640, 360).unwrap();
        assert_eq!(&h[0..4], b"DKIF");
        assert_eq!(&h[8..12], b"VP80");
        assert_eq!(u16::from_le_bytes([h[12], h[13]]), 640);
        assert!(ivf_header(Codec::Vp9, 1, 1).is_none());
        let f = ivf_frame(Codec::Vp8, &[1, 2, 3], 7).unwrap();
        assert_eq!(f, [3, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3]);
        let bare_last_obu = [(6 << 3), 9, 9];
        let a = ivf_frame(Codec::Av1, &bare_last_obu, 0).unwrap();
        assert_eq!(&a[12..], &[0x12, 0, (6 << 3) | 2, 2, 9, 9]);
    }

    #[test]
    #[ignore]
    fn av1_decoder_keeps_up_with_a_full_hd_source_at_sixty_fps() {
        use std::time::{Duration, Instant};

        if !available() || !decoder_support().dav1d {
            return;
        }
        let Some(frames) = synthetic_frames(Codec::Av1, "testsrc2=s=1920x1080:r=60", 90) else { return };
        assert_eq!(frames.len(), 90);
        let mut decoder = FfmpegDecoder::spawn_with(Codec::Av1, STREAM_MAX, None).unwrap();
        let start = Instant::now();
        for (index, frame) in frames.iter().enumerate() {
            let due = start + Duration::from_nanos(index as u64 * 1_000_000_000 / 60);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            decoder.try_push(frame).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while decoder.decoded() < 85 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(decoder.decoded() >= 85, "only {} AV1 frames decoded", decoder.decoded());
        let latest = decoder.latest.lock().unwrap().clone().unwrap();
        assert_eq!((latest.width, latest.height), CAMERA_MAX);
    }

    #[test]
    fn pam_frames_become_bgra() {
        let mut data = b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
        data.extend_from_slice(&[10, 20, 30, 255, 40, 50, 60, 255]);
        let mut r = std::io::Cursor::new(data);
        assert_eq!(read_pam(&mut r), Some((2, 1, vec![30, 20, 10, 255, 60, 50, 40, 255])));
        assert_eq!(read_pam(&mut r), None);
    }

    fn decode_through_rtp(codec: Codec, frames: &[Vec<u8>], max: (u32, u32)) -> Option<VideoFrame> {
        use crate::rtp::{Packetizer, RtpHeader};
        use crate::video_rx::{Layer, VideoReceiver};
        let mut rx = VideoReceiver::default();
        rx.set_layers(1, vec![Layer { ssrc: 9, rtx_ssrc: 0, quality: 100 }]);
        let now = std::time::Instant::now();
        let mut seq = 0u16;
        let mut out = Vec::new();
        rx.push(&RtpHeader::new(codec.payload_type(), seq, 0, 9, true), &[0x10, 0, 0, 0, 0x65], now);
        for (i, f) in frames.iter().enumerate() {
            let pl = match codec {
                Codec::H264 => crate::rtp::h264::H264Packetizer::new().packetize(f, 1100),
                Codec::Vp8 => crate::rtp::vp8::Vp8Packetizer::default().packetize(f, 1100),
                _ => crate::rtp::av1::Av1Packetizer.packetize(f, 1100),
            }
            .ok()?;
            let n = pl.len();
            for (k, p) in pl.into_iter().enumerate() {
                seq = seq.wrapping_add(1);
                let h = RtpHeader::new(codec.payload_type(), seq, (i as u32 + 1) * 9000, 9, k + 1 == n);
                out.extend(rx.push(&h, &p, now));
            }
        }
        assert_eq!(out.len(), frames.len());
        assert!(crate::video_rx::is_keyframe(codec, &out[0].data));
        let mut dec = FfmpegDecoder::spawn_with(codec, max, None).ok()?;
        for f in &out {
            assert!(rx.accept(f, crate::video_rx::is_keyframe(codec, &f.data)));
            dec.push(&f.data).ok()?;
        }
        let t = std::time::Instant::now();
        while dec.decoded() < out.len() as u64 && t.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(dec.pushed(), out.len() as u64);
        dec.latest.lock().ok()?.clone()
    }

    #[test]
    fn decodes_generated_h264_vp8_and_av1_after_rtp() {
        if !available() {
            return;
        }
        for codec in [Codec::H264, Codec::Vp8, Codec::Av1] {
            if !decoder_support().codecs.contains(&codec) {
                continue;
            }
            let Some(frames) = synthetic_frames(codec, "color=c=red:s=160x90:r=10", 3) else { continue };
            let f = decode_through_rtp(codec, &frames, CAMERA_MAX).unwrap_or_else(|| panic!("{} did not decode", codec.name()));
            assert_eq!((f.width, f.height), (160, 90), "{}", codec.name());
            let px = &f.data[(45 * 160 + 80) * 4..][..4];
            assert!(px[2] > 200 && px[1] < 60 && px[0] < 60, "{} centre pixel {px:?} is not red in BGRA", codec.name());
        }
    }

    #[test]
    fn portrait_video_keeps_its_ratio() {
        if !available() || !decoder_support().codecs.contains(&Codec::Vp8) {
            return;
        }
        let Some(frames) = synthetic_frames(Codec::Vp8, "color=c=red:s=360x640:r=10", 3) else { return };
        let f = decode_through_rtp(Codec::Vp8, &frames, (320, 180)).expect("vp8 decode");
        assert_eq!(f.height, 180);
        assert!((100..=102).contains(&f.width), "{}x{}", f.width, f.height);
    }

    #[test]
    fn access_units_leave_one_at_a_time_with_their_own_timestamp() {
        let mut q = AccessUnitQueue::default();
        let idr = vec![0, 0, 0, 1, 9, 0x10, 0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x68, 0xce, 0, 0, 0, 1, 0x65, 0x88];
        let p1 = vec![0, 0, 0, 1, 9, 0x30, 0, 0, 0, 1, 0x41, 0x9a];
        let p2 = vec![0, 0, 0, 1, 9, 0x30, 0, 0, 0, 1, 0x41, 0x9b];
        q.submitted(0);
        assert!(q.next(0).is_none());
        q.submitted(33_000);
        q.received(idr.clone());
        q.submitted(66_000);
        q.received(p1.clone());
        q.received(p2.clone());
        let a = q.next(66_000).unwrap();
        assert!(a.keyframe);
        assert_eq!((a.data, a.pts_us), (idr, 0));
        let b = q.next(66_000).unwrap();
        assert!(!b.keyframe);
        assert_eq!((b.data, b.pts_us), (p1, 33_000));
        let c = q.next(99_000).unwrap();
        assert_eq!((c.data, c.pts_us), (p2, 66_000));
        assert!(q.next(99_000).is_none());
    }

    #[test]
    fn decoder_backpressure_drops_until_keyframe_throttles_pli_and_detects_stall() {
        use std::time::{Duration, Instant};

        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(1);
        let mut bp = DecoderBackpressure::default();
        let mut pts = 0u64;
        let t0 = Instant::now();

        // First frame fills the capacity-1 queue.
        assert_eq!(bp.try_push(&tx, Codec::Vp8, &mut pts, &[1, 2, 3], true, 0, t0, || true).unwrap(), PushStatus::Pushed);
        assert_eq!(pts, 1);

        // Second frame hits Full (not Err) and marks awaiting_keyframe.
        assert_eq!(bp.try_push(&tx, Codec::Vp8, &mut pts, &[4, 5, 6], false, 0, t0 + Duration::from_millis(100), || true).unwrap(), PushStatus::Full);
        assert_eq!(pts, 1);

        // Even after queue drains, delta frames are skipped until a keyframe arrives.
        let _ = rx.try_recv().unwrap();
        assert_eq!(bp.try_push(&tx, Codec::Vp8, &mut pts, &[7, 8], false, 1, t0 + Duration::from_millis(200), || true).unwrap(), PushStatus::Full);
        assert_eq!(pts, 1);
        assert!(rx.try_recv().is_err());

        // Keyframe resumes pushing and clears awaiting_keyframe.
        assert_eq!(bp.try_push(&tx, Codec::Vp8, &mut pts, &[9, 10], true, 1, t0 + Duration::from_millis(300), || true).unwrap(), PushStatus::Pushed);
        assert_eq!(pts, 2);

        // PLI requests are throttled to at most once per 1s.
        assert!(bp.take_pli_request(t0));
        assert!(!bp.take_pli_request(t0 + Duration::from_millis(500)));
        assert!(!bp.take_pli_request(t0 + Duration::from_millis(999)));
        assert!(bp.take_pli_request(t0 + Duration::from_secs(1)));
        assert!(!bp.take_pli_request(t0 + Duration::from_millis(1500)));

        // Stall detection: queue is currently full (pts=2 packet in rx).
        // Progressing decoded count resets the 4s timer.
        let t_stall = t0 + Duration::from_secs(2);
        assert_eq!(bp.try_push(&tx, Codec::Vp8, &mut pts, &[1], true, 5, t_stall, || true).unwrap(), PushStatus::Full);
        assert_eq!(bp.try_push(&tx, Codec::Vp8, &mut pts, &[1], true, 5, t_stall + Duration::from_secs(3), || true).unwrap(), PushStatus::Full);
        assert_eq!(bp.try_push(&tx, Codec::Vp8, &mut pts, &[1], true, 6, t_stall + Duration::from_secs(4), || true).unwrap(), PushStatus::Full);
        // Unchanged decoded count for 4s triggers stall error.
        let err = bp.try_push(&tx, Codec::Vp8, &mut pts, &[1], true, 6, t_stall + Duration::from_secs(8), || true).unwrap_err();
        assert!(err.to_string().contains("stalled"));

        // Dead process returns exited error instead of Full.
        let err = bp.try_push(&tx, Codec::Vp8, &mut pts, &[1], false, 6, t_stall + Duration::from_secs(9), || false).unwrap_err();
        assert!(err.to_string().contains("exited"));
    }

    #[test]
    fn split_access_units_handles_three_and_four_byte_aud() {
        let mut buf = vec![0, 0, 1, 9, 0xf0, 0, 0, 0, 1, 0x65, 1, 2, 0, 0, 0, 1, 9, 0xf0, 0, 0, 1, 0x41, 3, 0, 0, 1, 9, 0xf0];
        let mut out = Vec::new();
        split_access_units(&mut buf, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], vec![0, 0, 1, 9, 0xf0, 0, 0, 0, 1, 0x65, 1, 2]);
        assert_eq!(out[1], vec![0, 0, 0, 1, 9, 0xf0, 0, 0, 1, 0x41, 3]);
    }

    #[test]
    fn ddagrab_native_nvenc_converts_to_nv12_without_ldkfs() {
        let cfg = VideoEncoderConfig::new(Codec::H264, 1920, 1080, 60, 4_000_000, true);
        let args = ddagrab_args(0, &cfg, Some((1920, 1080)), true);
        assert!(args.iter().any(|a| a.contains("format=nv12")));
        assert!(!args.iter().any(|a| a == "-ldkfs"));
    }

    #[test]
    fn keyframe_stream_config_detects_resolution_changes() {
        if !available() {
            return;
        }
        for codec in [Codec::H264, Codec::Vp8, Codec::Av1] {
            if !decoder_support().codecs.contains(&codec) {
                continue;
            }
            let Some(small) = synthetic_frames(codec, "color=c=blue:s=320x180:r=10", 1) else { continue };
            let Some(small2) = synthetic_frames(codec, "color=c=green:s=320x180:r=10", 1) else { continue };
            let Some(large) = synthetic_frames(codec, "color=c=blue:s=640x360:r=10", 1) else { continue };
            let c1 = keyframe_stream_config(codec, &small[0]).unwrap_or_else(|| panic!("{} small config", codec.name()));
            let c2 = keyframe_stream_config(codec, &small2[0]).unwrap_or_else(|| panic!("{} small2 config", codec.name()));
            let c3 = keyframe_stream_config(codec, &large[0]).unwrap_or_else(|| panic!("{} large config", codec.name()));
            assert_eq!(c1, c2, "{} same resolution should have equal config", codec.name());
            assert_ne!(c1, c3, "{} different resolution should have different config", codec.name());
        }
    }

    #[test]
    #[ignore]
    fn encodes_a_test_pattern() {
        if !available() {
            return;
        }
        let cfg = VideoEncoderConfig::new(Codec::H264, 320, 180, 30, 500_000, false);
        let mut enc = FfmpegH264::spawn(&cfg).unwrap();
        let mut src = super::super::testsrc::TestPattern::new(320, 180, 30);
        let mut got = 0;
        for _ in 0..60 {
            let f = src.frame();
            if enc.encode(&f, false).unwrap().is_some() {
                got += 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(got > 0);
    }
}
