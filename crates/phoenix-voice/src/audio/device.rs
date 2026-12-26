use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc as std_mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig, SupportedStreamConfig};
use tokio::sync::mpsc;

use super::dsp::{NoiseGate, Resampler, convert_channels, level_db, to_i16};
use super::processing::{ChainSettings, InputChain, KrispGate, RenderFeed, RenderTap, SyntheticNoisyVoice, render_channel};
use super::mixer::Mixer;
use super::{AudioControl, lock};
use crate::connection::{AudioIn, AudioOut};
use crate::media::AudioEncoder;
use crate::media::opus::OpusEncoder;
use crate::{Error, FRAME_SAMPLES, Result};

const RATE: u32 = 48_000;
const MAX_OUT_MS: usize = 120;
const OUT_TARGET_MS: usize = 60;
const LOW_LATENCY_MAX_OUT_MS: usize = 80;
const LOW_LATENCY_OUT_TARGET_MS: usize = 30;
const REOPEN_DELAY: Duration = Duration::from_millis(500);

#[cfg(windows)]
fn boost_audio_thread_priority() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn SetThreadPriority(h_thread: *mut std::ffi::c_void, n_priority: i32) -> i32;
    }
    const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

#[cfg(not(windows))]
fn boost_audio_thread_priority() {}

pub fn host() -> cpal::Host {
    #[cfg(target_os = "linux")]
    if let Ok(h) = cpal::host_from_id(cpal::HostId::Alsa) {
        return h;
    }
    cpal::default_host()
}

pub fn input_devices() -> Vec<String> {
    listed_inputs(crate::capture_guard::input_route(), list_input_devices)
}

fn listed_inputs(route: crate::capture_guard::InputRoute, list: impl FnOnce() -> Vec<String>) -> Vec<String> {
    if route == crate::capture_guard::InputRoute::Devices { list() } else { Vec::new() }
}

#[cfg(windows)]
pub(crate) fn ensure_com_mta() {
    // No-op: cpal 0.18 initializes COM as STA (COINIT_APARTMENTTHREADED) on its own;
    // calling CoInitializeEx(COINIT_MULTITHREADED) first causes WASAPI Activate to fail
    // with RPC_E_CHANGED_MODE (os error -2147417850).
}

#[cfg(not(windows))]
pub(crate) fn ensure_com_mta() {}

#[cfg(windows)]
fn run_in_mta<T: Default + Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .name("phoenix-audio-enum".into())
        .spawn(move || {
            ensure_com_mta();
            f()
        })
        .ok()
        .and_then(|h| h.join().ok())
        .unwrap_or_default()
}

