use std::{
    cell::RefCell,
    sync::atomic::Ordering,
    thread,
};

use futures::channel::mpsc;
use image::{RgbaImage, imageops::FilterType};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject},
        UI::{
            Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW},
            WindowsAndMessaging::{
                AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow,
                DispatchMessageW, GetCursorPos, GetMessageW, HICON, HWND_MESSAGE, ICONINFO, KillTimer, MF_CHECKED, MF_GRAYED, MF_SEPARATOR,
                MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer, TPM_BOTTOMALIGN,
                TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
                WM_APP, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::tray::{
    Cmd, ID_ACK, ID_DEAFEN, ID_MUTE, ID_OPEN, ID_QUIT, ID_UPDATES, ID_VOICE_SETTINGS, Labels, MuteLabel, RUNNING, TrayState, deafen_item, mute_item,
};

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const TIMER_ID: usize = 1;
const TIMER_INTERVAL_MS: u32 = 150;
const TRAY_ICON_ID: u32 = 1;
const ICON_SIZE: u32 = 32;

struct TrayCtx {
    hwnd: HWND,
    tx: mpsc::UnboundedSender<Cmd>,
    state_rx: mpsc::UnboundedReceiver<TrayState>,
    labels: Labels,
    base_icon: Option<RgbaImage>,
    state: TrayState,
    current_icon: Option<HICON>,
    added: bool,
}

thread_local! {
    static CTX: RefCell<Option<TrayCtx>> = const { RefCell::new(None) };
}

pub(crate) fn spawn_worker(
    tx: mpsc::UnboundedSender<Cmd>,
    state_rx: mpsc::UnboundedReceiver<TrayState>,
    labels: Labels,
) -> std::io::Result<thread::JoinHandle<()>> {
    thread::Builder::new().name("phoenix-tray".into()).spawn(move || {
        run(tx, state_rx, labels);
        RUNNING.store(false, Ordering::Relaxed);
    })
}

fn run(tx: mpsc::UnboundedSender<Cmd>, state_rx: mpsc::UnboundedReceiver<TrayState>, labels: Labels) {
    let class_name = w!("DiscordPhoenixTrayWindow");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        lpszClassName: class_name,
        ..Default::default()
    };
    // SAFETY: registering a valid static window class with a valid wndproc on this thread.
    if unsafe { RegisterClassW(&wc) } == 0 {
        tracing::warn!("tray window class registration failed");
        return;
    }

    // SAFETY: creates a hidden message-only window owned by this thread.
    let hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class_name,
            w!("Aether Tray"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
    } {
        Ok(h) => h,
        Err(e) => {
            tracing::warn!(error = %e, "tray window creation failed");
            return;
        }
    };

    let base_icon = decode_base_icon();
    let initial_state = TrayState::default();
    let initial_icon = build_icon(base_icon.as_ref(), &initial_state);

    let nid = make_nid(hwnd, initial_icon, &initial_state);
    // SAFETY: nid is properly initialized with cbSize set and valid hwnd/hIcon for this call.
    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
    if !added {
        tracing::warn!("Shell_NotifyIconW(NIM_ADD) failed");
        if let Some(icon) = initial_icon {
            // SAFETY: icon was created by build_icon and is not owned by the shell.
            let _ = unsafe { DestroyIcon(icon) };
        }
        // SAFETY: hwnd is owned by this thread and valid.
        let _ = unsafe { DestroyWindow(hwnd) };
        return;
    }

    RUNNING.store(true, Ordering::Relaxed);

    CTX.with(|cell| {
        *cell.borrow_mut() = Some(TrayCtx {
            hwnd,
            tx,
            state_rx,
            labels,
            base_icon,
            state: initial_state,
            current_icon: initial_icon,
            added: true,
        });
    });

    // SAFETY: sets a periodic timer on this thread's message-only window.
    let _ = unsafe { SetTimer(Some(hwnd), TIMER_ID, TIMER_INTERVAL_MS, None) };

    let mut msg = MSG::default();
    // SAFETY: standard Win32 message loop for this thread.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    cleanup();
}

