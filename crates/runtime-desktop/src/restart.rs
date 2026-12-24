use std::{
   ffi::{
      OsStr,
      OsString,
      c_void,
   },
   os::windows::ffi::OsStrExt as _,
   path::PathBuf,
   ptr::{
      NonNull,
      null_mut,
   },
   sync::atomic::{
      AtomicPtr,
      Ordering,
   },
};

use sunrise_hook::{
   Inline,
   image::Image,
};
use sunrise_sigs::locate::{
   WINDOWS_RESTART_SCRIPT,
   windows_restart_script,
};

/// GPUI's restart script, relaunching through the launcher that started this
/// Discord so Sunrise loads again. Without one it restarts Discord as GPUI
/// would.
const RESTART_SCRIPT: &str = r#"$p = if ($env:GPUI_RESTART_PID) { 'GPUI' } else { 'ZED' }
$get = { param($n) [Environment]::GetEnvironmentVariable("${p}_RESTART_$n") }
$oldPid = & $get 'PID'
$exePath = & $get 'EXECUTABLE'
$arguments = & $get 'ARGUMENTS'
foreach ($name in 'PID','EXECUTABLE','ARGUMENTS') {
    Remove-Item "Env:${p}_RESTART_$name" -ErrorAction SilentlyContinue
}
$launcher = $env:SUNRISE_RESTART_EXE
if ($launcher -and (Test-Path -LiteralPath $launcher -PathType Leaf)) {
    $exePath = $launcher
    $arguments = "$env:SUNRISE_RESTART_ARGS $arguments"
}
while (Get-Process -Id $oldPid -ErrorAction SilentlyContinue) {
    Start-Sleep -Seconds 0.1
}
$opts = @{}
if ($arguments) { $opts.ArgumentList = $arguments }
Start-Process -FilePath $exePath @opts
"#;

/// Build 2498's Ctrl+R starts `Discord.exe --phoenix-relaunch <pid>`, which
/// waits for this process and starts Discord without Sunrise.
const RELAUNCH_FLAG: &str = "--phoenix-relaunch";

/// Discord's updater restarts into a new build with `<root>\Discord.exe
/// --processStartAndWait Discord.exe --process-start-args
/// "--distribution=phoenix ..."`. Handing the launch to the Electron client
/// goes through the same root launcher without a distribution, and has to
/// reach it.
const UPDATE_FLAGS: [&str; 2] = ["--processStart", "--distribution=phoenix"];

/// Passed on, so a Discord restarted from the tray stays there.
const MINIMIZED_FLAG: &str = "--start-minimized";

type CreateProcessW = unsafe extern "system" fn(
   app: *const u16,
   command: *mut u16,
   process_attrs: *mut c_void,
   thread_attrs: *mut c_void,
   inherit: i32,
   flags: u32,
   env: *mut c_void,
   dir: *const u16,
   startup: *mut c_void,
   info: *mut c_void,
) -> i32;

static CREATE_PROCESS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