fn dedup_preserve_order(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn enum_cpal_devices(input: bool) -> Vec<String> {
    let host = host();
    let mut v: Vec<String> = if input {
        host.input_devices().map(|d| d.filter_map(|d| d.description().ok().map(|d| d.name().to_string())).collect()).unwrap_or_default()
    } else {
        host.output_devices().map(|d| d.filter_map(|d| d.description().ok().map(|d| d.name().to_string())).collect()).unwrap_or_default()
    };
    let default_name = if input { host.default_input_device() } else { host.default_output_device() }
        .and_then(|d| d.description().ok().map(|d| d.name().to_string()));
    if let Some(n) = default_name {
        v.retain(|x| *x != n);
        v.insert(0, n);
    }
    dedup_preserve_order(v)
}

fn strip_windows_enum_prefix(s: &str) -> &str {
    let trimmed = s.trim();
    if let Some((prefix, rest)) = trimmed.split_once("- ")
        && !prefix.is_empty()
        && prefix.bytes().all(|b| b.is_ascii_digit())
    {
        return rest.trim();
    }
    trimmed
}

fn match_device_name(candidate: &str, wanted: &str) -> bool {
    if candidate == wanted {
        return true;
    }
    let c_trim = candidate.trim();
    let w_trim = wanted.trim();
    if c_trim.eq_ignore_ascii_case(w_trim) {
        return true;
    }
    let c_norm = strip_windows_enum_prefix(c_trim);
    let w_norm = strip_windows_enum_prefix(w_trim);
    !c_norm.is_empty() && c_norm.eq_ignore_ascii_case(w_norm)
}

fn list_input_devices() -> Vec<String> {
    if let Some(v) = super::pulse::devices(true).filter(|v| !v.is_empty()) {
        return dedup_preserve_order(v.into_iter().map(|d| d.description).collect());
    }
    #[cfg(windows)]
    {
        run_in_mta(|| enum_cpal_devices(true))
    }
    #[cfg(not(windows))]
    {
        enum_cpal_devices(true)
    }
}

pub fn output_devices() -> Vec<String> {
    if let Some(v) = super::pulse::devices(false).filter(|v| !v.is_empty()) {
        return dedup_preserve_order(v.into_iter().map(|d| d.description).collect());
    }
    #[cfg(windows)]
    {
        run_in_mta(|| enum_cpal_devices(false))
    }
    #[cfg(not(windows))]
    {
        enum_cpal_devices(false)
    }
}

fn find_device(input: bool, name: Option<&str>) -> Option<Device> {
    let host = host();
    if let Some(name) = name {
        let devices: Vec<(String, Device)> = if input { host.input_devices().ok() } else { host.output_devices().ok() }
            .into_iter()
            .flatten()
            .filter_map(|d| Some((d.description().ok()?.name().to_string(), d)))
            .collect();
        if let Some(pos) = devices.iter().position(|(n, _)| n == name) {
            return Some(devices.into_iter().nth(pos)?.1);
        }
        if let Some(pos) = devices.iter().position(|(n, _)| match_device_name(n, name)) {
            let (matched, dev) = devices.into_iter().nth(pos)?;
            tracing::info!(requested = name, matched = %matched, "matched audio device by normalized name");
            return Some(dev);
        }
        if let Some(node) = super::pulse::node_for(input, name) {
            super::pulse::route_own_streams(input, node);
            return if input { host.default_input_device() } else { host.default_output_device() };
        }
        tracing::warn!(device = name, "audio device not found, using default");
    }
    if input { host.default_input_device() } else { host.default_output_device() }
}

fn default_concrete_device(input: bool) -> Option<Device> {
    let host = host();
    let default_name = if input { host.default_input_device() } else { host.default_output_device() }
        .and_then(|d| d.description().ok().map(|d| d.name().to_string()))?;
    let iter = if input { host.input_devices().ok() } else { host.output_devices().ok() }?;
    iter.into_iter().find(|d| d.description().is_ok_and(|d| d.name() == default_name))
}

fn pick_config(dev: &Device, input: bool) -> Option<SupportedStreamConfig> {
    let listed = if input { dev.supported_input_configs().map(|r| r.collect::<Vec<_>>()) } else { dev.supported_output_configs().map(|r| r.collect::<Vec<_>>()) };
    let ranges = listed.unwrap_or_else(|e| {
        tracing::warn!(input, error = %e, "audio device formats unavailable");
        Vec::new()
    });
    let ok_fmt = |f: SampleFormat| matches!(f, SampleFormat::F32 | SampleFormat::I16);
    let mut best = None;
    for r in &ranges {
        if ok_fmt(r.sample_format()) && r.min_sample_rate() <= RATE && r.max_sample_rate() >= RATE && r.channels() <= 2 {
            let pref = (r.sample_format() == SampleFormat::F32) as u8 * 2 + (r.channels() == if input { 1 } else { 2 }) as u8;
            if best.as_ref().is_none_or(|(p, _)| pref > *p) {
                best = Some((pref, (*r).with_sample_rate(RATE)));
            }
        }
    }
    if let Some((_, c)) = best {
        return Some(c);
    }
    let d = if input { dev.default_input_config().ok() } else { dev.default_output_config().ok() };
    if let Some(d) = d.filter(|d| ok_fmt(d.sample_format())) {
        return Some(d);
    }
    let want = if input { 1 } else { 2 };
    let mut any: Option<(u8, SupportedStreamConfig)> = None;
    for r in ranges.iter().filter(|r| ok_fmt(r.sample_format())) {
        let pref = (r.sample_format() == SampleFormat::F32) as u8 * 2 + (r.channels() == want) as u8;
        if any.as_ref().is_none_or(|(p, _)| pref > *p) {
            any = Some((pref, (*r).with_sample_rate(RATE.clamp(r.min_sample_rate(), r.max_sample_rate()))));
        }
    }
    if any.is_none() {
        let seen: Vec<String> = ranges.iter().map(|r| format!("{:?} {}ch {}-{}", r.sample_format(), r.channels(), r.min_sample_rate(), r.max_sample_rate())).collect();
        tracing::warn!(input, ranges = ?seen, "no usable audio format on this device");
    }
    any.map(|(_, c)| c)
}

#[derive(Clone)]
pub struct PlaybackSink {
    mixer: Arc<Mutex<Mixer>>,
}

impl PlaybackSink {
    pub fn push(&self, a: AudioIn) {
        lock(&self.mixer).push(a);
    }
    pub fn remove_user(&self, user: u64) {
        lock(&self.mixer).remove_user(user);
    }
    pub fn stats(&self) -> Vec<(u64, super::mixer::TrackStats)> {
        lock(&self.mixer).stats()
    }
    pub fn output_level_db(&self) -> f32 {
        lock(&self.mixer).output_level_db()
    }
}

pub struct AudioEngine {
    stop: Arc<AtomicBool>,
    io_stop: Option<std_mpsc::Sender<()>>,
    threads: Vec<JoinHandle<()>>,
    sink: PlaybackSink,
}

impl AudioEngine {
    pub fn start(
        control: Arc<AudioControl>,
        input: Option<String>,
        output: Option<String>,
        out_tx: mpsc::UnboundedSender<AudioOut>,
    ) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        let out_queue: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
        let (cap_tx, cap_rx) = std_mpsc::channel::<Vec<f32>>();
        let (io_stop_tx, io_stop_rx) = std_mpsc::channel::<()>();
        let (ready_tx, ready_rx) = std_mpsc::channel::<(Option<(u32, usize)>, Option<(u32, usize)>)>();
        let (tap, feed) = render_channel();
        let bypass = input.as_deref() == Some(SYNTHETIC_INPUT);

        let mut threads = Vec::new();
        let oq = out_queue.clone();
        let output_name = output.clone();
        threads.push(
            std::thread::Builder::new()
                .name("phoenix-audio-io".into())
                .spawn(move || {
                    ensure_com_mta();
                    let synthetic = matches!(input.as_deref(), Some(SYNTHETIC_INPUT | SYNTHETIC_VOICE_INPUT));
                    let tone_stop = Arc::new(AtomicBool::new(false));
                    let (istream, ifmt) = if synthetic {
                        let ts = tone_stop.clone();
                        let voice = input.as_deref() == Some(SYNTHETIC_VOICE_INPUT);
                        let _ = std::thread::Builder::new().name("phoenix-audio-tone".into()).spawn(move || synthetic_source(cap_tx, ts, voice));
                        (None, Some((RATE, 1)))
                    } else {
                        open_input(input.as_deref(), cap_tx).unzip()
                    };
                    let (ostream, ofmt) = open_output(output.as_deref(), oq).unzip();
                    let _ = ready_tx.send((ifmt, ofmt));
                    let _keep = (istream, ostream);
                    let _ = io_stop_rx.recv();
                    tone_stop.store(true, Ordering::Relaxed);
                })
                .map_err(Error::Io)?,
        );
        let (ifmt, ofmt) = ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| Error::Timeout("audio devices"))?;
        if std::env::var_os("PHOENIX_SOUND_LOG").is_some() {
            eprintln!("voice-audio: engine input={ifmt:?} output={ofmt:?} output_device={output_name:?}");
        }

        if let Some((rate, _)) = ifmt {
            let control = control.clone();
            let stop = stop.clone();
            threads.push(
                std::thread::Builder::new()
                    .name("phoenix-audio-enc".into())
                    .spawn(move || encode_loop(control, stop, cap_rx, rate, out_tx, Processor::new(Some(feed), bypass)))
                    .map_err(Error::Io)?,
            );
        } else {
            tracing::warn!("no microphone: voice will be receive-only");
            control.set_input_detected(Some(false));
        }
        if let Some((rate, ch)) = ofmt {
            let control = control.clone();
            let stop = stop.clone();
            let mixer = mixer.clone();
            threads.push(
                std::thread::Builder::new()
                    .name("phoenix-audio-mix".into())
                    .spawn(move || mix_loop(control, stop, mixer, out_queue, rate, ch, tap))
                    .map_err(Error::Io)?,
            );
        } else {
            tracing::warn!("no output device: incoming audio is discarded");
        }
        Ok(Self { stop, io_stop: Some(io_stop_tx), threads, sink: PlaybackSink { mixer } })
    }

    pub fn sink(&self) -> PlaybackSink {
        self.sink.clone()
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.io_stop.take();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub const SYNTHETIC_INPUT: &str = "phoenix-synthetic-tone";
pub const SYNTHETIC_VOICE_INPUT: &str = "phoenix-synthetic-noisy-voice";

pub fn synthetic_frame(start: usize, len: usize) -> Vec<f32> {
    (start..start + len).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.03).collect()
}

