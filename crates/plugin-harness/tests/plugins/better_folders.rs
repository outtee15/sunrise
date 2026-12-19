use sunrise_runtime::{
   FolderAct,
   Tweak,
};
use plugin_harness::scenario;

scenario!(switches_folder_behaviors_independently, |app| {
   assert_eq!(app.tweaks(), [Tweak::FolderColumn]);
   app.setting("sidebar").switch(false);
   assert!(app.tweaks().is_empty());

   for (name, action) in [
      ("closeAllFolders", FolderAct::CloseOutside),
      ("closeAllHomeButton", FolderAct::CloseOnHome),
      ("closeOthers", FolderAct::CloseOthers),
      ("closeServerFolder", FolderAct::CloseSelected),
      ("forceOpen", FolderAct::ForceOpen),
   ] {
      app.setting(name).switch(true);
      assert_eq!(app.tweaks(), [Tweak::Folders(action)]);
      app.setting(name).switch(false);
      assert!(app.tweaks().is_empty());
   }
});

scenario!(restores_the_sidebar_and_auto_open_together, |app| {
   app.setting("forceOpen").switch(true);
   app.restart();
   assert_eq!(app.tweaks(), [
      Tweak::FolderColumn,
      Tweak::Folders(FolderAct::ForceOpen)
   ]);
});
