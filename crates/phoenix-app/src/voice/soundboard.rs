use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui::Context;
use parking_lot::Mutex;
use phoenix_voice::audio::effects::{self, Pcm};

use crate::app::PhoenixApp;
use crate::model::{Id, SoundboardSound};
pub use phoenix_backend::types::soundboard::{Effect};

pub use phoenix_voice_session::soundboard::{is_sound_playing, is_user_playing, perceptual, playback_volume, sound_url};
use phoenix_voice_session::soundboard::{generation, mark, start_if_current, stop_playing};

const MAX_SOUNDS: usize = 16;
const MAX_PCM_BYTES: usize = 12 * 1024 * 1024;

fn pcm_bytes(p: &Pcm) -> usize {
    p.samples.len() * std::mem::size_of::<f32>()
}

#[derive(Default)]
struct SoundCache {
    map: HashMap<Id, Arc<Pcm>>,
    order: VecDeque<Id>,
    bytes: usize,
}

impl SoundCache {
    fn touch(&mut self, id: Id) {
        if let Some(pos) = self.order.iter().position(|x| *x == id) {
            self.order.remove(pos);
        }
        self.order.push_back(id);
    }

    fn get(&mut self, id: Id) -> Option<Arc<Pcm>> {
        let p = self.map.get(&id)?.clone();
        self.touch(id);
        Some(p)
    }

    fn insert(&mut self, id: Id, pcm: Arc<Pcm>) {
        let new_bytes = pcm_bytes(&pcm);
        if new_bytes > MAX_PCM_BYTES {
            return;
        }
        if let Some(old) = self.map.remove(&id) {
            self.bytes = self.bytes.saturating_sub(pcm_bytes(&old));
            self.order.retain(|x| *x != id);
        }
        while (self.map.len() >= MAX_SOUNDS || self.bytes.saturating_add(new_bytes) > MAX_PCM_BYTES)
            && let Some(evicted_id) = self.order.pop_front()
        {
            if let Some(old) = self.map.remove(&evicted_id) {
                self.bytes = self.bytes.saturating_sub(pcm_bytes(&old));
            }
        }
        self.bytes = self.bytes.saturating_add(new_bytes);
        self.map.insert(id, pcm);
        self.order.push_back(id);
        if self.map.capacity() > MAX_SOUNDS * 4 {
            self.map.shrink_to_fit();
            self.order.shrink_to_fit();
        }
    }
}

pub fn setting_volume(app: &PhoenixApp) -> f32 {
    phoenix_settings_ui::voice_sounds::soundboard_volume(&app.prefs.synced)
}

fn decoded() -> &'static Mutex<SoundCache> {
    static C: OnceLock<Mutex<SoundCache>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub fn cache_bytes() -> u64 {
    decoded().lock().bytes as u64
}

pub fn cache_put(id: Id, pcm: Arc<Pcm>) {
    decoded().lock().insert(id, pcm);
}

pub fn stop_all() {
    crate::ui::voice_effects::clear();
    stop_playing();
}

pub fn decode(bytes: &[u8]) -> Option<Pcm> {
    if phoenix_voice::audio::ogg_opus::is_ogg(bytes) {
        return phoenix_voice::audio::ogg_opus::decode(bytes);
    }
    crate::sounds::assets::decode(bytes)
}

fn download(id: Id) -> Option<Vec<u8>> {
    if phoenix_api::offline::active() {
        return None;
    }
    phoenix_base::net::get(&sound_url(id), Some(Duration::from_secs(20)))
}

pub fn load(id: Id) -> Option<Arc<Pcm>> {
    if let Some(p) = decoded().lock().get(id) {
        return Some(p);
    }
    let p = Arc::new(decode(&download(id)?)?);
    decoded().lock().insert(id, p.clone());
    Some(p)
}

fn log(what: &str, sound: Id, user: Id, volume: f32) {
    if std::env::var_os("PHOENIX_SOUND_LOG").is_some() {
        eprintln!("phoenix-soundboard: {what} sound={} user={} volume={volume:.3}", sound.0, user.0);
    }
}

pub fn play(app: &PhoenixApp, sound: Id, sound_volume: f32, user: Id, cx: &mut Context<PhoenixApp>) {
    if app.vc.voice_channel.is_none() || crate::voice::prefs::prefs().lock().user(user).soundboard_muted {
        return;
    }
    play_locally(app, sound, sound_volume, user, cx);
}

pub fn preview(app: &PhoenixApp, sound: &SoundboardSound, cx: &mut Context<PhoenixApp>) {
    play_locally(app, sound.id, sound.volume, app.me.id, cx);
}