fn synthetic_source(tx: std_mpsc::Sender<Vec<f32>>, stop: Arc<AtomicBool>, voice: bool) {
    let mut n = 0usize;
    let mut next = Instant::now();
    let mut source = voice.then(SyntheticNoisyVoice::new);
    while !stop.load(Ordering::Relaxed) {
        let frame = match source.as_mut() {
            Some(g) => {
                let mut f = vec![0.0; FRAME_SAMPLES];
                g.fill(&mut f);
                f
            }
            None => synthetic_frame(n, FRAME_SAMPLES),
        };
        if tx.send(frame).is_err() {
            return;
        }
        n += FRAME_SAMPLES;
        next += Duration::from_millis(20);
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        }
    }
}

pub(crate) type InputStream = Box<dyn std::any::Any>;

pub(crate) fn open_input(name: Option<&str>, tx: std_mpsc::Sender<Vec<f32>>) -> Option<(InputStream, (u32, usize))> {
    let route = crate::capture_guard::input_route();
    if route == crate::capture_guard::InputRoute::Denied {
        tracing::info!("capture devices are forbidden in this session, the mic stays closed");
        return None;
    }
    let requested = super::qa_capture::requested();
    if route == crate::capture_guard::InputRoute::QaNodeOnly && requested.as_deref().is_none_or(str::is_empty) {
        tracing::warn!("only the QA capture node is allowed in this session, the mic stays closed");
        return None;
    }
    if let Some(wanted) = requested {
        return match super::qa_capture::open(&wanted, tx) {
            Ok(s) => Some((Box::new(s) as InputStream, (super::qa_capture::RATE, 1))),
            Err(e) => {
                tracing::warn!(node = %wanted, reason = %e, "QA capture node refused, the mic stays closed");
                None
            }
        };
    }
    if route != crate::capture_guard::InputRoute::Devices {
        return None;
    }
    let dev = find_device(true, name)?;
    let dev_name = dev.description().ok().map(|d| d.name().to_string());
    if let Some((s, (rate, ch))) = build_input(&dev, tx.clone()) {
        tracing::info!(requested = ?name, opened = ?dev_name, rate, ch, "opened microphone");
        return Some((s, (rate, ch)));
    }
    if name.is_none()
        && let Some(concrete) = default_concrete_device(true)
    {
        let c_name = concrete.description().ok().map(|d| d.name().to_string());
        if let Some((s, (rate, ch))) = build_input(&concrete, tx.clone()) {
            tracing::info!(requested = ?name, opened = ?c_name, rate, ch, "opened concrete default microphone");
            return Some((s, (rate, ch)));
        }
    }
    std::thread::sleep(REOPEN_DELAY);
    if name.is_some() {
        tracing::info!(requested = ?name, "retrying requested microphone");
        if let Some(retry_dev) = find_device(true, name) {
            let r_name = retry_dev.description().ok().map(|d| d.name().to_string());
            if let Some((s, (rate, ch))) = build_input(&retry_dev, tx.clone()) {
                tracing::info!(requested = ?name, opened = ?r_name, rate, ch, "opened microphone on retry");
                return Some((s, (rate, ch)));
            }
        }
        tracing::warn!(requested = ?name, "requested microphone unavailable after retry, falling back to default");
    } else {
        tracing::info!("retrying the microphone on the default input");
    }
    if let Some(default_dev) = host().default_input_device() {
        let d_name = default_dev.description().ok().map(|d| d.name().to_string());
        if let Some((s, (rate, ch))) = build_input(&default_dev, tx.clone()) {
            tracing::info!(requested = ?name, opened = ?d_name, rate, ch, "opened default microphone");
            return Some((s, (rate, ch)));
        }
    }
    let concrete = default_concrete_device(true)?;
    let c_name = concrete.description().ok().map(|d| d.name().to_string());
    let (s, (rate, ch)) = build_input(&concrete, tx)?;
    tracing::info!(requested = ?name, opened = ?c_name, rate, ch, "opened concrete default microphone");
    Some((s, (rate, ch)))
}

