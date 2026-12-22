<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="112" alt="ZOwnCode logo">

# ZOwnCode

**One desktop app for coding with Claude, GPT, Gemini or a model on your own computer.**

Open a project folder, say what you want, and watch it happen. The agent reads your code, edits files<br>
and runs commands and tests. You decide how much it may do without asking.

Linux, Windows and macOS. Free and open source.

**[Download](https://github.com/TheHolyOneZ/ZOwnCode/releases)** ·
**[Homepage](https://zsync.eu/zowncode/)** ·
[Install](#install) ·
[Get started](#get-started) ·
[Build it yourself](#build-it-from-source)

<br>

<img src="docs/screenshots/cockpit.jpg" width="100%" alt="ZOwnCode in the Cockpit layout. Left: 62 percent of the 5 hour limit is left. Middle: the agent has edited five files and is running a check. Right: a clock at 1:18, the changed lines and a plan with 5 of 6 steps done.">

<sub>The screenshots show the real app with demo projects and demo accounts.</sub>

</div>

## Why

If you use more than one AI model for coding, you end up with a terminal for Claude Code, another one
for Codex, a browser tab for the rest, and no idea which plan has anything left. ZOwnCode puts them in
one window, next to your projects.

- **Use what you already pay for.** Your Claude or ChatGPT plan works through the Claude Code or Codex
  you have installed. No API key needed.
- **Or pay nothing.** Pick a model that fits your graphics card, press Install, and it runs on your
  computer.
- **Stay in charge.** You see every changed line and every command, and you can undo what it did
  to your files.

## What it does

### Finishes the job

Describe a problem in plain words. The agent looks through the project, makes the changes, runs your
tests and tells you what it found. Several chats can work at the same time, and a message you write in
the meantime waits in line.

<p align="center">
<img src="docs/screenshots/changes.jpg" width="100%" alt="A finished chat about finding duplicate photos faster. Next to it, the Changes tab shows the edited Python file with added lines in green and removed lines in red.">
</p>

The side panel has the changes, a real terminal, your files and the plan. When you like the result,
commit it right there. The model can write the message for you. The commit has your own Git name
and isn't pushed anywhere.

Don't like it? Put single files back, or go back to an earlier message, with or without the file
changes since then.

### Asks first, if you want it to

Every chat has one of three levels:

| Level | What happens |
| --- | --- |
| **Ask first** | You approve every file change and every command. |
| **Auto-edit** | File changes go through, commands ask. New chats start here. |
| **Full auto** | It runs without asking. |

Press "Always allow" for commands you trust, such as `npm test`, and they stop asking in that project.
Commands that can do real harm, like `sudo` or `git reset --hard`, still ask in Full auto. Only Native
mode and other coding agents run them there without a question.

### Plans before it builds

In Plan mode it reads the code, asks about whatever isn't clear, and shows you the steps. Change them,
then press **Build it**. Nothing in your project is touched before that.

<p align="center">
<img src="docs/screenshots/plan.jpg" width="100%" alt="Plan mode in the light theme. A card lists four steps for sorting photos by camera, the files it will touch and a Build it button.">
</p>

There are more modes. **Ask** only answers questions, **Architect** has a strong model plan and another
one build, and **Native** runs Claude Code or Codex just as you have them set up.

### Runs models on your own computer

The Models page looks at your graphics card and memory and shows what fits and how fast it will be.
Press Install, and ZOwnCode downloads the model from Hugging Face and the right engine with it.
Downloads can be paused, and they're checked when they're done.

<p align="center">
<img src="docs/screenshots/models.jpg" width="100%" alt="The Models page. Each model has a bar that shows whether it fits in the graphics memory, its size and an Install button.">
</p>

You can also add `.gguf` files you already have, or use [Ollama](https://ollama.com).

### Makes images and short videos

Press **Image / video** and describe what you want to see. Then keep talking: "good, but at night"
goes on from the last image. A model you already use can turn a few words into a full description.

<p align="center">
<img src="docs/screenshots/studio.jpg" width="100%" alt="The image page asks What should it show. The description of a lighthouse at dusk is typed in, with the model, the image shape and the price of about 3 cents above it.">
</p>

It works with models on your computer, a Gemini or OpenAI key, or a ChatGPT plan that includes images.
Video needs a Gemini key or the local model, and local clips have no sound. The agent can also make
images for your project when you ask for them.

### Keeps an eye on your limits

You see how much is left of your plan, for the 5 hours and for the week, and when it resets. When
you hit a limit, you can carry on with another model, or let the chat go on by itself after the reset.

It can also switch without you. Under **Settings > Limits** you make a list, and the next one on it
finishes the task with the whole chat so far.

<p align="center">
<img src="docs/screenshots/limits.jpg" width="760" alt="Settings, Limits. The switch Carry on by itself is on, and the list has a Claude plan, a ChatGPT plan and Ollama.">
</p>

This is off until you turn it on. Switching to a second account of the same service has its own setting
and is off too. Leave it off for ChatGPT: OpenAI forbids getting around its limits, and an account could
be blocked. Anthropic's limits are meant for one person's normal use.

### Looks the way you like

Three layouts for the chat. Switch in the title bar or with <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>L</kbd>.
**Cockpit** is the big picture at the top of this page.

<table>
<tr>
<td width="50%"><img src="docs/screenshots/chat.jpg" alt="The Focused layout with a finished run: a narrow column with the steps, a short summary and a button to review three changed files."></td>
<td width="50%"><img src="docs/screenshots/wide.jpg" alt="The Wide layout: the same kind of chat with a wider column and both plan limits in the message box."></td>
</tr>
<tr>
<td align="center"><b>Focused</b>, a narrow column that's easy to read</td>
<td align="center"><b>Wide</b>, more room for the chat and the message box</td>
</tr>
</table>

A dark and a light theme, six colour palettes and three moving backgrounds. You can switch the movement
off.

<table>
<tr>
<td width="33%"><img src="docs/screenshots/colors-iris.jpg" alt="The start screen in the Iris palette, dark with a blue glow."></td>
<td width="33%"><img src="docs/screenshots/colors-borealis.jpg" alt="The start screen in the Borealis palette, dark with green light."></td>
<td width="33%"><img src="docs/screenshots/colors-ember.jpg" alt="The start screen in the Ember palette, warm orange and gold."></td>
</tr>
<tr>
<td align="center">Iris</td>
<td align="center">Borealis</td>
<td align="center">Ember</td>
</tr>
</table>

### And the rest

<details>
<summary><b>For your projects</b></summary>

<br>

- **Own copy.** Let a chat work in a separate copy of a Git project, on its own branch. Several agents
  can then work on one project without getting in each other's way. Take the changes over when you're
  happy.
- **Workflows.** One request, several steps, such as "Plan, build, test, review" or "Fix until tests
  pass". Each step can use another model. Five are built in, and you can make your own.
- **Helpers.** The agent can send up to four smaller agents to look things up at the same time.
- **Error checks.** After an edit, the language tools you have installed check the file, and the agent
  sees the errors.
- **Project instructions.** `AGENTS.md`, `CLAUDE.md` and similar files are read by themselves.
- **Memories.** Facts the agent should keep in mind, for everything or for one project. You can read,
  change and delete them.

</details>

<details>
<summary><b>More tools and agents</b></summary>

<br>

- **Skills and kits.** Teach the agent a task. Import skills from GitHub, a folder or a zip file, or add
  a ready-made kit, for example for React and TypeScript or for office files.
- **MCP servers**, on your computer or remote ones with a sign-in in the browser.
- **Web search** through your model's provider, Brave, Tavily, Exa, Ollama or your own SearXNG.
- **Other coding agents** through the [Agent Client Protocol](https://agentclientprotocol.com), among
  them Gemini CLI, GitHub Copilot, OpenCode and goose. Add them under **Settings > Agents**.
- **Slash commands.** `/review`, `/init`, `/compact`, `/context`, `/image`, `/export` and more. Your own
  commands and skills from `.claude` show up there too.

</details>

<details>
<summary><b>On your desktop</b></summary>

<br>

- Close the window while an agent works, and it goes on in the background. The tray icon shows which
  chats are working or need you.
- Notifications when a chat needs you or is done. On Linux and Windows you can allow or deny a short
  command right in the notification.
- The computer stays awake while an agent works.
- `zowncode .` opens a folder from the terminal, and `zowncode src/main.rs "explain this"` starts a chat
  about a file.
- "Open in ZOwnCode" in the right-click menu of folders, on Windows and in most Linux file managers.
- A shortcut that brings the window to the front from anywhere.

Turn them on or off under **Settings > Desktop**.

</details>

## Install

Get the file for your system from the
[Releases page](https://github.com/TheHolyOneZ/ZOwnCode/releases) or the
[homepage](https://zsync.eu/zowncode/).

| System | File | How |
| --- | --- | --- |
| **Windows**, 64-bit | setup `.exe` or `.msi` | The `.exe` installs for you alone and needs no administrator. |
| **macOS** 13 or newer | `.dmg` | Drag ZOwnCode to Applications. One file for Apple silicon and Intel. |
| **Debian, Ubuntu, Mint** | `.deb` | `sudo apt install ./ZOwnCode_*_amd64.deb` |
| **Fedora** | `.rpm` | `sudo dnf install ./ZOwnCode-*.x86_64.rpm` |
| **openSUSE, Arch and others** | `.AppImage` | `chmod +x ZOwnCode_*.AppImage`, then start it. |

**The packages aren't signed, so Windows and macOS warn you the first time.** `SHA256SUMS.txt` on the
Releases page has the checksum of every file.

- **Windows:** if SmartScreen says the publisher is unknown, press **More info**, then **Run anyway**.
- **macOS:** if it won't open, go to **System Settings > Privacy & Security** and allow it there. This
  does the same in a terminal: `xattr -dr com.apple.quarantine /Applications/ZOwnCode.app`

To update, download the new version and install it over the old one. Your chats and settings stay. If you
use [ZLauncher](https://zsync.eu/zlauncher/), it does that for you.

> [!NOTE]
> ZOwnCode is at version 0.1.0. It's developed and used on Linux. The Windows version has barely been
> tested, and the macOS version is a beta that has barely been tested either. If something breaks,
> please [open an issue](https://github.com/TheHolyOneZ/ZOwnCode/issues).

## Get started

**1. Connect a model.** The first start asks you for one, and you can add more later under
**Settings > Providers**. One of these is enough:

- **Your Claude plan** (Pro or Max). Install [Claude Code](https://claude.com/claude-code) and press
  **Sign in with Claude**. Already signed in on this computer? ZOwnCode finds that login and offers to
  use it. If your Claude Code is too old for the newest models, there's a button that updates it.
- **Your ChatGPT plan** (Plus or Pro). The same with [Codex](https://developers.openai.com/codex/cli)
  and **Sign in with ChatGPT**.
- **An API key** from Anthropic, OpenAI or Google Gemini. There are also presets for OpenRouter, Groq,
  DeepSeek, Mistral, xAI and many more, and any other service that works like OpenAI's. You pay the
  provider for what you use.
- **A model on your computer.** Open **Models**, choose one and press Install. No account, no cost, and
  after the download it works without internet.

**2. Add a folder.** Press **Add a folder to work in** and choose your project. You can skip this if you
only want to chat.

**3. Say what you want.** Press <kbd>Enter</kbd> to send. Type `@` to mention a file and `/` for
commands.

<p align="center">
<img src="docs/screenshots/start.jpg" width="100%" alt="The start screen asks What's next in tidewatch. Below are the message box with the project, model and approval level, some ideas to start with and recent chats.">
</p>

## Keyboard

On macOS, use <kbd>⌘</kbd> in place of <kbd>Ctrl</kbd>. The full list is under **Settings > Shortcuts**.

| Keys | What it does |
| --- | --- |
| <kbd>Ctrl</kbd> <kbd>N</kbd> | New chat |
| <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>N</kbd> | New image or video |
| <kbd>Ctrl</kbd> <kbd>K</kbd> | Search chats and run commands |
| <kbd>Ctrl</kbd> <kbd>F</kbd> | Find in this chat |
| <kbd>Ctrl</kbd> <kbd>B</kbd> / <kbd>Ctrl</kbd> <kbd>J</kbd> | Show or hide the sidebar / the side panel |
| <kbd>Ctrl</kbd> <kbd>1</kbd> to <kbd>4</kbd> | Changes, Terminal, Files, Plan |
| <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>L</kbd> | Next layout |
| <kbd>Ctrl</kbd> <kbd>,</kbd> | Settings |
| <kbd>Shift</kbd> <kbd>Tab</kbd> | Next chat mode |
| <kbd>Enter</kbd> / <kbd>Shift</kbd> <kbd>Enter</kbd> | Send, or wait in line / new line |
| <kbd>Esc</kbd> | Stop the agent |

## Your data

- **There's no ZOwnCode account and no tracking.** Your messages go straight to the model you picked,
  together with the files it reads. With a local model they stay on your computer.
- **API keys** are in your system's keychain. A computer without one gets a private file in the data
  folder instead.
- **Plan sign-ins** stay with Claude Code and Codex. ZOwnCode starts those programs and doesn't read
  their tokens.
- **Chats and settings** are in a database on your computer. **Settings > Data** opens the folder:

| System | Folder |
| --- | --- |
| Linux | `~/.local/share/com.zowncode.app` |
| Windows | `%APPDATA%\com.zowncode.app` |
| macOS | `~/Library/Application Support/com.zowncode.app` |

ZOwnCode also talks to Hugging Face and GitHub when you look for or install models, engines and skills,
to the public agent list under Settings > Agents, and to the search service and MCP servers you set up.

## Good to know

- On Macs with an Intel processor, the built-in local models don't work. Use Ollama there.
- With a ChatGPT plan, answers arrive a message at a time, not word by word.
- Images and video through a Gemini or OpenAI key, and video on your own computer, have had very little
  testing so far.
- Your use of a plan has to fit the terms of Anthropic or OpenAI.

## Build it from source

Built with Tauri 2, Rust, React and TypeScript. You need [Rust](https://rustup.rs),
[Node.js](https://nodejs.org) 24 and [pnpm](https://pnpm.io), plus the
[system packages Tauri needs](https://v2.tauri.app/start/prerequisites/). On Ubuntu and Debian:

```sh
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev
```

Then:

```sh
git clone https://github.com/TheHolyOneZ/ZOwnCode.git
cd ZOwnCode
pnpm install
pnpm tauri dev      # run it
pnpm tauri build    # build the packages for your system
```

The packages end up in `src-tauri/target/release/bundle/`. The interface is in `src/`, the Rust side in
`src-tauri/src/`.

Before you send a change, run the checks:

```sh
pnpm lint
pnpm typecheck
pnpm test
cd src-tauri && cargo test
```

## License

GPL-3.0, see [LICENSE](LICENSE).

Brand icons come from [lobe-icons](https://github.com/lobehub/lobe-icons) (MIT), background effects from
[React Bits](https://reactbits.dev), and model data from [models.dev](https://models.dev) (MIT, see
[`models.LICENSE.txt`](src-tauri/data/models.LICENSE.txt)).

<div align="center">

<br>

Made by [TheHolyOneZ](https://github.com/TheHolyOneZ). More projects on [zsync.eu](https://zsync.eu/),
game mods on [zlogic.eu](https://zlogic.eu/).

</div>
