# Glass Letters

An iPhone sculpture made from a real-time, code-generated glass glyph, a lit studio floor, and simulated berries. Tap the glass to move nearby berries. Drag to orbit. The bottom controls shake the sculpture, reset it, mute collision audio, or open the BERRY preview.

## Run on iOS

Install Bun 1.4.2 or newer, Rust 1.100.1 with the iOS simulator target, Xcode, and its Metal toolchain. From the Glass Letters checkout, clone the pinned Expo Exact dependency and point `EXACT` at it.

```sh
git clone https://github.com/expo/exact.git ../exact
git -C ../exact checkout --detach 0a871189d999e70bf335485f6d9fd23ac0111628
export EXACT="$(cd ../exact && pwd)"
bun "$EXACT/scripts/exact.mjs" setup
bun "$EXACT/scripts/exact.mjs" setup --check --platform ios
bun exact.mjs ios --run
```

`EXACT` is a local checkout path. The game and its tests require no API keys or `.env` file.

With a booted simulator, `bun exact.mjs test ios` runs the Contract tests. Run `bun proof.mjs` for real taps, drag, audio-event checks, and both scene captures on a portrait iPhone simulator. Use `bun exact.mjs ios --device --run` on a provisioned, signed iPhone.

Generate the app workspace, then run the hostless geometry, replay, and collision tests. Cargo initializes the generated lockfile on the first run.

```sh
bun exact.mjs shells
(cd .shells && cargo test --profile host-dev -p glass-letters-logic)
```

The pinned SDK's cross-host proof runner currently stops at its art-bake lockfile. The simulator proof drives the built app directly and saves its images to `artifacts/ios-proof/`.

## Source

- The glyph definitions generate shared glass and cavity geometry. Use `WordSpec` to lay out other combinations of supported letters. Add a profile to `Glyph` to extend the alphabet. Every glyph instance gets its own berries.
- The Rust render hooks draw the floor shadows, fruit, and live glass in the same scene. WGSL is in `render/shaders/`.
- Exact bakes the six synthesized collision WAVs locally. Playback works offline. See the [collision audio notes](docs/collision-audio.md).

The static composition draws inspiration from this [glass E reference](https://www.pinterest.com/pin/862791241159731338/).

## License

Glass Letters is available under the [MIT License](LICENSE), including the bundled collision sounds. The Exact launcher and generated project instructions include MIT-licensed code and documentation from [Expo Exact](https://github.com/expo/exact).