fn build_input(dev: &Device, tx: std_mpsc::Sender<Vec<f32>>) -> Option<(InputStream, (u32, usize))> {
    let sc = pick_config(dev, true)?;
    let fmt = sc.sample_format();
    let cfg: StreamConfig = sc.into();
    let ch = cfg.channels as usize;
    let err = |e| tracing::warn!(error = %e, "audio input stream error");
    let stream = match fmt {
        SampleFormat::F32 => dev.build_input_stream(
            cfg,
            move |d: &[f32], _: &_| {
                let _ = tx.send(convert_channels(d, ch, 1));
            },
            err,
            None,
        ),
        _ => dev.build_input_stream(
            cfg,
            move |d: &[i16], _: &_| {
                let f: Vec<f32> = d.iter().map(|s| *s as f32 / 32768.0).collect();
                let _ = tx.send(convert_channels(&f, ch, 1));
            },
            err,
            None,
        ),
    };
    let stream = stream.map_err(|e| tracing::warn!(error = %e, "open microphone")).ok()?;
    stream.play().map_err(|e| tracing::warn!(error = %e, "start microphone")).ok()?;
    Some((Box::new(stream) as InputStream, (cfg.sample_rate, ch)))
}

pub fn open_loopback(tx: std_mpsc::Sender<Vec<f32>>) -> Option<(Stream, u32)> {
    ensure_com_mta();
    let Some(dev) = host().default_output_device() else {
        tracing::warn!("no default output device for loopback");
        return None;
    };
    let sc = match dev.default_output_config() {
        Ok(sc) => sc,
        Err(e) => {
            tracing::warn!(error = %e, "default output config unavailable for loopback");
            return None;
        }
    };
    let fmt = sc.sample_format();
    let cfg: StreamConfig = sc.into();
    let ch = cfg.channels as usize;
    let err = |e| tracing::warn!(error = %e, "loopback stream error");
    let stream = match fmt {
        SampleFormat::F32 => dev.build_input_stream(
            cfg,
            move |d: &[f32], _: &_| {
                let _ = tx.send(convert_channels(d, ch, 2));
            },
            err,
            None,
        ),
        SampleFormat::I16 => dev.build_input_stream(
            cfg,
            move |d: &[i16], _: &_| {
                let f: Vec<f32> = d.iter().map(|s| *s as f32 / 32768.0).collect();
                let _ = tx.send(convert_channels(&f, ch, 2));
            },
            err,
            None,
        ),
        SampleFormat::I32 => dev.build_input_stream(
            cfg,
            move |d: &[i32], _: &_| {
                let f: Vec<f32> = d.iter().map(|s| *s as f32 / 2_147_483_648.0).collect();
                let _ = tx.send(convert_channels(&f, ch, 2));
            },
            err,
            None,
        ),
        SampleFormat::U16 => dev.build_input_stream(
            cfg,
            move |d: &[u16], _: &_| {
                let f: Vec<f32> = d.iter().map(|s| (*s as f32 - 32768.0) / 32768.0).collect();
                let _ = tx.send(convert_channels(&f, ch, 2));
            },
            err,
            None,
        ),
        other => {
            tracing::warn!(format = ?other, "unsupported loopback sample format");
            return None;
        }
    };
    let stream = stream.map_err(|e| tracing::warn!(error = %e, "open the output loopback")).ok()?;
    stream.play().map_err(|e| tracing::warn!(error = %e, "start the output loopback")).ok()?;
    Some((stream, cfg.sample_rate))
}

