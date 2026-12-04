//! The clipboard and the foreground window on Windows (#24), for
//! `parsel_core::insertion`. Empty on other OSes.
//!
//! The transcript is offered with delayed rendering: the clipboard only says
//! it has text, and Windows asks our window for it (`WM_RENDERFORMAT`) when an
//! app reads it. That request is the receipt the restore waits for. Windows
//! sends it to the thread that owns the window, so everything here runs on the
//! Inserimento's worker thread, and [`Win32Clipboard::take_reads`] pumps the
//! window's messages (the worker polls every few ms while a restore is
//! pending). Only the first read is seen: once rendered, the data stays on
//! the clipboard.
//!
//! The offer carries the formats that keep it out of the clipboard history
//! (`Win+V`), the cloud clipboard and clipboard managers.

#![cfg(windows)]

use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::Duration;

use parsel_core::insertion::{Clipboard, Foreground, Target};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, GetLastError, GlobalFree, HANDLE, HWND, LPARAM, LRESULT,
    WPARAM,
};
use windows_sys::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
    GetWindowThreadProcessId, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW, RegisterClassW,
    TranslateMessage, WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT, WNDCLASSW,
};

const CF_UNICODETEXT: u32 = 13;

thread_local! {
    /// The offered transcript, UTF-16 with a trailing NUL, until another app
    /// takes the clipboard.
    static OFFER: RefCell<Option<Vec<u16>>> = const { RefCell::new(None) };
    /// `WM_RENDERFORMAT` requests not yet taken.
    static READS: Cell<u32> = const { Cell::new(0) };
}

/// The clipboard copy of [`Clipboard::save`]: each format's bytes.
pub struct Saved(Vec<(u32, Vec<u8>)>);

pub struct Win32Clipboard {
    /// A message-only window that owns the clipboard while we write to it.
    hwnd: HWND,
    /// `ExcludeClipboardContentFromMonitorProcessing`.
    exclude: u32,
    /// `CanIncludeInClipboardHistory`.
    history: u32,
    /// `CanUploadToCloudClipboard`.
    cloud: u32,
}

impl Win32Clipboard {
    pub fn new() -> Self {
        let hwnd = create_window();
        if hwnd.is_null() {
            tracing::error!(
                "clipboard window not created (error {}): the clipboard will not be restored",
                unsafe { GetLastError() }
            );
        }
        Self {
            hwnd,
            exclude: register_format("ExcludeClipboardContentFromMonitorProcessing"),
            history: register_format("CanIncludeInClipboardHistory"),
            cloud: register_format("CanUploadToCloudClipboard"),
        }
    }

    /// Opens the clipboard for our window, retrying while another app has it.
    fn open(&self) -> Result<Open, String> {
        if self.hwnd.is_null() {
            return Err("no clipboard window".into());
        }
        for _ in 0..20 {
            if unsafe { OpenClipboard(self.hwnd) } != 0 {
                return Ok(Open);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(format!("clipboard busy (error {})", unsafe {
            GetLastError()
        }))
    }

    /// Marks the clipboard's contents as not for the history (and, with
    /// `monitors`, not for clipboard managers either). The clipboard is open.
    fn keep_out_of_history(&self, monitors: bool) {
        let mut formats = vec![self.history, self.cloud];
        if monitors {
            formats.push(self.exclude);
        }
        for format in formats {
            if format != 0 {
                set_data(format, &0u32.to_ne_bytes());
            }
        }
    }
}

impl Default for Win32Clipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Win32Clipboard {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe { DestroyWindow(self.hwnd) };
        }
    }
}

impl Clipboard for Win32Clipboard {
    type Saved = Saved;

    fn save(&mut self) -> Result<Saved, String> {
        let _open = self.open()?;
        let mut formats = Vec::new();
        let mut format = 0;
        loop {
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                break;
            }
            if !is_memory_format(format) {
                continue;
            }
            if let Some(bytes) = get_data(format) {
                formats.push((format, bytes));
            }
        }
        Ok(Saved(formats))
    }

    fn offer(&mut self, text: &str) -> Result<(), String> {
        let _open = self.open()?;
        // Before storing the offer: emptying sends WM_DESTROYCLIPBOARD to the
        // previous owner, which may be us.
        if unsafe { EmptyClipboard() } == 0 {
            return Err(format!("clipboard not emptied (error {})", unsafe {
                GetLastError()
            }));
        }
        OFFER.with_borrow_mut(|o| *o = Some(text.encode_utf16().chain([0]).collect()));
        READS.set(0);
        // A null handle: rendered on request.
        unsafe { SetClipboardData(CF_UNICODETEXT, null_mut()) };
        self.keep_out_of_history(true);
        Ok(())
    }

    fn copy(&mut self, text: &str) -> Result<(), String> {
        let _open = self.open()?;
        unsafe { EmptyClipboard() };
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        if set_data(CF_UNICODETEXT, as_bytes(&wide)) {
            Ok(())
        } else {
            Err(format!("text not copied (error {})", unsafe {
                GetLastError()
            }))
        }
    }

    fn take_reads(&mut self) -> u32 {
        pump();
        READS.replace(0)
    }

    fn is_ours(&mut self) -> bool {
        pump();
        let owner = unsafe { GetClipboardOwner() };
        owner == self.hwnd && OFFER.with_borrow(Option::is_some)
    }

    fn restore(&mut self, saved: Saved) -> Result<(), String> {
        let _open = self.open()?;
        unsafe { EmptyClipboard() };
        for (format, bytes) in &saved.0 {
            if !set_data(*format, bytes) {
                tracing::warn!(format, "clipboard format not restored");
            }
        }
        // The user's copy is already in the history: do not add it twice.
        let marked = saved.0.iter().any(|(f, _)| *f == self.history);
        if !marked {
            self.keep_out_of_history(false);
        }
        Ok(())
    }
}

