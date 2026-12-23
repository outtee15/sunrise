//! Keyboard shortcuts in Discord's main window for Desktop Phoenix.
//!
//! Pressing `Ctrl+Shift+X` while Discord Phoenix is focused opens the Sunrise
//! `DevTools` / Runtime Console without a global hotkey that would steal it
//! from browsers or editors, and plugin shortcuts (`sunrise.ui.addShortcut`)
//! come the same way.
//!
//! A `WH_GETMESSAGE` hook on the window's thread sees each key as it leaves
//! the queue. Subclassing the window would need a call on that thread, and
//! `SetWindowSubclass` from any other fails, which left the shortcut unattached.
//!
//! The same thread's `WH_CALLWNDPROCRET` hook works around a GPUI bug: a
//! window coming back from minimized never resizes its renderer, so one that
//! was minimized at its opening size and returns maximized draws only that
//! corner. A second `WM_SIZE` resizes it, and does nothing when it fits.

use std::{
   cell::RefCell,
   ffi::c_void,
   ptr,
   sync::atomic::{
      AtomicBool,
      AtomicIsize,
      Ordering,
   },
   thread,
   time::Duration,
};

const WM_NULL: u32 = 0x0000;
const WM_SIZE: u32 = 0x0005;
const WM_KEYDOWN: u32 = 0x0100;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WH_GETMESSAGE: i32 = 3;
const WH_CALLWNDPROCRET: i32 = 12;
const HC_ACTION: i32 = 0;
/// The message is leaving the queue, so each key press is seen once.
const PM_REMOVE: usize = 1;

const SIZE_RESTORED: usize = 0;
const SIZE_MINIMIZED: usize = 1;
const SIZE_MAXIMIZED: usize = 2;

const VK_CONTROL: i32 = 0x11;
const VK_SHIFT: i32 = 0x10;
const VK_MENU: i32 = 0x12;
const VK_LCONTROL: i32 = 0xA2;
const VK_RCONTROL: i32 = 0xA3;
const VK_LMENU: i32 = 0xA4;
const VK_RMENU: i32 = 0xA5;
const VK_F1: usize = 0x70;

static WATCHER_STARTED: AtomicBool = AtomicBool::new(false);

thread_local! {
   /// The windows of Discord's window thread that were given a size since they
   /// were last minimized.
   static SIZED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
   left:   i32,
   top:    i32,
   right:  i32,
   bottom: i32,
}

/// The fields of a Win32 `MSG` the hook reads and rewrites, which open it.
#[repr(C)]
struct Msg {
   hwnd:    *mut c_void,
   message: u32,
   wparam:  usize,
   lparam:  isize,
}

/// A Win32 `CWPRETSTRUCT`: a sent message its window has handled.
#[repr(C)]
struct Handled {
   result:  isize,
   lparam:  isize,
   wparam:  usize,
   message: u32,
   hwnd:    *mut c_void,
}

type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

#[link(name = "user32")]
unsafe extern "system" {
   fn EnumWindows(cb: unsafe extern "system" fn(*mut c_void, isize) -> i32, lparam: isize) -> i32;
   fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
   fn IsWindowVisible(hwnd: *mut c_void) -> i32;
   fn GetClassNameW(hwnd: *mut c_void, buf: *mut u16, max: i32) -> i32;
   fn GetClientRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
   fn IsWindow(hwnd: *mut c_void) -> i32;
   fn IsIconic(hwnd: *mut c_void) -> i32;
   fn IsZoomed(hwnd: *mut c_void) -> i32;
   fn PostMessageW(hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize) -> i32;
   fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
   fn GetKeyState(vk: i32) -> i16;
   fn SetWindowsHookExW(id: i32, proc: HookProc, module: *mut c_void, thread: u32) -> *mut c_void;
   fn CallNextHookEx(hook: *mut c_void, code: i32, wparam: usize, lparam: isize) -> isize;
}

#[link(name = "kernel32")]
unsafe extern "system" {
   fn GetCurrentProcessId() -> u32;
}