fn open_output(name: Option<&str>, q: Arc<Mutex<VecDeque<f32>>>) -> Option<(Stream, (u32, usize))> {
    let dev = find_device(false, name)?;
    if let Some(s) = build_output(&dev, q.clone()) {
        return Some(s);
    }
    if name.is_none()
        && let Some(concrete) = default_concrete_device(false)
        && let Some(s) = build_output(&concrete, q.clone())
    {
        return Some(s);
    }
    std::thread::sleep(REOPEN_DELAY);
    if name.is_some() {
        tracing::info!(requested = ?name, "retrying requested output device");
        if let Some(retry_dev) = find_device(false, name)
            && let Some(s) = build_output(&retry_dev, q.clone())
        {
            return Some(s);
        }
        tracing::warn!(requested = ?name, "requested output device unavailable after retry, falling back to default");
    } else {
        tracing::info!("retrying the speakers on the default output");
    }
    if let Some(default_dev) = host().default_output_device()
        && let Some(s) = build_output(&default_dev, q.clone())
    {
        return Some(s);
    }
    build_output(&default_concrete_device(false)?, q)
}

fn build_output(dev: &Device, q: Arc<Mutex<VecDeque<f32>>>) -> Option<(Stream, (u32, usize))> {
    let sc = pick_config(dev, false)?;
    let fmt = sc.sample_format();
    let cfg: StreamConfig = sc.into();
    let ch = cfg.channels as usize;
    let err = |e| tracing::warn!(error = %e, "audio output stream error");
    let stream = match fmt {
        SampleFormat::F32 => dev.build_output_stream(
            cfg,
            move |d: &mut [f32], _: &_| {
                let mut q = lock(&q);
                for s in d.iter_mut() {
                    *s = q.pop_front().unwrap_or(0.0);
                }
            },
            err,
            None,
        ),
        _ => dev.build_output_stream(
            cfg,
            move |d: &mut [i16], _: &_| {
                let mut q = lock(&q);
                for s in d.iter_mut() {
                    *s = (q.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0) * 32767.0) as i16;
                }
            },
            err,
            None,
        ),
    };
    let stream = stream.map_err(|e| tracing::warn!(error = %e, "open speakers")).ok()?;
    stream.play().map_err(|e| tracing::warn!(error = %e, "start speakers")).ok()?;
    Some((stream, (cfg.sample_rate, ch)))
}

pub struct Processor {
    chain: InputChain,
    gate: NoiseGate,
    krisp_gate: KrispGate,
    bypass: bool,
    ptt_last: Option<Instant>,
}

impl Default for Processor {
    fn default() -> Self {
        Self::new(None, false)
    }
}

impl Processor {
    pub fn new(feed: Option<RenderFeed>, bypass: bool) -> Self {
        Self { chain: InputChain::new(ChainSettings::OFF, feed), gate: NoiseGate::default(), krisp_gate: KrispGate::new(), bypass, ptt_last: None }
    }

    pub fn chain(&self) -> &InputChain {
        &self.chain
    }

    pub fn process(&mut self, control: &AudioControl, frame: &mut [f32]) -> (f32, bool) {
        let g = control.input_gain();
        if g != 1.0 {
            frame.iter_mut().for_each(|s| *s *= g);
        }
        let settings = if self.bypass { ChainSettings::OFF } else { ChainSettings::from_control(control) };
        self.chain.configure(settings);
        let krisp_vad = self.chain.process(frame);
        let db = level_db(frame);
        let gate_db = if settings.agc { self.chain.last_pre_agc_db() } else { db };
        self.gate.automatic = control.gate_automatic();
        self.gate.threshold_db = control.gate_threshold_db();
        let level_open = self.gate.process(gate_db);
        let vad = match krisp_vad {
            Some(p) if control.vad_use_krisp() && control.gate_automatic() => {
                let effective_p = if gate_db < -50.0 { 0.0 } else { p };
                self.krisp_gate.process(effective_p, KrispGate::threshold(settings.agc))
            }
            _ => level_open,
        };
        let open = if control.push_to_talk() {
            let now = Instant::now();
            if control.ptt_pressed() {
                self.ptt_last = Some(now);
                true
            } else {
                self.ptt_last.is_some_and(|t| now.duration_since(t) <= Duration::from_millis(control.ptt_release_ms() as u64))
            }
        } else {
            vad
        };
        let meter_db = if open || !settings.agc { db } else { gate_db };
        (meter_db, open)
    }
}