fn cleanup() {
    CTX.with(|cell| {
        if let Some(mut ctx) = cell.borrow_mut().take() {
            // SAFETY: removes the tray icon and releases GDI/window resources owned by this thread.
            unsafe {
                let _ = KillTimer(Some(ctx.hwnd), TIMER_ID);
                if ctx.added {
                    let nid = NOTIFYICONDATAW {
                        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                        hWnd: ctx.hwnd,
                        uID: TRAY_ICON_ID,
                        ..Default::default()
                    };
                    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                }
                if let Some(icon) = ctx.current_icon.take() {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    });
}

fn make_nid(hwnd: HWND, icon: Option<HICON>, state: &TrayState) -> NOTIFYICONDATAW {
    let mut tip = [0u16; 128];
    let text = tooltip(state);
    for (dst, ch) in tip.iter_mut().take(127).zip(text.encode_utf16()) {
        *dst = ch;
    }
    let mut flags = NIF_MESSAGE | NIF_TIP;
    let h_icon = match icon {
        Some(h) => {
            flags |= NIF_ICON;
            h
        }
        None => HICON::default(),
    };
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: flags,
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: h_icon,
        szTip: tip,
        ..Default::default()
    }
}

fn tooltip(state: &TrayState) -> String {
    if state.count > 0 {
        format!("Aether ({})", state.count)
    } else {
        "Aether".to_string()
    }
}

fn decode_base_icon() -> Option<RgbaImage> {
    let img = image::load_from_memory_with_format(crate::WINDOW_ICON_PNG, image::ImageFormat::Png).ok()?;
    Some(image::imageops::resize(&img.to_rgba8(), ICON_SIZE, ICON_SIZE, FilterType::Lanczos3))
}

fn badge_color(state: &TrayState) -> Option<[u8; 4]> {
    if state.connected {
        if state.muted || state.deafened || state.server_mute || state.suppress || state.server_deaf {
            Some([0xDA, 0x37, 0x3C, 0xFF])
        } else {
            Some([0x23, 0xA5, 0x5A, 0xFF])
        }
    } else if state.unread || state.count > 0 {
        Some([0xF2, 0x3F, 0x42, 0xFF])
    } else {
        None
    }
}

fn build_icon(base: Option<&RgbaImage>, state: &TrayState) -> Option<HICON> {
    let mut img = base.cloned().unwrap_or_else(|| RgbaImage::new(ICON_SIZE, ICON_SIZE));
    if let Some(fill) = badge_color(state) {
        let (cx, cy, r) = (24.0f32, 24.0f32, 7.0f32);
        let border = [0x1E, 0x1F, 0x22, 0xFF];
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= r - 1.0 {
                    img.put_pixel(x, y, image::Rgba(fill));
                } else if dist <= r + 0.5 {
                    img.put_pixel(x, y, image::Rgba(border));
                }
            }
        }
    }

    let size = ICON_SIZE as i32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: bmi describes a 32x32 top-down 32bpp DIB; bits receives the pixel buffer pointer.
    let color_bmp = unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    if bits.is_null() {
        // SAFETY: color_bmp is a valid HBITMAP owned by this function.
        let _ = unsafe { DeleteObject(color_bmp.into()) };
        return None;
    }

    // SAFETY: CreateDIBSection allocated 32 * 32 * 4 bytes at bits.
    let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), (ICON_SIZE * ICON_SIZE * 4) as usize) };
    for (i, p) in img.pixels().enumerate() {
        let o = i * 4;
        dst[o] = p[2];     // B
        dst[o + 1] = p[1]; // G
        dst[o + 2] = p[0]; // R
        dst[o + 3] = p[3]; // A
    }

    // SAFETY: creates a blank 1bpp mask bitmap for the 32x32 ARGB icon.
    let mask_bmp = unsafe { CreateBitmap(size, size, 1, 1, None) };
    let ii = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    // SAFETY: both bitmaps are valid for the duration of CreateIconIndirect, which copies them.
    let icon = unsafe { CreateIconIndirect(&ii) }.ok();
    // SAFETY: temporary bitmaps are no longer needed after CreateIconIndirect returns.
    unsafe {
        let _ = DeleteObject(mask_bmp.into());
        let _ = DeleteObject(color_bmp.into());
    }
    icon
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn append_text(menu: windows::Win32::UI::WindowsAndMessaging::HMENU, flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS, id: usize, text: &str) {
    let w = wide_z(text);
    // SAFETY: w is null-terminated and lives for the duration of AppendMenuW.
    let _ = unsafe { AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr())) };
}

