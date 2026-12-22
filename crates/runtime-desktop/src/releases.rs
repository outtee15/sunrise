//! What the Updater tab knows of Sunrise's newest GitHub release. The
//! launcher installs it (`offer_update` in `crates/inject/src/main.rs`), so
//! the tab only checks, and restarts through the launcher.

#[path = "../../inject/src/release.rs"]
mod release;

use std::sync::{
   Mutex,
   PoisonError,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
   #[default]
   Unchecked,
   Checking,
   Current,
   Newer(String),
   Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Unchecked);

pub fn state() -> State {
   STATE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn set(state: State) {
   *STATE.lock().unwrap_or_else(PoisonError::into_inner) = state;
   crate::settings::refresh();
}

/// Asks GitHub in the background.
pub fn check() {
   if state() == State::Checking {
      return;
   }
   set(State::Checking);
   std::thread::spawn(|| {
      set(latest().unwrap_or_else(|err| {
         log::info!("update check: {err}");
         State::Failed(err)
      }));
   });
}

/// [`check`] from the tray, which has no page to show the answer on.
pub fn check_and_tell() {
   std::thread::spawn(|| {
      let found = latest().unwrap_or_else(State::Failed);
      let text = match &found {
         State::Newer(version) => {
            format!("Sunrise {version} is available. Restart Discord to install it")
         },
         State::Failed(err) => format!("Update check failed: {err}"),
         _ => "Sunrise is up to date".to_owned(),
      };
      set(found);
      sunrise_ui_desktop::toast(&text);
   });
}

fn latest() -> Result<State, String> {
   let answer = sunrise_runtime::fetch::get_with(release::LATEST, vec![(
      "User-Agent".to_owned(),
      "Sunrise".to_owned(),
   )])
   .map_err(|err| err.to_string())?;
   let answer = String::from_utf8(answer).map_err(|err| err.to_string())?;
   Ok(release::newer(&answer, env!("CARGO_PKG_VERSION"))
      .map_or(State::Current, |release| State::Newer(release.version.to_owned())))
}

/// Restarts Discord through the launcher, which offers the release again even
/// when the user skipped it.
pub fn install() {
   if let Some(launcher) = sunrise_ui_desktop::launcher() {
      let _ = std::fs::remove_file(launcher.with_file_name(release::SKIPPED));
   }
   crate::restart_after_update();
}