fn encode_loop(
    control: Arc<AudioControl>,
    stop: Arc<AtomicBool>,
    rx: std_mpsc::Receiver<Vec<f32>>,
    rate: u32,
    out: mpsc::UnboundedSender<AudioOut>,
    mut proc: Processor,
) {
    boost_audio_thread_priority();
    let Ok(mut enc) = OpusEncoder::new(false, 64_000) else {
        tracing::warn!("opus encoder unavailable");
        return;
    };
    if let Err(e) = enc.enable_fec(10) {
        tracing::debug!(error = %e, "opus fec");
    }
    let mut rs = Resampler::new(rate, RATE, 1);
    let mut pending: Vec<f32> = Vec::with_capacity(FRAME_SAMPLES * 4);
    let log = std::env::var_os("PHOENIX_SOUND_LOG").is_some();
    let mut last_log = Instant::now();
    let (mut sent, mut frames, mut in_db_sum) = (0u64, 0u64, 0f64);
    let mut silence = super::silence::SilenceWatch::new();
    while !stop.load(Ordering::Relaxed) {
        let Ok(chunk) = rx.recv_timeout(Duration::from_millis(200)) else { continue };
        rs.process(&chunk, &mut pending);
        while pending.len() >= FRAME_SAMPLES {
            let mut frame: Vec<f32> = pending.drain(..FRAME_SAMPLES).collect();
            let raw_db = level_db(&frame);
            if log {
                in_db_sum += f64::from(raw_db);
            }
            if let Some(detected) = silence.push(raw_db, Instant::now()) {
                control.set_input_detected(Some(detected));
            }
            let (db, open) = proc.process(&control, &mut frame);
            control.set_input_level_db(db);
            let muted = control.muted() || control.deafened() || super::fake_deafen();
            super::set_live_input_level_db(if muted { -100.0 } else { db });
            let send = open && !muted && !control.mic_test_active();
            control.set_transmitting(send);
            frames += 1;
            sent += u64::from(send);
            let msg = if !send {
                AudioOut::End
            } else {
                match enc.encode(&to_i16(&frame)) {
                    Ok(p) => AudioOut::Frame(p),
                    Err(_) => AudioOut::End,
                }
            };
            if out.send(msg).is_err() {
                control.set_transmitting(false);
                super::set_live_input_level_db(-100.0);
                return;
            }
            if log && last_log.elapsed() >= Duration::from_secs(5) {
                last_log = Instant::now();
                let c = proc.chain();
                let st = c.stats();
                eprintln!(
                    "voice-proc: chain={} in_db={:.1} out_db={db:.1} open={sent}/{frames} cpu_avg_us={:.0} cpu_max_us={:.0} load={:.2}% latency_ms={:.1} render_blocks={} erle={:?}",
                    c.settings().label(),
                    in_db_sum / frames.max(1) as f64,
                    st.avg_block_us(),
                    st.max_block.as_secs_f64() * 1e6,
                    st.load_pct(),
                    c.latency_samples() as f64 * 1000.0 / RATE as f64,
                    st.render_blocks,
                    c.echo_return_loss_enhancement(),
                );
                (sent, frames, in_db_sum) = (0, 0, 0.0);
            }
        }
    }
    control.set_transmitting(false);
    super::set_live_input_level_db(-100.0);
}

fn apply_mic_test_gate(frame: &[f32], gate_open: bool, gate_gain: &mut f32, output_gain: f32) -> Vec<f32> {
    const ATTACK_STEP: f32 = 1.0 / 240.0; // ~5 ms fade-in at 48 kHz
    const RELEASE_STEP: f32 = 1.0 / 720.0; // ~15 ms fade-out at 48 kHz
    let mut out = Vec::with_capacity(frame.len());
    for &s in frame {
        if gate_open {
            *gate_gain = (*gate_gain + ATTACK_STEP).min(1.0);
        } else {
            *gate_gain = (*gate_gain - RELEASE_STEP).max(0.0);
        }
        out.push(s * *gate_gain * output_gain);
    }
    out
}

pub struct MicTest {
    stop: Arc<AtomicBool>,
    io_stop: Option<std_mpsc::Sender<()>>,
    threads: Vec<JoinHandle<()>>,
    level: Arc<std::sync::atomic::AtomicU32>,
    open: Arc<AtomicBool>,
    _pause: Option<MicTestPause>,
}

struct MicTestPause(Arc<AudioControl>);

impl MicTestPause {
    fn new(control: Arc<AudioControl>) -> Self {
        control.mic_tests.fetch_add(1, Ordering::Relaxed);
        Self(control)
    }
}

impl Drop for MicTestPause {
    fn drop(&mut self) {
        self.0.mic_tests.fetch_sub(1, Ordering::Relaxed);
    }
}

