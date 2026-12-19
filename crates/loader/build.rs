#[path = "winres.rs"] mod winres;

fn main() {
   winres::embed(
      winres::Kind::Dll,
      "sunrise.dll",
      "Sunrise runtime for Discord Phoenix",
      None,
   );
}