fn show_menu(hwnd: HWND, state: TrayState, labels: &MenuLabels, tx: &mpsc::UnboundedSender<Cmd>) {
    // SAFETY: builds and displays a native Win32 popup menu anchored at the cursor position.
    let menu = match unsafe { CreatePopupMenu() } {
        Ok(m) => m,
        Err(_) => return,
    };

    append_text(menu, MF_STRING, ID_OPEN as usize, &labels.open);

    if state.connected {
        let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };

        let (m_label, m_enabled) = mute_item(&state);
        let m_text = match m_label {
            MuteLabel::Suppressed => &labels.suppressed,
            MuteLabel::ServerMuted => &labels.server_muted,
            MuteLabel::ServerDeafened => &labels.server_deafened,
            MuteLabel::Mute => &labels.mute,
            MuteLabel::Deafen => &labels.deafen,
        };
        let mut m_flags = MF_STRING;
        if state.muted || state.server_mute || state.suppress {
            m_flags |= MF_CHECKED;
        } else {
            m_flags |= MF_UNCHECKED;
        }
        if !m_enabled {
            m_flags |= MF_GRAYED;
        }
        append_text(menu, m_flags, ID_MUTE as usize, m_text);

        let (d_label, d_enabled) = deafen_item(&state);
        let d_text = if d_label == MuteLabel::ServerDeafened {
            &labels.server_deafened
        } else {
            &labels.deafen
        };
        let mut d_flags = MF_STRING;
        if state.deafened || state.server_deaf {
            d_flags |= MF_CHECKED;
        } else {
            d_flags |= MF_UNCHECKED;
        }
        if !d_enabled {
            d_flags |= MF_GRAYED;
        }
        append_text(menu, d_flags, ID_DEAFEN as usize, d_text);

        append_text(menu, MF_STRING, ID_VOICE_SETTINGS as usize, &labels.voice_settings);
    }

    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
    append_text(menu, MF_STRING, ID_UPDATES as usize, &labels.check_updates);
    append_text(menu, MF_STRING, ID_ACK as usize, &labels.acknowledgements);
    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
    append_text(menu, MF_STRING, ID_QUIT as usize, &labels.quit);

    let mut pt = POINT::default();
    // SAFETY: valid POINT out-pointer.
    let _ = unsafe { GetCursorPos(&mut pt) };
    // SAFETY: required by Win32 so the popup menu dismisses properly when clicking outside.
    let _ = unsafe { SetForegroundWindow(hwnd) };
    let cmd_id = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_NONOTIFY,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        )
    }
    .0;
    let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
    let _ = unsafe { DestroyMenu(menu) };

    let cmd = match cmd_id {
        ID_OPEN => Cmd::Open,
        ID_MUTE => Cmd::ToggleMute,
        ID_DEAFEN => Cmd::ToggleDeafen,
        ID_VOICE_SETTINGS => Cmd::VoiceSettings,
        ID_UPDATES => Cmd::CheckUpdates,
        ID_ACK => Cmd::Acknowledgements,
        ID_QUIT => Cmd::Quit,
        _ => return,
    };
    let _ = tx.unbounded_send(cmd);
}

struct MenuLabels {
    open: String,
    mute: String,
    deafen: String,
    suppressed: String,
    server_muted: String,
    server_deafened: String,
    voice_settings: String,
    check_updates: String,
    acknowledgements: String,
    quit: String,
}

impl MenuLabels {
    fn from_labels(l: &Labels) -> Self {
        Self {
            open: l.open.clone(),
            mute: l.mute.clone(),
            deafen: l.deafen.clone(),
            suppressed: l.suppressed.clone(),
            server_muted: l.server_muted.clone(),
            server_deafened: l.server_deafened.clone(),
            voice_settings: l.voice_settings.clone(),
            check_updates: l.check_updates.clone(),
            acknowledgements: l.acknowledgements.clone(),
            quit: l.quit.clone(),
        }
    }
}

fn poll_state(ctx: &mut TrayCtx) -> bool {
    let mut latest = None;
    let mut closed = false;
    loop {
        match ctx.state_rx.try_recv() {
            Ok(st) => latest = Some(st),
            Err(e) if e.is_closed() => {
                closed = true;
                break;
            }
            Err(_) => break,
        }
    }
    if let Some(st) = latest
        && st != ctx.state
    {
        ctx.state = st;
        let new_icon = build_icon(ctx.base_icon.as_ref(), &ctx.state);
        let nid = make_nid(ctx.hwnd, new_icon, &ctx.state);
        // SAFETY: nid is valid and initialized with cbSize set.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool() {
            if let Some(icon) = new_icon
                && let Some(old) = ctx.current_icon.replace(icon)
            {
                // SAFETY: old icon is no longer referenced by the shell.
                let _ = unsafe { DestroyIcon(old) };
            }
        } else if let Some(icon) = new_icon {
            // SAFETY: update failed, so free the newly created icon immediately.
            let _ = unsafe { DestroyIcon(icon) };
        }
    }
    closed
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY_CALLBACK => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    CTX.with(|cell| {
                        if let Some(ctx) = cell.borrow().as_ref() {
                            let _ = ctx.tx.unbounded_send(Cmd::Open);
                        }
                    });
                }
                WM_RBUTTONUP => {
                    let snapshot = CTX.with(|cell| {
                        cell.borrow().as_ref().map(|ctx| {
                            (ctx.hwnd, ctx.state, MenuLabels::from_labels(&ctx.labels), ctx.tx.clone())
                        })
                    });
                    if let Some((h, state, labels, tx)) = snapshot {
                        show_menu(h, state, &labels, &tx);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_ID => {
            let closed = CTX.with(|cell| {
                if let Some(ctx) = cell.borrow_mut().as_mut() {
                    poll_state(ctx)
                } else {
                    false
                }
            });
            if closed {
                // SAFETY: channel closed, tear down this window and exit message loop.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: posts WM_QUIT to exit this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
