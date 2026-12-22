//! The files the installer (`sunrise-setup.exe`, packed by
//! `web/tools/pack-windows.ts`) carries after the launcher's own image, so it
//! installs Sunrise with nothing to download: a brotli-compressed tar of
//! `files/sunrise.dll`, `files/version.txt` and `files/plugins/`, its length
//! as a little-endian u64, then [`MARK`].

use std::{
   fs,
   io,
   path::Path,
};

const MARK: &[u8] = b"SUNRISE-PAYLOAD1";

/// `file` as the bare launcher and the payload after it, if it has one.
pub fn split(file: &[u8]) -> (&[u8], Option<&[u8]>) {
   let parts = || {
      let (rest, len) = file.strip_suffix(MARK)?.split_last_chunk()?;
      let at = rest
         .len()
         .checked_sub(usize::try_from(u64::from_le_bytes(*len)).ok()?)?;
      Some(rest.split_at(at))
   };
   parts().map_or((file, None), |(launcher, payload)| (launcher, Some(payload)))
}

/// Copies the plugins in `from` into `data`, Sunrise's home. Ones it didn't
/// have arrive turned off, and the rest keep how the user left them.
pub fn add_plugins(from: &Path, data: &Path) -> io::Result<()> {
   let to = data.join("plugins");
   fs::create_dir_all(&to)?;
   let mut added = Vec::new();
   for entry in fs::read_dir(from)? {
      let path = entry?.path();
      let (Some(file), Some(name)) = (path.file_name(), path.file_stem()) else {
         continue;
      };
      if !to.join(file).exists() {
         added.push(name.to_string_lossy().into_owned());
      }
   }
   // Saved before the files land, so a failed copy never leaves one turned on.
   let choices = data.join("plugins.json");
   let saved = match fs::read_to_string(&choices) {
      Err(err) if err.kind() == io::ErrorKind::NotFound => r#"{"disabled":[]}"#.to_owned(),
      saved => saved?,
   };
   if !added.is_empty() {
      let fresh = data.join("plugins.json.new");
      fs::write(&fresh, with_disabled(&saved, &added)?)?;
      fs::rename(&fresh, &choices)?;
   }
   for entry in fs::read_dir(from)? {
      let entry = entry?;
      fs::copy(entry.path(), to.join(entry.file_name()))?;
   }
   Ok(())
}

/// `choices`, the runtime's `plugins.json`, with `names` turned off unless it
/// already mentions them.
fn with_disabled(choices: &str, names: &[String]) -> io::Result<String> {
   const LIST: &str = r#"{"disabled":["#;
   let rest = choices
      .strip_prefix(LIST)
      .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "plugins.json is not Sunrise's"))?;
   let mut names: Vec<String> = names
      .iter()
      .map(|name| format!("\"{name}\""))
      .filter(|name| !choices.contains(name.as_str()))
      .collect();
   names.sort_unstable();
   let comma = if names.is_empty() || rest.starts_with(']') {
      ""
   } else {
      ","
   };
   Ok(format!("{LIST}{}{comma}{rest}", names.join(",")))
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn splits_the_payload_from_the_launcher() {
      let file = [b"MZexe".as_slice(), b"data", &4_u64.to_le_bytes(), MARK].concat();
      assert_eq!(split(&file), (&b"MZexe"[..], Some(&b"data"[..])));
      assert_eq!(split(b"MZexe"), (&b"MZexe"[..], None));
      let long = [b"MZ".as_slice(), &99_u64.to_le_bytes(), MARK].concat();
      assert_eq!(split(&long), (&long[..], None));
   }

   #[test]
   fn new_plugins_arrive_off_and_the_rest_keep_their_choice() {
      let dir = std::env::temp_dir().join(format!("sunrise-payload-{}", std::process::id()));
      let _ = fs::remove_dir_all(&dir);
      let (from, data) = (dir.join("from"), dir.join("data"));
      fs::create_dir_all(&from).unwrap();
      fs::write(from.join("a.wasm"), "1").unwrap();
      fs::write(from.join("b.wasm"), "1").unwrap();
      add_plugins(&from, &data).unwrap();
      let choices = || fs::read_to_string(data.join("plugins.json")).unwrap();
      assert_eq!(choices(), r#"{"disabled":["a","b"]}"#);

      // The user turns `a` on, then a newer installer brings `c`.
      fs::write(
         data.join("plugins.json"),
         r#"{"disabled":["b"],"enabled":[],"staff":false}"#,
      )
      .unwrap();
      fs::write(from.join("a.wasm"), "2").unwrap();
      fs::write(from.join("c.wasm"), "2").unwrap();
      add_plugins(&from, &data).unwrap();
      assert_eq!(
         choices(),
         r#"{"disabled":["c","b"],"enabled":[],"staff":false}"#
      );
      assert_eq!(fs::read(data.join("plugins").join("a.wasm")).unwrap(), b"2");
      fs::remove_dir_all(&dir).unwrap();
   }
}
