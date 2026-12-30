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
[Changelog](CHANGELOG.md) ·
[Build it yourself](#build-it-from-source)

<br>

<img src="docs/screenshots/cockpit.jpg" width="100%" alt="ZOwnCode in the Cockpit layout. Left: 64 percent of the 5 hour limit is left. Middle: the agent shows the test it wrote, a plan with 5 of 6 steps done and a running check. Right: a clock at 0:15, the changed lines and the same plan.">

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
tests and tells you what it found. The code it changed is shown right in the chat, also when a command
did it. Several chats can work at the same time.

You can write while it works. Your message goes in after the current step, or once everything is done
if you prefer. When something is still running in the background, the chat watches it and goes on by
itself when it ends.

<p align="center">
<img src="docs/screenshots/changes.jpg" width="100%" alt="A finished chat about finding duplicate photos faster, with the changed Python code right in the reply. Next to it, the Changes tab shows the same file with added lines in green and removed lines in red.">
</p>

When you like the result, commit it right there. The model can write the message for you, and the commit has
your own Git name. Push it or open a pull request when you want to. Nothing leaves your computer before that.

Don't like it? Undo single changes or whole files, or go back to an earlier message, with or without the file
changes since then.

### Knows what you point at

Open your running app in the **Page** panel, click a button or a heading and type "make this bigger". The agent
gets exactly that part of the page, with its component and file where the page tells. Click several things if they
belong together.

<p align="center">
<img src="docs/screenshots/point.jpg" width="100%" alt="The page of a bakery with an orange frame around its heading. In the box below it stands: Shorter, on one line. And a bit warmer in color.">
</p>

### Lets models compete

Give the same task to up to four models. Each one works in its own copy of the project. Look at the results side by
side, keep the best one, and its changes go into your project.

<p align="center">
<img src="docs/screenshots/compare.jpg" width="100%" alt="Claude Opus 5.6 and GPT-6.2 Sol side by side on the same task, each with its code, time, tokens and a Keep button. At the bottom, a field to tell both something.">
</p>

### Works while you're away

**Planned tasks** start by themselves: every night, on Mondays, every two hours, or as soon as your limit resets. In
the morning, **What happened** (<kbd>Ctrl</kbd> <kbd>H</kbd>) shows what got done in all your projects.

<p align="center">
<img src="docs/screenshots/planned.jpg" width="100%" alt="Planned tasks: one goes on once the limit resets, one runs the tests every night at 3, one sums up yesterday's changes from Monday to Friday.">
</p>

If an agent needs an answer and you aren't at the computer, your phone can ring, and you allow or deny right in the
notification. This uses the free [ntfy](https://ntfy.sh) app or your own ntfy server, and it's off until you set it
up under **Settings > Phone**. With ntfy.sh, that server can read the messages it passes on.

### Has the editor, the page and the terminal beside it

Every file can be opened next to the chat, in a small editor with tabs, search and replace and a preview for
Markdown and images. It isn't tied to the project: folders the agent used elsewhere are suggested, and you
can type any path. If the agent changes a file you're editing, you're asked before anything is overwritten.
Drag files to move them, drop files from your computer into a folder, or drag them out into other apps.
Music and videos play there too, and **New note** makes it a notepad. Hold <kbd>Ctrl</kbd> and click a name to jump
to where it's defined.

There's a second one, the **Project editor**. It only has the files you opened in this chat, and every chat
keeps its own.

HTML files have a live view, next to the code or on its own. It works like a small web server on your
computer: CSS, JavaScript, images and links load as they would online, the page follows while you type, and
its console shows what goes wrong. It also opens a dev server that already runs, such as `localhost:5173`.

<p align="center">
<img src="docs/screenshots/page.jpg" width="100%" alt="The page of a bakery next to its HTML code. A note on the page says the bakery is closed for Christmas Day. On the left, the chat that added it, with the changed code.">
</p>

The terminal is a real one. Split it, search it, copy with <kbd>Ctrl</kbd> <kbd>C</kbd>, and open a file named
in its output with <kbd>Ctrl</kbd> and a click. Servers the agent starts keep running there.

<p align="center">
<img src="docs/screenshots/terminal.jpg" width="100%" alt="The Terminal layout: the chat above, and below it a split terminal with a dev server on the left and passed tests on the right.">
</p>

### Stays tidy with a hundred projects

The sidebar only shows the projects you're working with. The others step aside after a few days and come back
when you open them. **All projects** (<kbd>Ctrl</kbd> <kbd>O</kbd>) has every one of them on one page, and the
ones you use most are the biggest. Type a few letters to find one, or select many and pin, put away or remove
them together.

<p align="center">
<img src="docs/screenshots/projects.jpg" width="100%" alt="All projects on one page: 30 names from A to Z, the ones used most in big letters.">
</p>

To bring in a whole folder of projects, drop it on the sidebar. ZOwnCode looks through it and lets you choose.

### Opens as many windows as you need

Pull a chat, a project, a file or a panel out of the app, and it gets its own window. Work on two chats side by
side, or put the editor on your second screen. All of them stay in step: what you type or change in one is there
in the others.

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

On Linux and macOS you can also keep Full auto in the project. Commands then only write there, in temporary folders
and in the usual caches. That protects from accidents, but it isn't a prison for harmful programs, and commands can
still read your other files.

### Plans before it builds

In Plan mode it reads the code, asks about whatever isn't clear, and shows you the steps. Change them,
then press **Build it**. Nothing in your project is touched before that.

<p align="center">
<img src="docs/screenshots/plan.jpg" width="100%" alt="Plan mode in the Paper theme. A card lists four steps for sorting photos by camera, the files it will touch and a Build it button.">
</p>

There are more modes. **Ask** only answers questions, **Architect** has a strong model plan and another
one build, and **Native** runs Claude Code or Codex just as you have them set up. When Claude Code has
questions or a plan of its own, you answer them in the chat.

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
finishes the task with the whole chat so far. If nobody in your list can take over, it says so.

<p align="center">
<img src="docs/screenshots/limits.jpg" width="760" alt="Settings, Limits. The switch Carry on by itself is on, and the list has a Claude plan, a ChatGPT plan and Ollama.">
</p>

This is off until you turn it on. Switching to a second account of the same service has its own setting
and is off too. Leave it off for ChatGPT: OpenAI forbids getting around its limits, and an account could
be blocked. Anthropic's limits are meant for one person's normal use.

### See what you really use

**Usage** in the sidebar reads the logs that Claude Code, Codex and Gemini CLI keep on your computer, so it
also counts what you did in the terminal. It shows your tokens by day, model and account, how long your agents
worked, and what all of it would have cost with an API key.

<p align="center">
<img src="docs/screenshots/usage.jpg" width="100%" alt="The Usage page. The last 30 days would have cost 61 dollars at API prices, with 4.1 million tokens and 30 hours of work. Below are a calendar of active days and the cost by day as bars.">
</p>

### Looks the way you like

Twelve layouts, from only the chat to file tree, editor, terminal and gauges at once. Switch in the title
bar or with <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>L</kbd>. **Cockpit** is the big picture at the top of this
page.

None of them is fixed. Drag the tab of any panel to the left, the right or below the chat, split a side in
two, put your chats on the right, and save the result under your own name. Every line between two parts can
be dragged, and a double-click puts it back.

Or start from nothing with **Build your own** in the layout menu, and add widgets: your MCP servers with
their state and version, your usage, what each chat uses, how long your agents worked, your accounts, your
chats, a clock. You can also make your own from a note, a command that runs again and again, or a page on
localhost.

<p align="center">
<img src="docs/screenshots/build.jpg" width="100%" alt="Building a layout called Mission control. In the middle, panels and widgets to click or drag. On the left are the Tools and Work time widgets, on the right Chat usage and Usage.">
</p>

<p align="center">
<img src="docs/screenshots/flight.jpg" width="100%" alt="The Flight deck layout: the limit dial and the file tree on the left, the chat in the middle, an open TypeScript file and a terminal with passed tests on the right.">
</p>

<table>
<tr>
<td width="50%"><img src="docs/screenshots/left.jpg" alt="The Left side layout: the Changes panel sits between the list of chats and the chat."></td>
<td width="50%"><img src="docs/screenshots/code.jpg" alt="The Code first layout: file tree, a big editor and a terminal on the left, the chat on the right."></td>
</tr>
<tr>
<td align="center"><b>Left side</b>, panels right next to your chats</td>
<td align="center"><b>Code first</b>, a big editor with the chat beside it</td>
</tr>
</table>

37 themes, 23 dark and 14 light, among them Tokyo Night, Catppuccin, Gruvbox and Nord. They colour the
whole app, with code and terminal. Add your own accent colour, one of eight moving backgrounds, other
fonts and sizes, and sharper or rounder corners. You can switch the movement off.

<table>
<tr>
<td width="33%"><img src="docs/screenshots/theme-tokyo.jpg" alt="The start screen in Tokyo Night, dark blue with slowly drifting colours."></td>
<td width="33%"><img src="docs/screenshots/theme-synthwave.jpg" alt="The start screen in Synthwave, purple with a striped sun over a pink grid."></td>
<td width="33%"><img src="docs/screenshots/theme-gruvbox.jpg" alt="The start screen in Gruvbox, dark brown with orange contour lines."></td>
</tr>
<tr>
<td align="center">Tokyo Night</td>
<td align="center">Synthwave</td>
<td align="center">Gruvbox</td>
</tr>
<tr>
<td width="33%"><img src="docs/screenshots/theme-phosphor.jpg" alt="The start screen in Phosphor, black with falling green light."></td>
<td width="33%"><img src="docs/screenshots/theme-midnight.jpg" alt="The start screen in Midnight, true black with stars."></td>
<td width="33%"><img src="docs/screenshots/theme-paper.jpg" alt="The start screen in Paper, a warm light theme with fine contour lines."></td>
</tr>
<tr>
<td align="center">Phosphor</td>
<td align="center">Midnight</td>
<td align="center">Paper</td>
</tr>
</table>

### And the rest

<details>
<summary><b>For your projects</b></summary>

<br>

- **Own copy.** Let a chat work in a separate copy of a Git project, on its own branch. Several agents
  can then work on one project without getting in each other's way. Take the changes over when you're
  happy.
- **Chats from the terminal.** Go on with a chat you started in Claude Code or Codex. The original stays as it is.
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
  a ready-made kit, for example for React and TypeScript or for office files. They work in Native mode too.
- **MCP servers**, on your computer or remote ones with a sign-in in the browser. Added once, they work
  with every model, also in Native mode and in chats that are already working.
- **Voice input.** Talk instead of typing. It runs on your computer, so nothing you say leaves it, and
  understands English, German and 23 more European languages.
- **Web search** through your model's provider, Brave, Tavily, Exa, Ollama or your own SearXNG.
- **Other coding agents** through the [Agent Client Protocol](https://agentclientprotocol.com), among
  them Gemini CLI, GitHub Copilot, OpenCode and goose. Add them under **Settings > Agents**.
- **Slash commands.** `/review`, `/later`, `/init`, `/compact`, `/context`, `/image`, `/export` and more. Your own
  commands and skills from `.claude` show up there too.

</details>

<details>
<summary><b>On your desktop</b></summary>

<br>

- Close the window while an agent works, and it goes on in the background. The tray icon shows which
  chats are working or need you.
- Notifications when a chat needs you or is done. On Linux and Windows you can allow or deny a short
  command right in the notification.
- The computer stays awake while an agent works, and for planned tasks if you want.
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
> ZOwnCode is at version 0.2.0. It's developed and used on Linux. The Windows version has barely been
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
| <kbd>Ctrl</kbd> <kbd>F</kbd> | Find in this chat, or in the open file |
| <kbd>Ctrl</kbd> <kbd>P</kbd> | Go to a file |
| <kbd>Ctrl</kbd> <kbd>O</kbd> | All projects |
| <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>O</kbd> | Open this chat in a new window |
| <kbd>Ctrl</kbd> <kbd>S</kbd> | Save the open file |
| <kbd>Ctrl</kbd> <kbd>B</kbd> / <kbd>Ctrl</kbd> <kbd>J</kbd> | Show or hide the chat list / the panels |
| <kbd>Ctrl</kbd> <kbd>1</kbd> to <kbd>8</kbd> | Changes, Terminal, Files, Editor, Plan, Limits, Run, Project editor |
| <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>L</kbd> | Next layout |
| <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>M</kbd> | Talk instead of typing |
| <kbd>Ctrl</kbd> <kbd>,</kbd> | Settings |
| <kbd>Shift</kbd> <kbd>Tab</kbd> | Next chat mode |
| <kbd>Enter</kbd> / <kbd>Shift</kbd> <kbd>Enter</kbd> | Send, also while it works / new line |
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
to the public agent list under Settings > Agents, and to the search service and MCP servers you set up. The
Tools widget asks npm and PyPI for the newest version of the servers you run from there.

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
  librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev libasound2-dev
```

Then:

```sh
git clone https://github.com/TheHolyOneZ/ZOwnCode.git
cd ZOwnCode
pnpm install
pnpm dev            # run it
pnpm tauri build    # build the packages for your system
```

The version you run this way is called ZOwnCode Dev. It works next to an installed ZOwnCode and starts with
a copy of its chats and settings, in its own data folder.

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
