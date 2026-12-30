# Sonora Radio for PengVIn

An unofficial Linux x86-64 radio mod for GTA VI build 1.0.2.1 running under PengVIn. Routes Sonora through PipeWire into the game radio and uses MPRIS for playback. The wheel displays the next three queued tracks, playback controls and volume. Experimental release. Automated tests passed, but live gameplay compatibility is unverified.

## Install

1. Close the game. Disable Spotify Radio because both mods use the same hooks.
2. Extract the [release ZIP](https://github.com/cyroz1/sonora-radio/releases/latest) into your PengVIn mods folder (normally `~/.local/share/PengVIn/mods/`). Check that `sonora-radio/mod.toml` and `sonora-radio/sonora-radio.so` are together. Enable Sonora Radio in the launcher.
3. Open Sonora, queue a track and start the game. Use a single Sonora session with local PipeWire playback and WirePlumber. The mod redirects Sonora audio and can pause it when the radio is off or another station is active.

The mod requests Sonora on newly occupied vehicles and active headphone receivers while the player is connected. You can change stations manually. If tuning fails, select Sonora in the wheel or use Ctrl+Shift+H for headphone mode.

## Controls

Hold D-pad left to open the radio wheel with Sonora selected and powered on. Keep D-pad left held. Tap Y to play or pause, or hold Y first and press X to lower volume or B to raise it. LB and RB stay available for station changes.

| Action | Keyboard | Xbox controller |
|---|---|---|
| Previous / next | J / L | X / B |
| Play or pause | K | Y |
| Lower / raise volume | [ / ] | Y + X / Y + B |

Hold either volume control to repeat in 5% steps. Volume starts at 100% each session and scales only Sonora within the game's radio mix. Ctrl+Alt+K also toggles playback with the wheel closed.

The queue reader opens the Sonora Flatpak database at `~/.var/app/io.github.nolight132.sonora/data/sonora/state.sqlite` read-only while the wheel is open. Queue updates may lag or be unavailable on other builds. The saved current title must match MPRIS. No music or user data is bundled.

To remove, close the game and remove the sonora-radio package folder.

## Build

Install Rust 1.100 or later, a C++20 compiler, pkg-config and development files for D-Bus, PipeWire, SPA, libcurl, OpenSSL and SQLite with JSON support. Run `cargo test --release --locked` and `cargo build --release --locked`. Copy `target/release/libsonora_radio.so` as `sonora-radio.so` alongside mod.toml. Rebuild locally if system library versions differ.

## Credits

GPL-3.0-or-later. Adapted from Dot's Spotify Radio in PengVIn 868b0c824a88-26cec89d. Includes the legacy PengVIn SDK, personal radio logic derived from SardineCat's LARP-SpotifyRadio, and the Sonora app icon from io.github.nolight132.sonora (GPL-3.0-or-later). This fork changes player discovery, audio routing, tuning, the queue HUD and input bindings.

## Audio routing

If the HUD says **AUDIO NOT ROUTED**, desktop playback is outside the mod’s volume control. Check that only one Sonora instance is open and restart the game. Version 0.3.3 matches the Flatpak portal identifiers on the PipeWire client and playback node when the game's user namespace hides the MPRIS proxy's process information. The mod log records routing status and accepted volume changes.
