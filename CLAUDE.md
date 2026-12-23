# A Hole in the Noise

`README.md` describes the game, its screens and its commands. Update it when a change makes it wrong.

## Checking work

- Run the tests for the module you changed, e.g. `cargo test message::`. Run the full `cargo test` once at the end; it takes about a minute, because some tests play the whole story.
- After changing how a screen looks, draw it and look at the picture:
  `SHOTS_DIR=<temp folder> SHOTS_ONLY=radio,atlas cargo test screens_to_pictures -- --ignored`
  The names are the `shoot(...)` calls and the list in that test in `src/app.rs`. `SHOTS_SCALE=2` draws it larger. No window is needed.
- Don't benchmark or re-run passing tests unless asked. For a change to saves, or a bug that is hard to reproduce, check as much as you need to.

## Things the code won't tell you

- The game saves into the folder it is started from, and the `daedalus_*` files in this one are a real game in progress. Git ignores them, so they can't be recovered. To run the game yourself, start it from a temp folder with `cargo run --release --manifest-path <this repo>/Cargo.toml`.
- Saves from older versions must still load, so a new saved field needs a serde default.
- Mission time is Unix time. Keep it in `f64`; an `f32` only resolves 128 s there. `truth::phase_at` does the reduction.
- With LIVE DATA off, nothing may use the network. The README promises this to players.

## Scope

Do what was asked. If you notice other work worth doing, list it at the end and leave it alone.