fn play_locally(app: &PhoenixApp, sound: Id, sound_volume: f32, user: Id, cx: &mut Context<PhoenixApp>) {
    if app.vc.deafened {
        return;
    }
    let volume = playback_volume(sound_volume, setting_volume(app), crate::voice::prefs::prefs().lock().output_volume);
    let generation = generation();
    log("load", sound, user, volume);
    cx.spawn(async move |this, cx| {
        let Some(pcm) = cx.background_executor().spawn(async move { load(sound) }).await else {
            log("failed", sound, user, volume);
            return;
        };
        let dur = pcm.duration();
        if !start_if_current(generation, || effects::play(pcm, volume, false)) {
            return;
        }
        mark(user, sound, 1);
        log("start", sound, user, volume);
        let _ = this.update(cx, |_, cx| cx.notify());
        let (tx, rx) = futures::channel::oneshot::channel::<()>();
        std::thread::spawn(move || {
            std::thread::sleep(dur);
            let _ = tx.send(());
        });
        let _ = rx.await;
        if self::generation() == generation {
            mark(user, sound, -1);
        }
        log("end", sound, user, volume);
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn can_play(app: &PhoenixApp, sound: &SoundboardSound) -> bool {
    let Some(ch) = app.vc.voice_channel else { return false };
    let f = crate::ui::voice_panel::flags(app.me.id);
    if app.vc.deafened || f.server_mute || f.server_deaf || f.suppress {
        return false;
    }
    let voice_guild = app.channels.get(&ch).and_then(|c| c.guild);
    let home = sound.guild.filter(|g| g.0 != 0);
    sound.available && (home.is_none() || home == voice_guild || app.backend.has_premium())
}

pub fn play_own(app: &mut PhoenixApp, sound: SoundboardSound, cx: &mut Context<PhoenixApp>) {
    let Some(ch) = app.vc.voice_channel else { return };
    if !can_play(app, &sound) {
        return;
    }
    let fut = app.backend.send_soundboard_sound(ch, sound.clone());
    std::thread::spawn(move || {
        if let Err(e) = futures::executor::block_on(fut) {
            tracing::warn!("soundboard send failed: {}", e.0);
        }
    });
    let me = app.me.id;
    play(app, sound.id, sound.volume, me, cx);
}

pub fn on_effect(app: &mut PhoenixApp, e: Effect, cx: &mut Context<PhoenixApp>) {
    if Some(e.channel) != app.vc.voice_channel {
        return;
    }
    if std::env::var_os("PHOENIX_SOUND_LOG").is_some() {
        eprintln!("phoenix-soundboard: effect {e:?}");
    }
    crate::ui::voice_effects::start(app, &e, cx);
    if let Some(sound) = e.sound
        && e.user != app.me.id
    {
        play(app, sound, e.sound_volume, e.user, cx);
    }
    cx.notify();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pcm_with_samples(n: usize) -> Arc<Pcm> {
        Arc::new(Pcm {
            rate: 48_000,
            channels: 2,
            samples: vec![0.0; n],
        })
    }

    #[test]
    fn sound_cache_evicts_lru_and_enforces_byte_cap() {
        let mut cache = SoundCache::default();
        // 16 entries max
        for i in 1..=16u64 {
            cache.insert(Id(i), pcm_with_samples(64));
        }
        assert_eq!(cache.map.len(), 16);
        // Touch Id(1) so Id(2) becomes oldest LRU entry.
        assert!(cache.get(Id(1)).is_some());
        cache.insert(Id(17), pcm_with_samples(64));
        assert_eq!(cache.map.len(), 16);
        assert!(cache.map.contains_key(&Id(1)));
        assert!(!cache.map.contains_key(&Id(2)));
        assert!(cache.map.contains_key(&Id(17)));

        // Byte cap (12 MiB = 3_145_728 f32 samples); each 2 MiB = 524_288 samples.
        let mut byte_cache = SoundCache::default();
        for i in 1..=10u64 {
            byte_cache.insert(Id(100 + i), pcm_with_samples(524_288));
        }
        assert!(byte_cache.bytes <= MAX_PCM_BYTES);
        assert_eq!(byte_cache.map.len(), 6);

        // Single clip larger than MAX_PCM_BYTES is skipped without panic or corrupting accounting.
        let before = byte_cache.bytes;
        byte_cache.insert(Id(999), pcm_with_samples(4_000_000));
        assert!(!byte_cache.map.contains_key(&Id(999)));
        assert_eq!(byte_cache.bytes, before);
    }
}
