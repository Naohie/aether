use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use futures::AsyncReadExt;
use gpui::{
    App, SharedString,
    http_client::{AsyncBody, Request},
};
use phoenix_model::Id;

const MAX_LOG_ENTRIES: usize = 500;
const MAX_EDIT_VERSIONS: usize = 5;
const MAX_TRANSLATIONS: usize = 500;
const MAX_HISTORY_USERS: usize = 500;
const MAX_HISTORY_PER_USER: usize = 8;

static MESSAGE_LOGGER: AtomicBool = AtomicBool::new(false);
static DOUBLE_CLICK: AtomicBool = AtomicBool::new(false);
static TRANSLATOR: AtomicBool = AtomicBool::new(false);
static CLEAN_LINKS: AtomicBool = AtomicBool::new(false);
static QUICK_COPY: AtomicBool = AtomicBool::new(false);
static TRANSLATE_LANG: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("ru".to_owned()));

static FAKE_NITRO: AtomicBool = AtomicBool::new(false);
static LONG_MESSAGE_SPLIT: AtomicBool = AtomicBool::new(false);
static LAYOUT_CONVERTER: AtomicBool = AtomicBool::new(false);
static USER_TAGS_ENABLED: AtomicBool = AtomicBool::new(false);
static NAME_HISTORY_ENABLED: AtomicBool = AtomicBool::new(false);
static QUICK_MEDIA_DOWNLOAD: AtomicBool = AtomicBool::new(false);
static ZEN_MODE: AtomicBool = AtomicBool::new(false);

static USER_TAGS: LazyLock<Mutex<HashMap<u64, (String, u32)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Default)]
struct NameHistoryStore {
    loaded: bool,
    order: VecDeque<u64>,
    entries: HashMap<u64, Vec<(String, String)>>,
}

static NAME_HISTORY: LazyLock<Mutex<NameHistoryStore>> = LazyLock::new(|| Mutex::new(NameHistoryStore::default()));
static NAME_HISTORY_SAVE_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct MessageLog {
    deleted: HashSet<Id>,
    deleted_order: VecDeque<Id>,
    edits: HashMap<Id, Vec<SharedString>>,
    edits_order: VecDeque<Id>,
}

static MESSAGE_LOG: LazyLock<Mutex<MessageLog>> = LazyLock::new(|| Mutex::new(MessageLog::default()));

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslationState {
    Loading,
    Ready(String),
    Failed(String),
}

static TRANSLATIONS: LazyLock<Mutex<HashMap<Id, TranslationState>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn sync_flags(
    message_logger: bool,
    double_click: bool,
    translator: bool,
    translate_lang: String,
    clean_links: bool,
    quick_copy: bool,
) {
    MESSAGE_LOGGER.store(message_logger, Relaxed);
    DOUBLE_CLICK.store(double_click, Relaxed);
    TRANSLATOR.store(translator, Relaxed);
    CLEAN_LINKS.store(clean_links, Relaxed);
    QUICK_COPY.store(quick_copy, Relaxed);
    let lang = translate_lang.trim();
    if !lang.is_empty() {
        let mut guard = TRANSLATE_LANG.lock().unwrap_or_else(|e| e.into_inner());
        *guard = lang.to_owned();
    }
}

pub fn message_logger_enabled() -> bool {
    MESSAGE_LOGGER.load(Relaxed)
}

pub fn double_click_enabled() -> bool {
    DOUBLE_CLICK.load(Relaxed)
}

pub fn translator_enabled() -> bool {
    TRANSLATOR.load(Relaxed)
}

pub fn clean_links_enabled() -> bool {
    CLEAN_LINKS.load(Relaxed)
}

pub fn quick_copy_enabled() -> bool {
    QUICK_COPY.load(Relaxed)
}

