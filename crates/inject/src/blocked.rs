//! Sunbird's servers, which Sunrise never fetches from: an update or plugin
//! from there would replace Sunrise's own code with upstream Sunbird's.
//! Included by the launcher and the runtime so both refuse the same hosts.

/// Whether `url` points at a server Sunbird runs (its site, update worker,
/// plugin registry, or its GitHub organization's repositories and pages).
pub fn is_sunbird(url: &str) -> bool {
   let url = url.trim().to_ascii_lowercase();
   let rest = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
   let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
   let (authority, path) = rest.split_at(end);
   let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
   let host = host.split(':').next().unwrap_or(host).trim_end_matches('.');
   host == "sunbird.tools"
      || host.ends_with(".sunbird.tools")
      || host == "sunbird-tools.github.io"
      || (matches!(
         host,
         "github.com" | "api.github.com" | "raw.githubusercontent.com" | "codeload.github.com"
      ) && (path.starts_with("/sunbird-tools/") || path.starts_with("/repos/sunbird-tools/")))
}

#[cfg(test)]
mod tests {
   use super::is_sunbird;

   #[test]
   fn refuses_sunbird_hosts_only() {
      for url in [
         "https://assets.sunbird.tools/version.json",
         "https://sunbird.tools/",
         "https://update.sunbird.tools/discord.json",
         "https://plugins.sunbird.tools/index.json",
         "https://sunbird-tools.github.io/plugins/index.json",
         "https://github.com/sunbird-tools/sunrise/releases/latest/download/x.dll",
         "HTTPS://Assets.Sunbird.Tools:443/x",
         "https://user@assets.sunbird.tools./x",
      ] {
         assert!(is_sunbird(url), "{url}");
      }
      for url in [
         "https://discord.com/api/v9/users/@me",
         "https://github.com/outtee15/sunrise/releases",
         "https://notsunbird.tools.example.com/",
         "http://127.0.0.1:8080/version.json",
      ] {
         assert!(!is_sunbird(url), "{url}");
      }
   }
}
