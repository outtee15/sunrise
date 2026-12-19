use std::cell::RefCell;

use sunrise::plugin::{
   log::{
      Level,
      write,
   },
   tweaks::{
      Held,
      take,
   },
};
use sunrise_sdk::Tweak;

thread_local! {
   static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

struct GifPaste;

#[sunrise_sdk::plugin(
   platform: "desktop",
   grants: [],
   description: "Puts a GIF chosen in the picker into the message box instead of sending it (Desktop)",
   version: "0.1.0",
   author: "Sunrise",
)]
impl Plugin for GifPaste {
   async fn init() -> Result<(), String> {
      match take(Tweak::GifPaste.name()) {
         Ok(held) => HELD.set(Some(held)),
         Err(err) => {
            write(
               Level::Warn,
               &format!("GIFs still send here: {}", err.name()),
            )
         },
      }
      Ok(())
   }
}
