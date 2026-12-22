# ZOwnCode

A desktop app for coding with AI models. Chat with Claude, GPT, Gemini or a model on your own
computer, add your project folders, and let the agent read, edit and run code while you approve
what it does.

Runs on Linux, Windows and macOS. Built with Tauri 2, Rust, React and TypeScript.

Still in development, there is no release yet.

## Run it from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 24 and [pnpm](https://pnpm.io).
Tauri also needs a few [system packages](https://v2.tauri.app/start/prerequisites/). On Ubuntu and
Debian:

```sh
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev
```

Then:

```sh
git clone https://github.com/TheHolyOneZ/ZOwnCode.git
cd ZOwnCode
pnpm install
pnpm tauri dev
```

## Build the packages

```sh
pnpm tauri build
```

The packages for your system end up in `src-tauri/target/release/bundle/`. On GitHub, the
**Release** workflow builds them for Linux, Windows and macOS.

## Checks

```sh
pnpm lint
pnpm typecheck
pnpm test
cd src-tauri && cargo test
```

## License

GPL-3.0, see [LICENSE](LICENSE).

Brand icons come from [lobe-icons](https://github.com/lobehub/lobe-icons) (MIT), background effects
from [React Bits](https://reactbits.dev), and model data from [models.dev](https://models.dev)
(MIT, see `src-tauri/data/models.LICENSE.txt`).
