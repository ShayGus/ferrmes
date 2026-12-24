# Changes to songbird 0.6.1

The files are those of songbird 0.6.1 from crates.io, with its license in `LICENSE.md`. Four places are different. Each
has a comment that begins with `ferrmes:`.

- `src/driver/connection/mod.rs`, `generate_url`: an endpoint can bring its own scheme. So the web socket to the voice
  server goes through the web client of ferrmes, with the proxy and the certificates of the person.
- `src/driver/tasks/udp_rx/mod.rs`, `process_udp_message`: a packet of a speaker that Discord did not name gives an
  event. songbird drops it without a word.
- `src/driver/tasks/mixer/mod.rs`, `MixerMessage::Ws`: songbird tells Discord that the bot speaks as soon as it is in the
  channel, also without a sound.
- `Cargo.toml`, at its end: no warnings about unused code. cargo hides them for packages from crates.io.