/// Runs on Discord's UI thread for each message it takes from its queue.
unsafe extern "system" fn key_hook(code: i32, wparam: usize, lparam: isize) -> isize {
   if code == HC_ACTION && wparam == PM_REMOVE && lparam != 0 {
      // SAFETY: for `WH_GETMESSAGE`, `lparam` is the `MSG` being retrieved,
      // which the hook may rewrite before the thread dispatches it.
      let msg = unsafe { &mut *(lparam as *mut Msg) };
      if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && take_key(msg.wparam, msg.lparam) {
         // Taken: Discord gets nothing to dispatch.
         msg.message = WM_NULL;
      }
      // Windows only ever sends this one, so a queued one is `size_again`'s.
      if msg.message == WM_SIZE {
         match current_size(msg.hwnd) {
            Some((state, size)) => (msg.wparam, msg.lparam) = (state, size),
            None => msg.message = WM_NULL,
         }
      }
   }
   // SAFETY: passes the message on to the rest of the thread's hooks.
   unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Runs on Discord's UI thread after a window handled a sent message.
unsafe extern "system" fn size_hook(code: i32, wparam: usize, lparam: isize) -> isize {
   if code == HC_ACTION && lparam != 0 {
      // SAFETY: for `WH_CALLWNDPROCRET`, `lparam` is the `CWPRETSTRUCT` of the
      // message just handled, live for this call.
      let handled = unsafe { &*(lparam as *const Handled) };
      if handled.message == WM_SIZE {
         let window = handled.hwnd as isize;
         let restored = SIZED.with_borrow_mut(|sized| {
            if handled.wparam == SIZE_MINIMIZED {
               sized.retain(|&other| other != window);
               return false;
            }
            let first = !sized.contains(&window);
            if first {
               sized.push(window);
            }
            first
         });
         if restored && class_name(handled.hwnd) == "Zed::Window" {
            size_again(handled.hwnd);
         }
      }
   }
   // SAFETY: passes the message on to the rest of the thread's hooks.
   unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Queues another `WM_SIZE` for a window. `key_hook` fills in the size it has
/// by then, so one resized in between keeps its new size.
fn size_again(hwnd: *mut c_void) {
   // SAFETY: posting takes any handle and fails on a dead one.
   unsafe { PostMessageW(hwnd, WM_SIZE, SIZE_RESTORED, 0) };
}

/// A `WM_SIZE`'s parameters for the window as it is now, `None` while it is
/// minimized.
fn current_size(hwnd: *mut c_void) -> Option<(usize, isize)> {
   let mut rect = Rect {
      left:   0,
      top:    0,
      right:  0,
      bottom: 0,
   };
   // SAFETY: Win32 queries that fail on a dead handle, writing only `rect`.
   let (read, zoomed) = unsafe { (GetClientRect(hwnd, &raw mut rect), IsZoomed(hwnd)) };
   let width = u16::try_from(rect.right).ok()?;
   let height = u16::try_from(rect.bottom).ok()?;
   if read == 0 || width == 0 || height == 0 {
      return None;
   }
   let state = if zoomed == 0 { SIZE_RESTORED } else { SIZE_MAXIMIZED };
   let size = isize::try_from(u32::from(height) << 16 | u32::from(width)).ok()?;
   Some((state, size))
}

fn class_name(hwnd: *mut c_void) -> String {
   let mut name = [0u16; 128];
   // SAFETY: writes at most the 128 units `name` holds.
   let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), 128) };
   let len = usize::try_from(len).unwrap_or(0);
   String::from_utf16_lossy(name.get(..len).unwrap_or_default())
}

/// Whether a key press is Sunrise's: `Ctrl+Shift+X`, a plugin's shortcut, or F1
/// while the `no-f1` tweak holds it.
fn take_key(wparam: usize, lparam: isize) -> bool {
   // Repeats too, or holding F1 reaches Discord after the first press.
   if wparam == VK_F1 && crate::f1_taken() {
      return true;
   }
   let repeat = (lparam & 0x4000_0000) != 0;
   // Virtual key codes for letters and digits are their ASCII.
   let Ok(key) = u8::try_from(wparam) else {
      return false;
   };
   if repeat || !key.is_ascii_alphanumeric() {
      return false;
   }
   // SAFETY: reads the calling thread's keyboard state.
   let down = |vk| unsafe { GetKeyState(vk) } < 0;
   // AltGr arrives as a synthetic left Ctrl plus right Alt, so on layouts with
   // AltGr characters it would otherwise read as a Ctrl+Alt shortcut.
   if alt_gr_down() {
      return false;
   }
   let shortcut = crate::Shortcut {
      key,
      ctrl: down(VK_CONTROL),
      shift: down(VK_SHIFT),
      alt: down(VK_MENU),
   };
   if key == b'X' && shortcut.ctrl && shortcut.shift && !shortcut.alt {
      crate::open_devtools();
      return true;
   }
   (shortcut.ctrl || shortcut.alt) && crate::take_shortcut(shortcut)
}

#[must_use]
pub fn alt_gr_down() -> bool {
   // SAFETY: reads the calling window thread's keyboard state.
   let down = |vk| unsafe { GetKeyState(vk) } < 0;
   down(VK_LCONTROL) && down(VK_RMENU) && !down(VK_RCONTROL) && !down(VK_LMENU)
}

struct FindCtx {
   pid:  u32,
   hwnd: *mut c_void,
}