#[link(name = "kernel32")]
unsafe extern "system" {
   fn GetModuleHandleW(name: *const u16) -> *mut c_void;
   fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

pub fn install(image: &Image<'static>) {
   redirect_script(image);
   hook_relaunch();
}

fn redirect_script(image: &Image<'static>) {
   let found = match crate::located::get("locate::windows_restart_script", || {
      windows_restart_script(image)
   }) {
      Ok(found) => found,
      Err(err) => {
         log::warn!("could not redirect Discord restart: {err}");
         return;
      },
   };
   const {
      assert!(RESTART_SCRIPT.len() <= WINDOWS_RESTART_SCRIPT.len());
   }
   // GPUI passes the script as a Rust string slice, so keep its original
   // length.
   let mut script = vec![b' '; found.len];
   script[..RESTART_SCRIPT.len()].copy_from_slice(RESTART_SCRIPT.as_bytes());
   // SAFETY: the locator matched the script and Discord has yet to start.
   if let Err(err) = unsafe { image.write_code(found.at, &script) } {
      log::warn!("could not redirect Discord restart: {err}");
   }
}

fn hook_relaunch() {
   let kernelbase = wide(OsStr::new("kernelbase.dll"));
   // SAFETY: a NUL-terminated name; kernelbase is loaded in every process.
   let module = unsafe { GetModuleHandleW(kernelbase.as_ptr()) };
   // SAFETY: a live module and a NUL-terminated name.
   let target = NonNull::new(unsafe { GetProcAddress(module, c"CreateProcessW".as_ptr().cast()) });
   let detour = NonNull::new((create_process_detour as *const ()).cast_mut().cast());
   let (Some(target), Some(detour)) = (target, detour) else {
      log::warn!("could not redirect Discord relaunch: no CreateProcessW in kernelbase");
      return;
   };
   // SAFETY: before Discord's threads run; the detour has CreateProcessW's
   // signature and reads the original from the slot sunhook fills first.
   if let Err(err) = unsafe { Inline::attach_into(target, detour, &CREATE_PROCESS) } {
      log::warn!("could not redirect Discord relaunch: {err}");
   }
}

unsafe extern "system" fn create_process_detour(
   app: *const u16,
   command: *mut u16,
   process_attrs: *mut c_void,
   thread_attrs: *mut c_void,
   inherit: i32,
   flags: u32,
   env: *mut c_void,
   dir: *const u16,
   startup: *mut c_void,
   info: *mut c_void,
) -> i32 {
   // SAFETY: sunhook stores the original before the jump goes in.
   let original = unsafe {
      std::mem::transmute::<*mut c_void, CreateProcessW>(CREATE_PROCESS.load(Ordering::Acquire))
   };
   // SAFETY: CreateProcessW takes a NUL-terminated command line or null.
   let mut relaunch = unsafe { command_text(command) }
      .filter(|text| is_relaunch(text))
      .and_then(|text| relaunch_command(&text));
   let (app, command) = match &mut relaunch {
      Some((launcher, line)) => (launcher.as_ptr(), line.as_mut_ptr()),
      None => (app, command),
   };
   // SAFETY: the caller's arguments, or the NUL-terminated relaunch strings
   // `relaunch` keeps alive across the call.
   unsafe {
      original(
         app,
         command,
         process_attrs,
         thread_attrs,
         inherit,
         flags,
         env,
         dir,
         startup,
         info,
      )
   }
}

/// # Safety
///
/// `command` is null or NUL-terminated.
unsafe fn command_text(command: *const u16) -> Option<String> {
   if command.is_null() {
      return None;
   }
   let mut len = 0;
   // SAFETY: NUL-terminated per the caller.
   while unsafe { *command.add(len) } != 0 {
      len += 1;
   }
   // SAFETY: `len` units were just read.
   let units = unsafe { std::slice::from_raw_parts(command, len) };
   Some(String::from_utf16_lossy(units))
}

fn is_relaunch(command: &str) -> bool {
   command.contains(RELAUNCH_FLAG) || UPDATE_FLAGS.iter().all(|flag| command.contains(flag))
}

/// The launcher and its command line, waiting for this process to exit,
/// both NUL-terminated.
fn relaunch_command(discord: &str) -> Option<(Vec<u16>, Vec<u16>)> {
   let started = std::env::var_os("SUNRISE_RESTART_EXE")
      .map(PathBuf::from)
      .filter(|path| path.is_file());
   let Some(launcher) = started.or_else(sunrise_ui_desktop::launcher) else {
      log::warn!("Discord relaunch: no Sunrise launcher, Discord restarts without it");
      return None;
   };
   let mut line = OsString::from("\"");
   line.push(&launcher);
   line.push(format!("\" --wait-pid {} ", std::process::id()));
   line.push(std::env::var_os("SUNRISE_RESTART_ARGS").unwrap_or_else(|| "--".into()));
   if discord.contains(MINIMIZED_FLAG) {
      line.push(format!(" {MINIMIZED_FLAG}"));
   }
   log::info!("Discord relaunch goes through {}", launcher.display());
   Some((wide(launcher.as_os_str()), wide(&line)))
}

fn wide(text: &OsStr) -> Vec<u16> {
   text.encode_wide().chain([0]).collect()
}

#[cfg(test)]
mod tests {
   use super::is_relaunch;

   #[test]
   fn only_restarts_of_phoenix_go_through_sunrise() {
      let root = r#""C:\Discord\Discord.exe""#;
      for restart in [
         "--phoenix-relaunch 42",
         r#"--processStartAndWait Discord.exe --process-start-args "--distribution=phoenix --start-minimized""#,
         "--processStart Discord.exe --process-start-args --distribution=phoenix",
      ] {
         assert!(is_relaunch(&format!("{root} {restart}")), "{restart}");
      }
      for other in [
         "",
         "--processStartAndWait Discord.exe",
         "--processStart Discord.exe --process-start-args --distribution=app",
         "--type=renderer --distribution=phoenix",
      ] {
         assert!(!is_relaunch(&format!("{root} {other}")), "{other}");
      }
   }
}