pub fn sync_aether_flags(
    fake_nitro: bool,
    long_message_split: bool,
    layout_converter: bool,
    user_tags_enabled: bool,
    name_history_enabled: bool,
    quick_media_download: bool,
    zen_mode: bool,
) {
    FAKE_NITRO.store(fake_nitro, Relaxed);
    LONG_MESSAGE_SPLIT.store(long_message_split, Relaxed);
    LAYOUT_CONVERTER.store(layout_converter, Relaxed);
    USER_TAGS_ENABLED.store(user_tags_enabled, Relaxed);
    NAME_HISTORY_ENABLED.store(name_history_enabled, Relaxed);
    QUICK_MEDIA_DOWNLOAD.store(quick_media_download, Relaxed);
    ZEN_MODE.store(zen_mode, Relaxed);
}

pub fn fake_nitro_enabled() -> bool {
    FAKE_NITRO.load(Relaxed)
}

pub fn long_message_split_enabled() -> bool {
    LONG_MESSAGE_SPLIT.load(Relaxed)
}

pub fn layout_converter_enabled() -> bool {
    LAYOUT_CONVERTER.load(Relaxed)
}

pub fn user_tags_enabled() -> bool {
    USER_TAGS_ENABLED.load(Relaxed)
}

pub fn name_history_enabled() -> bool {
    NAME_HISTORY_ENABLED.load(Relaxed)
}

pub fn quick_media_download_enabled() -> bool {
    QUICK_MEDIA_DOWNLOAD.load(Relaxed)
}

pub fn set_zen_mode(on: bool) {
    ZEN_MODE.store(on, Relaxed);
}

pub fn zen_mode() -> bool {
    ZEN_MODE.load(Relaxed)
}

pub fn set_user_tags(map: BTreeMap<String, (String, u32)>) {
    let mut guard = USER_TAGS.lock().unwrap_or_else(|e| e.into_inner());
    guard.clear();
    for (k, (label, rgb)) in map {
        let label = label.trim();
        if label.is_empty() {
            continue;
        }
        if let Ok(uid) = k.trim().parse::<u64>() {
            guard.insert(uid, (label.to_owned(), rgb & 0x00FF_FFFF));
        }
    }
}

pub fn user_tag(id: Id) -> Option<(String, u32)> {
    if !user_tags_enabled() {
        return None;
    }
    USER_TAGS.lock().unwrap_or_else(|e| e.into_inner()).get(&id.0).cloned()
}

pub fn set_user_tag(id: Id, tag: Option<(String, u32)>) {
    let mut guard = USER_TAGS.lock().unwrap_or_else(|e| e.into_inner());
    match tag {
        Some((label, rgb)) if !label.trim().is_empty() => {
            guard.insert(id.0, (label.trim().to_owned(), rgb & 0x00FF_FFFF));
        }
        _ => {
            guard.remove(&id.0);
        }
    }
}