unsafe extern "system" fn enum_discord_windows(hwnd: *mut c_void, lparam: isize) -> i32 {
   // SAFETY: `lparam` points to `FindCtx` on `find_discord_hwnd`'s stack.
   unsafe {
      let ctx = &mut *(lparam as *mut FindCtx);
      let mut pid = 0u32;
      GetWindowThreadProcessId(hwnd, &raw mut pid);
      if pid != ctx.pid || IsWindowVisible(hwnd) == 0 {
         return 1;
      }
      let class = class_name(hwnd);
      if class == "SunriseTrayWindow" {
         return 1;
      }
      // Minimized, it has no size to go by.
      if class == "Zed::Window" && IsIconic(hwnd) != 0 {
         ctx.hwnd = hwnd;
         return 0;
      }
      let mut rect = Rect {
         left:   0,
         top:    0,
         right:  0,
         bottom: 0,
      };
      GetClientRect(hwnd, &raw mut rect);
      if rect.right - rect.left >= 300 && rect.bottom - rect.top >= 200 {
         ctx.hwnd = hwnd;
         return 0;
      }
      1
   }
}

fn find_discord_hwnd() -> *mut c_void {
   // SAFETY: Win32 process ID and EnumWindows with stack-owned `FindCtx`.
   unsafe {
      let mut ctx = FindCtx {
         pid:  GetCurrentProcessId(),
         hwnd: ptr::null_mut(),
      };
      EnumWindows(enum_discord_windows, (&raw mut ctx) as isize);
      ctx.hwnd
   }
}

/// Discord's main window, kept once found: a drag reads the pointer every
/// frame, and walking every top-level window of the desktop each time would
/// be the whole cost of it.
fn discord_hwnd() -> *mut c_void {
   static FOUND: AtomicIsize = AtomicIsize::new(0);
   let cached = FOUND.load(Ordering::Relaxed) as *mut c_void;
   // SAFETY: a liveness query on a handle this process found itself, which
   // answers false once that window has been destroyed.
   if !cached.is_null() && unsafe { IsWindow(cached) } != 0 {
      return cached;
   }
   let found = find_discord_hwnd();
   FOUND.store(found as isize, Ordering::Relaxed);
   found
}

/// Discord's own window in the points GPUI lays out in, and how many of the
/// window's pixels one point is, so a reading in OS pixels can be taken to
/// the units an overlay is placed in.
#[expect(
   clippy::cast_precision_loss,
   reason = "window pixels stay far inside what f32 counts exactly"
)]
pub fn window_metrics() -> Option<((f32, f32), f32)> {
   let hwnd = discord_hwnd();
   if hwnd.is_null() {
      return None;
   }
   let mut rect = Rect {
      left:   0,
      top:    0,
      right:  0,
      bottom: 0,
   };
   // SAFETY: Win32 queries on a window handle checked live, writing only
   // into `rect`.
   let dpi = unsafe {
      if GetClientRect(hwnd, &raw mut rect) == 0 {
         return None;
      }
      GetDpiForWindow(hwnd)
   };
   // A window off every monitor answers 0, and 96 is one pixel per point.
   let scale = if dpi == 0 { 1.0 } else { f32::from(u16::try_from(dpi).ok()?) / 96.0 };
   let size = (
      (rect.right - rect.left) as f32 / scale,
      (rect.bottom - rect.top) as f32 / scale,
   );
   (size.0 > 0.0 && size.1 > 0.0).then_some((size, scale))
}

/// Hooks the thread that owns Discord's main window, once it exists.
fn hook_window_thread() -> bool {
   let found = find_discord_hwnd();
   if found.is_null() {
      return false;
   }
   // SAFETY: `found` is a live window of this process, and a null module is
   // what a thread hook in this process's own code takes.
   let (hooked, sized) = unsafe {
      let thread = GetWindowThreadProcessId(found, ptr::null_mut());
      let hook = |id, hook_proc| {
         thread != 0 && !SetWindowsHookExW(id, hook_proc, ptr::null_mut(), thread).is_null()
      };
      (
         hook(WH_GETMESSAGE, key_hook),
         hook(WH_CALLWNDPROCRET, size_hook),
      )
   };
   if !sized {
      log::warn!("desktop: a restored window may draw too small (no size hook)");
   }
   if hooked {
      // A window that opened minimized may have come back before this hook.
      size_again(found);
      log::info!("devtools: Ctrl+Shift+X and plugin shortcuts hooked on Discord's window thread");
   }
   hooked
}

/// Starts a background watcher that hooks Discord's main window thread as
/// soon as GPUI opens the window, so `Ctrl+Shift+X` works right away.
pub fn start_window_hook() {
   if WATCHER_STARTED.swap(true, Ordering::AcqRel) {
      return;
   }
   let _ = thread::Builder::new()
      .name("sunrise-hwnd".to_owned())
      .spawn(|| {
         // Started in the tray, Discord shows no window until it is opened.
         while !hook_window_thread() {
            thread::sleep(Duration::from_millis(250));
         }
         // Windows drops a hook when the thread that set it exits, so this one
         // stays, asleep, for as long as Discord runs.
         loop {
            thread::park();
         }
      });
}