impl MicTest {
    pub fn start(control: Arc<AudioControl>, input: Option<String>, output: Option<String>, loopback: bool) -> Result<Self> {
        let pause = loopback.then(|| MicTestPause::new(control.clone()));
        let stop = Arc::new(AtomicBool::new(false));
        let out_queue: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
        let (cap_tx, cap_rx) = std_mpsc::channel::<Vec<f32>>();
        let (io_stop_tx, io_stop_rx) = std_mpsc::channel::<()>();
        let (ready_tx, ready_rx) = std_mpsc::channel::<(Option<(u32, usize)>, Option<(u32, usize)>)>();
        let oq = out_queue.clone();
        let mut threads = vec![
            std::thread::Builder::new()
                .name("phoenix-mictest-io".into())
                .spawn(move || {
                    ensure_com_mta();
                    let (istream, ifmt) = open_input(input.as_deref(), cap_tx).unzip();
                    let (ostream, ofmt) = if loopback { open_output(output.as_deref(), oq).unzip() } else { (None, None) };
                    let _ = ready_tx.send((ifmt, ofmt));
                    let _keep = (istream, ostream);
                    let _ = io_stop_rx.recv();
                })
                .map_err(Error::Io)?,
        ];
        let (ifmt, ofmt) = ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| Error::Timeout("audio devices"))?;
        let (irate, ofmt) = match (ifmt, ofmt) {
            (Some((rate, _)), output) if output.is_some() || !loopback => (rate, output),
            (input, _) => {
                drop(io_stop_tx);
                for t in threads {
                    let _ = t.join();
                }
                let missing = if input.is_none() { "no microphone" } else { "no speakers" };
                return Err(Error::Unsupported(missing.into()));
            }
        };
        let level = Arc::new(std::sync::atomic::AtomicU32::new((-100.0f32).to_bits()));
        let open = Arc::new(AtomicBool::new(false));
        let (l2, o2, s2) = (level.clone(), open.clone(), stop.clone());
        threads.push(
            std::thread::Builder::new()
                .name("phoenix-mictest".into())
                .spawn(move || {
                    let mut rs_in = Resampler::new(irate, RATE, 1);
                    let mut rs_out = ofmt.map(|(r, ch)| (Resampler::new(RATE, r, ch), ch, r as usize * ch * MAX_OUT_MS / 1000));
                    let mut proc = Processor::default();
                    let mut pending = Vec::with_capacity(FRAME_SAMPLES * 4);
                    let mut buf = Vec::new();
                    let mut gate_gain = 0.0f32;
                    while !s2.load(Ordering::Relaxed) {
                        let Ok(chunk) = cap_rx.recv_timeout(Duration::from_millis(200)) else { continue };
                        rs_in.process(&chunk, &mut pending);
                        while pending.len() >= FRAME_SAMPLES {
                            let mut frame: Vec<f32> = pending.drain(..FRAME_SAMPLES).collect();
                            let (db, gate_open) = proc.process(&control, &mut frame);
                            l2.store(db.to_bits(), Ordering::Relaxed);
                            o2.store(gate_open, Ordering::Relaxed);
                            if let Some((rs, ch, cap)) = rs_out.as_mut() {
                                let g = control.output_gain();
                                let f = apply_mic_test_gate(&frame, gate_open, &mut gate_gain, g);
                                let f = convert_channels(&f, 1, *ch);
                                buf.clear();
                                rs.process(&f, &mut buf);
                                let mut q = lock(&out_queue);
                                if q.len() + buf.len() <= *cap {
                                    q.extend(buf.iter().copied());
                                }
                            }
                        }
                    }
                })
                .map_err(Error::Io)?,
        );
        Ok(Self { stop, io_stop: Some(io_stop_tx), threads, level, open, _pause: pause })
    }

    pub fn level_db(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn gate_open(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.io_stop.take();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Drop for MicTest {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn mix_loop(
    control: Arc<AudioControl>,
    stop: Arc<AtomicBool>,
    mixer: Arc<Mutex<Mixer>>,
    q: Arc<Mutex<VecDeque<f32>>>,
    rate: u32,
    ch: usize,
    tap: RenderTap,
) {
    boost_audio_thread_priority();
    let mut rs = Resampler::new(RATE, rate, ch);
    let log = std::env::var_os("PHOENIX_SOUND_LOG").is_some();
    let mut last_log = Instant::now();
    let mut underruns = 0u64;
    let mut buf = Vec::with_capacity(FRAME_SAMPLES * 4);
    let effects = super::effects::EngineOutput::attach();
    while !stop.load(Ordering::Relaxed) {
        let (target_ms, max_ms, sleep_ms) = if super::low_latency_mode() {
            (LOW_LATENCY_OUT_TARGET_MS, LOW_LATENCY_MAX_OUT_MS, 2u64)
        } else {
            (OUT_TARGET_MS, MAX_OUT_MS, 5u64)
        };
        let cap = rate as usize * ch * max_ms / 1000;
        let target = rate as usize * ch * target_ms / 1000;
        let queued = lock(&q).len();
        if queued == 0 {
            underruns += 1;
        }
        let mut pending = queued;
        while pending < target && !stop.load(Ordering::Relaxed) {
            let mut mixed = lock(&mixer).mix_frame(&control);
            effects.mix_into(&mut mixed);
            super::set_live_output_level_db(level_db(&mixed));
            let ahead_ms = (pending * 1000 / (rate as usize * ch).max(1)) as u32;
            let frame = convert_channels(&mixed, 2, ch);
            buf.clear();
            rs.process(&frame, &mut buf);
            let played = {
                let mut q = lock(&q);
                let fits = q.len() + buf.len() <= cap;
                if fits {
                    q.extend(buf.iter().copied());
                }
                pending = q.len();
                fits
            };
            if played {
                tap.push(&mixed, 2, ahead_ms);
            }
            if buf.is_empty() {
                break;
            }
        }
        if log && last_log.elapsed() >= Duration::from_secs(1) {
            last_log = Instant::now();
            let mut m = lock(&mixer);
            for (user, s) in m.stats() {
                eprintln!(
                    "voice-recv: user={user} ssrc={} received={} decoded={} fec={} plc={} late={} dropped={} resets={} level_db={:.1} peak_db={:.1}",
                    s.ssrc, s.received, s.decoded, s.recovered, s.concealed, s.late, s.dropped, s.resets, s.level_db, s.peak_db
                );
            }
            eprintln!(
                "voice-recv: mixer out_db={:.1} peak_db={:.1} queue_ms={} underruns={underruns} deafened={} output_gain={:.2}",
                m.output_level_db(),
                m.output_peak_db(),
                pending * 1000 / (rate as usize * ch).max(1),
                control.deafened(),
                control.output_gain()
            );
            m.reset_peaks();
        }
        std::thread::sleep(Duration::from_millis(sleep_ms));
    }
    super::set_live_output_level_db(-100.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_name_matching_handles_case_whitespace_and_windows_prefix() {
        assert!(match_device_name("Headset Microphone (HyperX)", "Headset Microphone (HyperX)"));
        assert!(match_device_name("  headset microphone (hyperx) ", "Headset Microphone (HyperX)"));
        assert!(match_device_name("2- Headset Microphone (HyperX)", "Headset Microphone (HyperX)"));
        assert!(match_device_name("Headset Microphone (HyperX)", "3- headset microphone (hyperx)"));
        assert!(!match_device_name("Microphone (USB2.0 Camera)", "Headset Microphone (HyperX)"));
        assert_eq!(strip_windows_enum_prefix("2- Headset Microphone"), "Headset Microphone");
        assert_eq!(strip_windows_enum_prefix("usb- mic"), "usb- mic");
    }

    #[test]
    fn no_input_listing_unless_devices_are_allowed() {
        use crate::capture_guard::InputRoute;
        for route in [InputRoute::Denied, InputRoute::QaNodeOnly] {
            let v = listed_inputs(route, || panic!("listed input devices under {route:?}"));
            assert!(v.is_empty());
        }
        assert_eq!(listed_inputs(InputRoute::Devices, || vec!["mic".into()]), vec!["mic".to_string()]);
    }

    #[tokio::test]
    async fn mic_test_pauses_call_audio_until_the_last_test_stops() {
        let control = Arc::new(AudioControl::default());
        control.set_gate(Some(-100.0));
        let stop = Arc::new(AtomicBool::new(false));
        let (capture_tx, capture_rx) = std_mpsc::channel();
        let (voice_tx, mut voice_rx) = mpsc::unbounded_channel();
        let (encoder_control, encoder_stop) = (control.clone(), stop.clone());
        let encoder = std::thread::spawn(move || {
            encode_loop(encoder_control, encoder_stop, capture_rx, RATE, voice_tx, Processor::new(None, true));
        });
        let mut next_voice_frame = async || {
            capture_tx.send(synthetic_frame(0, FRAME_SAMPLES)).unwrap();
            tokio::time::timeout(Duration::from_secs(5), voice_rx.recv()).await.expect("voice encoder timed out").unwrap()
        };

        let AudioOut::Frame(opus) = next_voice_frame().await else { panic!("expected an encoded voice frame") };
        let mut mixer = Mixer::default();
        for sequence in 0..4 {
            mixer.push(AudioIn { user_id: 1, ssrc: 1, sequence, timestamp: u32::from(sequence) * FRAME_SAMPLES as u32, opus: opus.clone() });
        }
        assert!(mixer.mix_frame(&control).iter().any(|s| *s != 0.0));

        let test = MicTestPause::new(control.clone());
        let second_test = MicTestPause::new(control.clone());
        assert!(matches!(next_voice_frame().await, AudioOut::End));
        assert!(mixer.mix_frame(&control).iter().all(|s| *s == 0.0));
        drop(test);
        assert!(matches!(next_voice_frame().await, AudioOut::End));
        assert!(mixer.mix_frame(&control).iter().all(|s| *s == 0.0));
        drop(second_test);
        assert!(matches!(next_voice_frame().await, AudioOut::Frame(_)));
        assert!(mixer.mix_frame(&control).iter().any(|s| *s != 0.0));

        stop.store(true, Ordering::Relaxed);
        drop(capture_tx);
        encoder.join().unwrap();
    }

    #[test]
    fn mic_test_gate_silences_closed_frames_and_passes_open_frames() {
        let input = vec![0.5f32; FRAME_SAMPLES];
        let mut gain = 0.0f32;

        let closed = apply_mic_test_gate(&input, false, &mut gain, 1.0);
        assert!(closed.iter().all(|&s| s == 0.0));
        assert_eq!(gain, 0.0);

        let opened = apply_mic_test_gate(&input, true, &mut gain, 1.0);
        assert!(opened[0] > 0.0 && opened[0] < opened[240]);
        assert!((opened[opened.len() - 1] - 0.5).abs() < 1e-6);
        assert_eq!(gain, 1.0);

        let closing = apply_mic_test_gate(&input, false, &mut gain, 1.0);
        assert!(closing[0] < 0.5 && closing[0] > closing[360]);
        assert_eq!(closing[closing.len() - 1], 0.0);
        assert_eq!(gain, 0.0);
    }

    #[test]
    fn processor_krisp_gate_ignores_quiet_noise_even_with_agc() {
        use super::super::processing::SyntheticNoise;
        let control = AudioControl::default();
        let mut proc = Processor::default();
        let mut noise = SyntheticNoise::new(-55.0, 0x4321);
        let mut frame = vec![0.0f32; FRAME_SAMPLES];
        for i in 0..20 {
            noise.fill(&mut frame);
            let (_, open) = proc.process(&control, &mut frame);
            if i >= 5 {
                assert!(!open, "gate opened on quiet noise at frame {i}");
            }
        }
    }
}