/// Closes the clipboard when dropped.
struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// Whether a clipboard format's handle is global memory, so its bytes can be
/// copied. GDI handles (bitmaps, metafiles, palettes) and private formats are
/// not; Windows synthesizes `CF_DIB` from `CF_BITMAP`, so images survive.
fn is_memory_format(format: u32) -> bool {
    const CF_BITMAP: u32 = 2;
    const CF_METAFILEPICT: u32 = 3;
    const CF_PALETTE: u32 = 9;
    const CF_ENHMETAFILE: u32 = 14;
    const CF_OWNERDISPLAY: u32 = 0x80;
    const CF_DSPBITMAP: u32 = 0x82;
    const CF_DSPMETAFILEPICT: u32 = 0x83;
    const CF_DSPENHMETAFILE: u32 = 0x8E;
    !matches!(
        format,
        CF_BITMAP
            | CF_METAFILEPICT
            | CF_PALETTE
            | CF_ENHMETAFILE
            | CF_OWNERDISPLAY
            | CF_DSPBITMAP
            | CF_DSPMETAFILEPICT
            | CF_DSPENHMETAFILE
            | 0x0200..=0x03FF
    )
}

/// A format's bytes. The clipboard is open.
fn get_data(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        let ptr = GlobalLock(handle) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
        GlobalUnlock(handle);
        Some(bytes)
    }
}

/// Puts `bytes` on the clipboard as `format`. The clipboard is open, or we
/// are answering `WM_RENDERFORMAT`.
fn set_data(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if handle.is_null() {
            return false;
        }
        let ptr = GlobalLock(handle) as *mut u8;
        if ptr.is_null() {
            GlobalFree(handle);
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        GlobalUnlock(handle);
        // On success the clipboard owns the memory.
        if SetClipboardData(format, handle).is_null() {
            GlobalFree(handle);
            return false;
        }
        true
    }
}

fn as_bytes(wide: &[u16]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(wide.as_ptr().cast(), std::mem::size_of_val(wide)) }
}

/// Renders the offer. The clipboard is open (by the reader, or by us).
fn render_offer() {
    OFFER.with_borrow(|offer| {
        if let Some(wide) = offer {
            set_data(CF_UNICODETEXT, as_bytes(wide));
        }
    });
}

fn register_format(name: &str) -> u32 {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
}

fn create_window() -> HWND {
    let class: Vec<u16> = "ParselClipboard".encode_utf16().chain([0]).collect();
    unsafe {
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        // Fails harmlessly if a previous clipboard window registered it.
        RegisterClassW(&wc);
        CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null(),
        )
    }
}

/// Handles this thread's window messages, including the ones other apps send
/// (`WM_RENDERFORMAT`).
fn pump() {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_RENDERFORMAT => {
            if wparam as u32 == CF_UNICODETEXT {
                render_offer();
                READS.set(READS.get() + 1);
            }
            0
        }
        // We are about to lose the clipboard (window destroyed) with the
        // offer unrendered.
        WM_RENDERALLFORMATS => {
            unsafe {
                if OpenClipboard(hwnd) != 0 {
                    if GetClipboardOwner() == hwnd {
                        render_offer();
                    }
                    CloseClipboard();
                }
            }
            0
        }
        WM_DESTROYCLIPBOARD => {
            OFFER.with_borrow_mut(|o| *o = None);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The foreground window, and whether it runs above our integrity level.
pub struct Win32Foreground;

impl Foreground for Win32Foreground {
    fn target(&mut self) -> Option<Target> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        let target = process_integrity(pid);
        let own = own_integrity();
        let elevated = match (target, own) {
            (Ok(target), Some(own)) => target > own,
            // An elevated process does not let a normal one read its token.
            (Err(ERROR_ACCESS_DENIED), _) => true,
            (Err(_), _) | (Ok(_), None) => false,
        };
        tracing::debug!(
            pid,
            target = ?target.map(|l| format!("{l:#x}")),
            own = ?own.map(|l| format!("{l:#x}")),
            elevated,
            "foreground window"
        );
        Some(Target {
            id: hwnd as u64,
            elevated,
        })
    }
}

fn own_integrity() -> Option<u32> {
    static OWN: OnceLock<Option<u32>> = OnceLock::new();
    *OWN.get_or_init(|| token_integrity(unsafe { GetCurrentProcess() }).ok())
}

/// The integrity level (the RID of the mandatory label) of process `pid`.
fn process_integrity(pid: u32) -> Result<u32, u32> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return Err(GetLastError());
        }
        let level = token_integrity(process);
        CloseHandle(process);
        level
    }
}

fn token_integrity(process: HANDLE) -> Result<u32, u32> {
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return Err(GetLastError());
        }
        let mut len = 0u32;
        GetTokenInformation(token, TokenIntegrityLevel, null_mut(), 0, &mut len);
        // u64s for the label's pointer alignment.
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let ok = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            buf.as_mut_ptr().cast(),
            len,
            &mut len,
        );
        let error = GetLastError();
        CloseHandle(token);
        if ok == 0 {
            return Err(error);
        }
        let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
        let sid = label.Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        Ok(*GetSidSubAuthority(sid, u32::from(count) - 1))
    }
}