pub fn user_tags_snapshot() -> BTreeMap<String, (String, u32)> {
    let guard = USER_TAGS.lock().unwrap_or_else(|e| e.into_inner());
    guard.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

fn ensure_name_history_loaded(store: &mut NameHistoryStore) {
    if store.loaded {
        return;
    }
    store.loaded = true;
    let Some(path) = phoenix_base::paths::config_file("aether_name_history.json") else {
        return;
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return;
    };
    let Some(obj) = val.as_object() else {
        return;
    };
    for (k, v) in obj {
        if store.entries.len() >= MAX_HISTORY_USERS {
            break;
        }
        let Ok(uid) = k.parse::<u64>() else { continue };
        let Some(arr) = v.as_array() else { continue };
        let mut list = Vec::new();
        for item in arr.iter().take(MAX_HISTORY_PER_USER) {
            let Some(pair) = item.as_array() else { continue };
            let name = pair.first().and_then(|x| x.as_str()).unwrap_or("").trim();
            let av = pair.get(1).and_then(|x| x.as_str()).unwrap_or("").trim();
            if !name.is_empty() {
                list.push((name.to_owned(), av.to_owned()));
            }
        }
        if !list.is_empty() {
            store.order.push_back(uid);
            store.entries.insert(uid, list);
        }
    }
}

fn schedule_name_history_save() {
    if NAME_HISTORY_SAVE_PENDING.swap(true, Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("aether-history-save".into()).spawn(|| {
        std::thread::sleep(Duration::from_secs(2));
        NAME_HISTORY_SAVE_PENDING.store(false, Relaxed);
        let Some(path) = phoenix_base::paths::config_file("aether_name_history.json") else {
            return;
        };
        let snapshot: serde_json::Map<String, serde_json::Value> = {
            let store = NAME_HISTORY.lock().unwrap_or_else(|e| e.into_inner());
            store
                .entries
                .iter()
                .map(|(uid, list)| {
                    let arr = list
                        .iter()
                        .map(|(n, a)| serde_json::json!([n, a]))
                        .collect::<Vec<_>>();
                    (uid.to_string(), serde_json::Value::Array(arr))
                })
                .collect()
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_vec(&serde_json::Value::Object(snapshot)) {
            let _ = std::fs::write(&path, json);
        }
    });
}

pub fn record_user_snapshot(id: Id, name: &str, avatar: Option<&str>) {
    if !name_history_enabled() || id.0 == 0 {
        return;
    }
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let av = avatar.unwrap_or("").trim();
    let changed = {
        let mut store = NAME_HISTORY.lock().unwrap_or_else(|e| e.into_inner());
        ensure_name_history_loaded(&mut store);
        if let Some(list) = store.entries.get(&id.0)
            && list.first().is_some_and(|(n, a)| n == name && a == av)
        {
            false
        } else {
            if !store.entries.contains_key(&id.0) {
                while store.entries.len() >= MAX_HISTORY_USERS {
                    if let Some(oldest) = store.order.pop_front() {
                        store.entries.remove(&oldest);
                    } else {
                        break;
                    }
                }
                store.order.push_back(id.0);
            }
            let list = store.entries.entry(id.0).or_default();
            list.insert(0, (name.to_owned(), av.to_owned()));
            if list.len() > MAX_HISTORY_PER_USER {
                list.truncate(MAX_HISTORY_PER_USER);
            }
            true
        }
    };
    if changed {
        schedule_name_history_save();
    }
}

pub fn user_history(id: Id) -> Vec<(String, String)> {
    if !name_history_enabled() {
        return Vec::new();
    }
    let mut store = NAME_HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    ensure_name_history_loaded(&mut store);
    store.entries.get(&id.0).cloned().unwrap_or_default()
}

pub fn record_edit(id: Id, old_content: SharedString) {
    if old_content.trim().is_empty() {
        return;
    }
    let mut log = MESSAGE_LOG.lock().unwrap_or_else(|e| e.into_inner());
    let is_new = !log.edits.contains_key(&id);
    if is_new {
        while log.edits.len() >= MAX_LOG_ENTRIES {
            if let Some(oldest) = log.edits_order.pop_front() {
                log.edits.remove(&oldest);
            } else {
                break;
            }
        }
        log.edits_order.push_back(id);
    }
    let versions = log.edits.entry(id).or_default();
    if versions.last().is_some_and(|last| last == &old_content) || versions.iter().any(|v| v == &old_content) {
        return;
    }
    if versions.len() >= MAX_EDIT_VERSIONS {
        versions.remove(0);
    }
    versions.push(old_content);
}

pub fn record_delete(id: Id) {
    let mut log = MESSAGE_LOG.lock().unwrap_or_else(|e| e.into_inner());
    if log.deleted.contains(&id) {
        return;
    }
    while log.deleted.len() >= MAX_LOG_ENTRIES {
        if let Some(oldest) = log.deleted_order.pop_front() {
            log.deleted.remove(&oldest);
        } else {
            break;
        }
    }
    log.deleted.insert(id);
    log.deleted_order.push_back(id);
}

pub fn is_deleted(id: Id) -> bool {
    MESSAGE_LOG.lock().unwrap_or_else(|e| e.into_inner()).deleted.contains(&id)
}

pub fn edit_history(id: Id) -> Vec<SharedString> {
    MESSAGE_LOG
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .edits
        .get(&id)
        .cloned()
        .unwrap_or_default()
}

pub fn translation_of(id: Id) -> Option<TranslationState> {
    TRANSLATIONS.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()
}

pub fn dismiss_translation(id: Id) {
    TRANSLATIONS.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

pub fn request_translate(id: Id, text: String, cx: &mut App) {
    if text.trim().is_empty() {
        return;
    }
    let lang = {
        let g = TRANSLATE_LANG.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_empty() { "ru".to_owned() } else { g.clone() }
    };
    {
        let mut map = TRANSLATIONS.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= MAX_TRANSLATIONS && !map.contains_key(&id) {
            map.clear();
        }
        map.insert(id, TranslationState::Loading);
    }
    cx.refresh_windows();

    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
        url_encode(&lang),
        url_encode(&text),
    );
    let http = cx.http_client();
    cx.spawn(async move |cx| {
        let outcome = async {
            let req = Request::builder()
                .uri(url.as_str())
                .header("Accept", "application/json")
                .body(AsyncBody::default())
                .map_err(|e| format!("{}: {e}", phoenix_i18n::tr("Request failed", "Ошибка запроса")))?;
            let resp = http.send(req).await.map_err(|e| format!("{}: {e}", phoenix_i18n::tr("Network error", "Сеть")))?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            let mut body = resp.into_body();
            let mut bytes = Vec::new();
            body.read_to_end(&mut bytes).await.map_err(|e| format!("{}: {e}", phoenix_i18n::tr("Read error", "Чтение")))?;
            parse_translate_response(&bytes)
        }
        .await;

        {
            let mut map = TRANSLATIONS.lock().unwrap_or_else(|e| e.into_inner());
            if map.contains_key(&id) {
                let state = match outcome {
                    Ok(translated) => TranslationState::Ready(translated),
                    Err(err) => TranslationState::Failed(err),
                };
                map.insert(id, state);
            }
        }
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn parse_translate_response(bytes: &[u8]) -> Result<String, String> {
    let val: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| phoenix_i18n::tr("Invalid translator response", "Неверный ответ переводчика").to_owned())?;
    let segments = val
        .get(0)
        .and_then(|v| v.as_array())
        .ok_or_else(|| phoenix_i18n::tr("Empty translator response", "Пустой ответ переводчика").to_owned())?;
    let mut out = String::new();
    for seg in segments {
        if let Some(chunk) = seg.get(0).and_then(|s| s.as_str()) {
            out.push_str(chunk);
        }
    }
    if out.trim().is_empty() {
        return Err(phoenix_i18n::tr("Empty translation", "Пустой перевод").to_owned());
    }
    Ok(out)
}

fn is_tracking_param(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.starts_with("utm_")
        || matches!(
            k.as_str(),
            "si" | "igsh"
                | "igshid"
                | "fbclid"
                | "gclid"
                | "yclid"
                | "mc_cid"
                | "mc_eid"
                | "ref_src"
                | "ref_url"
                | "spm"
                | "feature"
                | "pp"
        )
}

fn strip_trailing_punct(url: &str) -> (&str, &str) {
    let mut end = url.len();
    while end > 0 {
        let slice = &url[..end];
        let Some(ch) = slice.chars().next_back() else { break };
        let strip = match ch {
            '.' | ',' | ';' | ':' | '!' | '?' => true,
            ')' => slice.matches(')').count() > slice.matches('(').count(),
            ']' => slice.matches(']').count() > slice.matches('[').count(),
            '}' => slice.matches('}').count() > slice.matches('{').count(),
            _ => false,
        };
        if strip {
            end -= ch.len_utf8();
        } else {
            break;
        }
    }
    (&url[..end], &url[end..])
}

fn clean_single_url(raw: &str) -> String {
    let (before_frag, frag) = match raw.find('#') {
        Some(idx) => (&raw[..idx], Some(&raw[idx..])),
        None => (raw, None),
    };
    let Some(q_idx) = before_frag.find('?') else {
        return raw.to_owned();
    };
    let base = &before_frag[..q_idx];
    let query = &before_frag[q_idx + 1..];
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            if pair.is_empty() {
                return false;
            }
            let key = pair.split('=').next().unwrap_or("");
            !is_tracking_param(key)
        })
        .collect();

    let mut out = String::with_capacity(raw.len());
    out.push_str(base);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push_str(f);
    }
    out
}

pub fn clean_tracking_urls(text: &str) -> String {
    if !text.contains("http://") && !text.contains("https://") {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let next_http = rest.find("http://");
        let next_https = rest.find("https://");
        let start = match (next_http, next_https) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => {
                out.push_str(rest);
                break;
            }
        };
        out.push_str(&rest[..start]);
        let after_start = &rest[start..];
        let url_end = after_start
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`'))
            .unwrap_or(after_start.len());
        let token = &after_start[..url_end];
        let (url_part, trailing) = strip_trailing_punct(token);
        out.push_str(&clean_single_url(url_part));
        out.push_str(trailing);
        rest = &after_start[url_end..];
    }
    out
}

fn emoji_cdn_url(id: u64, animated: bool) -> String {
    let ext = if animated { "gif" } else { "png" };
    format!("https://cdn.discordapp.com/emojis/{id}.{ext}?size=48&quality=lossless")
}

fn is_emoji_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub fn rewrite_fake_nitro(text: &str, known_emojis: &[(String, u64, bool)]) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    while i < len {
        let rest = &text[i..];

        // Skip fenced code blocks ```...```
        if rest.starts_with("```") {
            let end = rest[3..].find("```").map(|p| i + 3 + p + 3).unwrap_or(len);
            out.push_str(&text[i..end]);
            i = end;
            continue;
        }

        // Skip inline code `...`
        if bytes[i] == b'`' {
            let end = rest[1..].find('`').map(|p| i + 1 + p + 1).unwrap_or(len);
            out.push_str(&text[i..end]);
            i = end;
            continue;
        }

        // Skip http:// and https:// URLs
        if rest.starts_with("http://") || rest.starts_with("https://") {
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`'))
                .map(|p| i + p)
                .unwrap_or(len);
            out.push_str(&text[i..end]);
            i = end;
            continue;
        }

        // Explicit custom emoji <a:name:id> or <:name:id>
        if bytes[i] == b'<'
            && let Some(close_rel) = rest.find('>')
        {
            let inner = &rest[1..close_rel];
            let parsed = if let Some(after) = inner.strip_prefix("a:") {
                after.split_once(':').map(|(n, id)| (true, n, id))
            } else if let Some(after) = inner.strip_prefix(':') {
                after.split_once(':').map(|(n, id)| (false, n, id))
            } else {
                None
            };
            if let Some((animated, name, id_str)) = parsed
                && !name.is_empty()
                && name.bytes().all(is_emoji_name_char)
                && !id_str.is_empty()
                && id_str.bytes().all(|b| b.is_ascii_digit())
                && let Ok(id) = id_str.parse::<u64>()
            {
                out.push_str(&emoji_cdn_url(id, animated));
                i += close_rel + 1;
                continue;
            }
        }

        // Shortcode :name:
        if bytes[i] == b':' && (i == 0 || !is_emoji_name_char(bytes[i - 1])) {
            let mut j = i + 1;
            while j < len && is_emoji_name_char(bytes[j]) {
                j += 1;
            }
            if j > i + 2 && j < len && bytes[j] == b':' {
                let name = &text[i + 1..j];
                let found = known_emojis
                    .iter()
                    .find(|(n, _, _)| n == name)
                    .or_else(|| known_emojis.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(name)));
                if let Some((_, id, animated)) = found {
                    out.push_str(&emoji_cdn_url(*id, *animated));
                    i = j + 1;
                    continue;
                }
            }
        }

        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

pub fn split_long_message(text: &str, max_chars: usize) -> Vec<String> {
    if max_chars == 0 || text.chars().count() <= max_chars {
        return vec![text.to_owned()];
    }

    let mut chunks = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        if rest.chars().count() <= max_chars {
            chunks.push(rest.to_owned());
            break;
        }

        let cut = rest
            .char_indices()
            .nth(max_chars)
            .map(|(idx, _)| idx)
            .unwrap_or(rest.len());
        let window = &rest[..cut];

        let split_at = window
            .rfind('\n')
            .filter(|&p| p > 0)
            .or_else(|| {
                window
                    .char_indices()
                    .rev()
                    .find(|&(_, c)| c.is_whitespace())
                    .map(|(p, _)| p)
                    .filter(|&p| p > 0)
            })
            .unwrap_or(cut);

        let chunk = rest[..split_at].trim_end_matches([' ', '\t']);
        if !chunk.is_empty() {
            chunks.push(chunk.to_owned());
        } else {
            chunks.push(rest[..cut].to_owned());
        }

        let next = if split_at < cut {
            let after = &rest[split_at..];
            if let Some(stripped) = after.strip_prefix('\n') {
                stripped
            } else {
                after.trim_start_matches([' ', '\t'])
            }
        } else {
            &rest[cut..]
        };

        if next.len() == rest.len() {
            // Safety guard against non-progress
            rest = &rest[cut..];
        } else {
            rest = next;
        }
    }

    if chunks.is_empty() {
        chunks.push(String::new());
    }
    chunks
}

fn en_to_ru_char(c: char) -> char {
    match c {
        '`' => 'ё', '~' => 'Ё',
        'q' => 'й', 'Q' => 'Й',
        'w' => 'ц', 'W' => 'Ц',
        'e' => 'у', 'E' => 'У',
        'r' => 'к', 'R' => 'К',
        't' => 'е', 'T' => 'Е',
        'y' => 'н', 'Y' => 'Н',
        'u' => 'г', 'U' => 'Г',
        'i' => 'ш', 'I' => 'Ш',
        'o' => 'щ', 'O' => 'Щ',
        'p' => 'з', 'P' => 'З',
        '[' => 'х', '{' => 'Х',
        ']' => 'ъ', '}' => 'Ъ',
        'a' => 'ф', 'A' => 'Ф',
        's' => 'ы', 'S' => 'Ы',
        'd' => 'в', 'D' => 'В',
        'f' => 'а', 'F' => 'А',
        'g' => 'п', 'G' => 'П',
        'h' => 'р', 'H' => 'Р',
        'j' => 'о', 'J' => 'О',
        'k' => 'л', 'K' => 'Л',
        'l' => 'д', 'L' => 'Д',
        ';' => 'ж', ':' => 'Ж',
        '\'' => 'э', '"' => 'Э',
        'z' => 'я', 'Z' => 'Я',
        'x' => 'ч', 'X' => 'Ч',
        'c' => 'с', 'C' => 'С',
        'v' => 'м', 'V' => 'М',
        'b' => 'и', 'B' => 'И',
        'n' => 'т', 'N' => 'Т',
        'm' => 'ь', 'M' => 'Ь',
        ',' => 'б', '<' => 'Б',
        '.' => 'ю', '>' => 'Ю',
        '/' => '.', '?' => ',',
        _ => c,
    }
}

fn ru_to_en_char(c: char) -> char {
    match c {
        'ё' => '`', 'Ё' => '~',
        'й' => 'q', 'Й' => 'Q',
        'ц' => 'w', 'Ц' => 'W',
        'у' => 'e', 'У' => 'E',
        'к' => 'r', 'К' => 'R',
        'е' => 't', 'Е' => 'T',
        'н' => 'y', 'Н' => 'Y',
        'г' => 'u', 'Г' => 'U',
        'ш' => 'i', 'Ш' => 'I',
        'щ' => 'o', 'Щ' => 'O',
        'з' => 'p', 'З' => 'P',
        'х' => '[', 'Х' => '{',
        'ъ' => ']', 'Ъ' => '}',
        'ф' => 'a', 'Ф' => 'A',
        'ы' => 's', 'Ы' => 'S',
        'в' => 'd', 'В' => 'D',
        'а' => 'f', 'А' => 'F',
        'п' => 'g', 'П' => 'G',
        'р' => 'h', 'Р' => 'H',
        'о' => 'j', 'О' => 'J',
        'л' => 'k', 'Л' => 'K',
        'д' => 'l', 'Д' => 'L',
        'ж' => ';', 'Ж' => ':',
        'э' => '\'', 'Э' => '"',
        'я' => 'z', 'Я' => 'Z',
        'ч' => 'x', 'Ч' => 'X',
        'с' => 'c', 'С' => 'C',
        'м' => 'v', 'М' => 'V',
        'и' => 'b', 'И' => 'B',
        'т' => 'n', 'Т' => 'N',
        'ь' => 'm', 'Ь' => 'M',
        'б' => ',', 'Б' => '<',
        'ю' => '.', 'Ю' => '>',
        _ => c,
    }
}

fn is_cyrillic(c: char) -> bool {
    matches!(c, 'А'..='я' | 'Ё' | 'ё')
}

pub fn convert_ru_en_layout(text: &str) -> String {
    // Split into (is_url, slice) segments so URLs are never mangled
    let mut segments: Vec<(bool, &str)> = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let next_http = rest.find("http://");
        let next_https = rest.find("https://");
        let start = match (next_http, next_https) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => {
                segments.push((false, rest));
                break;
            }
        };
        if start > 0 {
            segments.push((false, &rest[..start]));
        }
        let after = &rest[start..];
        let url_end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`'))
            .unwrap_or(after.len());
        segments.push((true, &after[..url_end]));
        rest = &after[url_end..];
    }

    let mut cyr = 0usize;
    let mut lat = 0usize;
    for &(is_url, seg) in &segments {
        if is_url {
            continue;
        }
        for c in seg.chars() {
            if is_cyrillic(c) {
                cyr += 1;
            } else if c.is_ascii_alphabetic() {
                lat += 1;
            }
        }
    }

    let ru_to_en = cyr > lat;
    let mut out = String::with_capacity(text.len());
    for (is_url, seg) in segments {
        if is_url {
            out.push_str(seg);
        } else if ru_to_en {
            out.extend(seg.chars().map(ru_to_en_char));
        } else {
            out.extend(seg.chars().map(en_to_ru_char));
        }
    }
    out
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "media.bin".to_owned()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn filename_from_url(url: &str) -> String {
    let base = url.split(['?', '#']).next().unwrap_or(url);
    let last = base.rsplit('/').next().unwrap_or("");
    sanitize_filename(last)
}

fn dedup_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(filename);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("media");
    let ext = path.extension().and_then(|s| s.to_str());
    for n in 1..=9999 {
        let next = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        let p = dir.join(next);
        if !p.exists() {
            return p;
        }
    }
    candidate
}

pub fn download_media_to_downloads(url: String, suggested_name: String) {
    if url.trim().is_empty() {
        return;
    }
    let _ = std::thread::Builder::new().name("aether-media-dl".into()).spawn(move || {
        let Some(bytes) = phoenix_base::net::get(&url, Some(Duration::from_secs(30))) else {
            tracing::warn!("aether media download failed: {url}");
            return;
        };
        let dir = phoenix_base::paths::downloads_dir().join("Aether");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let raw_name = if suggested_name.trim().is_empty() {
            filename_from_url(&url)
        } else {
            sanitize_filename(&suggested_name)
        };
        let dest = dedup_path(&dir, &raw_name);
        if let Err(e) = std::fs::write(&dest, bytes) {
            tracing::warn!("aether media save failed ({}): {e}", dest.display());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_tracking_urls_strips_trackers_and_preserves_rest() {
        assert_eq!(
            clean_tracking_urls("check https://youtu.be/abc?si=12345&t=45!"),
            "check https://youtu.be/abc?t=45!"
        );
        assert_eq!(
            clean_tracking_urls("https://example.com/post?utm_source=ig&utm_medium=social#comments"),
            "https://example.com/post#comments"
        );
        assert_eq!(
            clean_tracking_urls("(https://example.com/a?fbclid=xyz&keep=1)."),
            "(https://example.com/a?keep=1)."
        );
        assert_eq!(
            clean_tracking_urls("https://en.wikipedia.org/wiki/Rust_(lang)?gclid=99&lang=en"),
            "https://en.wikipedia.org/wiki/Rust_(lang)?lang=en"
        );
        assert_eq!(
            clean_tracking_urls("plain text with ?utm_source=abc and no scheme"),
            "plain text with ?utm_source=abc and no scheme"
        );
        assert_eq!(
            clean_tracking_urls("two: https://a.com/?igsh=1&x=2 and http://b.com/p?pp=1&ref_src=tw&y=3#end"),
            "two: https://a.com/?x=2 and http://b.com/p?y=3#end"
        );
    }

    #[test]
    fn record_edit_and_delete_dedup_and_cap() {
        let id = Id(999_001);
        record_edit(id, SharedString::from("   "));
        assert!(edit_history(id).is_empty());

        for i in 1..=7 {
            record_edit(id, SharedString::from(format!("v{i}")));
        }
        // Duplicate should be ignored
        record_edit(id, SharedString::from("v7"));
        let hist = edit_history(id);
        assert_eq!(hist.len(), MAX_EDIT_VERSIONS);
        assert_eq!(hist[0].as_ref(), "v3");
        assert_eq!(hist[4].as_ref(), "v7");

        let del_id = Id(999_002);
        assert!(!is_deleted(del_id));
        record_delete(del_id);
        assert!(is_deleted(del_id));
    }

    #[test]
    fn parse_translate_response_joins_segments_and_rejects_bad_json() {
        let raw = r#"[[["Привет, ","Hello, ",null,null,1],["мир!","world!",null,null,1]],null,"en"]"#.as_bytes();
        assert_eq!(parse_translate_response(raw).unwrap(), "Привет, мир!");

        assert!(parse_translate_response(b"not json").is_err());
        assert!(parse_translate_response(b"[[]]").is_err());
    }

    #[test]
    fn rewrite_fake_nitro_rewrites_emojis_and_leaves_plain_text() {
        let emojis = vec![
            ("pepe".to_owned(), 111222333u64, false),
            ("dance".to_owned(), 444555666u64, true),
        ];
        assert_eq!(
            rewrite_fake_nitro("hello :pepe: and :dance:!", &emojis),
            "hello https://cdn.discordapp.com/emojis/111222333.png?size=48&quality=lossless and https://cdn.discordapp.com/emojis/444555666.gif?size=48&quality=lossless!"
        );
        assert_eq!(
            rewrite_fake_nitro("look <a:spin:777> and <:ok:888>", &[]),
            "look https://cdn.discordapp.com/emojis/777.gif?size=48&quality=lossless and https://cdn.discordapp.com/emojis/888.png?size=48&quality=lossless"
        );
        assert_eq!(
            rewrite_fake_nitro("plain text 12:30:00 `:pepe:` https://example.com/:pepe:", &emojis),
            "plain text 12:30:00 `:pepe:` https://example.com/:pepe:"
        );
    }

    #[test]
    fn split_long_message_respects_boundaries_and_utf8() {
        assert_eq!(split_long_message("short", 10), vec!["short"]);
        let parts = split_long_message("alpha beta gamma delta", 11);
        assert_eq!(parts, vec!["alpha beta", "gamma delta"]);

        let lines = split_long_message("first line\nsecond line\nthird", 15);
        assert_eq!(lines, vec!["first line", "second line", "third"]);

        let hard = split_long_message("абвгдеёжзи", 4);
        assert_eq!(hard, vec!["абвг", "деёж", "зи"]);
    }

    #[test]
    fn convert_ru_en_layout_bidirectional_and_skips_urls() {
        assert_eq!(convert_ru_en_layout("ghbdtn"), "привет");
        assert_eq!(convert_ru_en_layout("руддщ"), "hello");
        assert_eq!(
            convert_ru_en_layout("ghbdtn https://example.com/test?a=1"),
            "привет https://example.com/test?a=1"
        );
        assert_eq!(convert_ru_en_layout("Ghbdtn vbh"), "Привет мир");
    }
}
