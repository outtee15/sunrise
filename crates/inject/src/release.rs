//! Sunrise's newest GitHub release, which the launcher offers to install
//! before it starts Discord and the Updater tab shows. Included by the
//! runtime-desktop crate, so both read a release the same way.

/// GitHub's answer for the newest full release, which any computer can read.
pub const LATEST: &str = "https://api.github.com/repos/outtee15/sunrise/releases/latest";
/// Where an installer may come from.
const DOWNLOADS: &str = "https://github.com/outtee15/sunrise/releases/download/";
/// The release's installer.
const ASSET: &str = "sunrise-setup.exe";
/// In the launcher's folder, the version the user asked not to be offered.
pub const SKIPPED: &str = "skipped-update.txt";

#[derive(Debug, PartialEq, Eq)]
pub struct Release<'a> {
   /// The tag without its `v`.
   pub version: &'a str,
   pub url:     &'a str,
   pub sha256:  &'a str,
}

/// The release in GitHub's `answer`, when it is newer than `running` and
/// carries an installer to check against its SHA-256. Quotes inside the
/// release's own text are escaped there, so it can't pass for a field.
pub fn newer<'a>(answer: &'a str, running: &str) -> Option<Release<'a>> {
   let version = field(answer, "tag_name")?.trim_start_matches('v');
   if parts(version)? <= parts(running)? {
      return None;
   }
   let (_, asset) = answer
      .match_indices("\"name\"")
      .map(|(at, _)| answer.split_at(at))
      .find(|(_, rest)| field(rest, "name") == Some(ASSET))?;
   let url = field(asset, "browser_download_url")?;
   let sha256 = field(asset, "digest")?.strip_prefix("sha256:")?;
   (url.starts_with(DOWNLOADS)
      && url.ends_with(ASSET)
      && sha256.len() == 64
      && sha256.bytes().all(|byte| byte.is_ascii_hexdigit()))
   .then_some(Release { version, url, sha256 })
}

/// The first string `json` holds under `key`.
fn field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
   let key = format!("\"{key}\"");
   let rest = &json[json.find(&key)? + key.len()..];
   let rest = rest
      .trim_start()
      .strip_prefix(':')?
      .trim_start()
      .strip_prefix('"')?;
   rest.get(..rest.find('"')?)
}

/// `1.2.3` of a version, without what follows a `-`.
fn parts(version: &str) -> Option<[u32; 3]> {
   let mut parts = version.split('-').next()?.split('.');
   let mut next = || parts.next()?.parse().ok();
   Some([next()?, next()?, next()?])
}

#[cfg(test)]
mod tests {
   use super::*;

   const SHA: &str = "ad31f56f753389e988c3925286588adcf67b17bfd44ab51f488a291e395ef082";

   fn answer(tag: &str, url: &str) -> String {
      format!(
         r#"{{"tag_name": "{tag}","name":"Sunrise","assets":[{{"name":"source.zip","digest":"sha256:0","browser_download_url":"x"}},{{"name":"sunrise-setup.exe","uploader":{{"login":"o"}},"digest":"sha256:{SHA}","browser_download_url":"{url}"}}],"body":"\"tag_name\":\"v99.0.0\""}}"#
      )
   }

   #[test]
   fn offers_only_newer_releases_of_this_repository() {
      let url = "https://github.com/outtee15/sunrise/releases/download/v0.10.0/sunrise-setup.exe";
      assert_eq!(newer(&answer("v0.10.0", url), "0.9.0"), Some(Release {
         version: "0.10.0",
         url,
         sha256: SHA,
      }));
      for (tag, url) in [
         ("v0.9.0", url),
         ("v0.8.9", url),
         ("v0.9.0-sunrise.1", url),
         ("nightly", url),
         ("v0.10.0", "https://github.com/someone/sunrise/releases/download/v0.10.0/sunrise-setup.exe"),
         ("v0.10.0", "https://example.com/sunrise-setup.exe"),
      ] {
         assert_eq!(newer(&answer(tag, url), "0.9.0"), None, "{tag} {url}");
      }
      assert_eq!(newer(r#"{"message":"Not Found"}"#, "0.9.0"), None);
      assert_eq!(newer(r#"{"tag_name":"v1.0.0","assets":[]}"#, "0.9.0"), None);
   }
}
