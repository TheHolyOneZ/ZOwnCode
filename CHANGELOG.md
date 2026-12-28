# Changelog

## 0.1.3 (2026-12-29)

Build your own layout with widgets, see what you really used and what it would have cost, talk instead of
typing, and limits that really switch by themselves.

### New

- Voice input. Press the microphone in the message box, or Ctrl+Shift+M, and talk. The text appears when
  you pause. It runs on your computer, works with every model, and understands English, German and 23 more
  European languages. It needs one download of about 710 MB.
- Drag files in the file tree to move them, drag files from your computer into a folder, and drag them out
  into other apps. Nothing is overwritten without asking, and a move can be undone.
- Music and videos play next to the chat: mp3, mp4, mkv, wav, flac, webm and more. With ffmpeg installed,
  formats that can't be played directly are converted.

### Build your own layout

- Open the layout menu in the title bar and press **Build your own**. Start empty or from any layout, then
  click or drag panels and widgets to the left, the right or below the chat. Nothing changes until you save.
- Seven widgets are ready to use: Tools, Usage, Chat usage, Work time, Accounts, Chats and Clock.
- **Chat usage** shows how full the context of a chat is and what each reply used, and which of your chats use
  the most.
- **Work time** shows how long your agents worked, by day and by project. Chats that ran side by side are
  counted for each, and once on the clock.
- **Tools** keeps an eye on your MCP servers: which ones are active, which version they have, if there's a
  newer one, when they last changed and what was new, and when they were last used. One click updates or
  restarts them.
- Make your own widgets: a note, what a command prints, repeated as often as you like, or a page from your
  own computer such as localhost:3000.

### Usage that is really right

- Usage has its own place in the sidebar now, with what you used today. Before, it was only in the search.
- Usage now reads the logs that Claude Code, Codex and Gemini CLI keep themselves. It counts everything you
  do with them, also in the terminal and before you had ZOwnCode, for each of your accounts. Days whose logs
  Claude has already deleted are filled up from its own totals.
- See what all of it would have cost with an API key: by day, by model, by account, and what the money would
  have gone to. Cache, long prompts and web searches are priced like the real thing.
- Each reply and each chat shows its cost too. With a plan this is only for the curious, it isn't a bill.
- A calendar shows on which days you worked, and how many in a row. Work time is there as well, for Claude Code
  and Codex also from the terminal.

### Tools in every mode

- The servers under Settings > Tools now work in Native mode too, with Claude, Codex and other agents.
  They don't have to be added to Claude Code or Codex any more.
- Tools are always up to date. A new or changed server reaches chats that are already working, and a server
  whose files changed is started again.

### Fixed

- A limit in the middle of a task was often not noticed, so the chat just stopped until you pressed
  Continue. Now the next account in your list goes on right away.
- The chat jumped up and down at the end while an agent worked in a tall window.
- The chat didn't always follow to the end, for example after opening and closing a step.
- Links open in your browser again. Right-click copies them.
- Code that a command writes outside the project is shown in the chat. Changes only lists the project.
- The buttons in the message box no longer overlap when there's little room.

## 0.1.2 (2026-12-26)

The app stays quick while chats are working, and Claude's own questions and plans work in Native mode.

### Faster

- The app no longer stalls while several chats work. Every step used to send the whole reply to the
  window again, and all of it was drawn again.
- Long chats open much faster. Only the part you look at is drawn, and the rest follows as you scroll up.
- Long outputs, big changes and images are loaded when you open them.
- A terminal stays as it is when you switch to another chat or panel, so it's there at once when you come
  back.
- Typing, settings, the chat list and the way from the terminal to the chat and back react faster.
- Code gets its colours in the background, so it never holds up the rest.
- The moving backgrounds need less power, and slow down while the app is busy.

### Claude in Native mode

- Questions from Claude show up as a card. Pick an answer, or write your own in the message box. Before,
  Claude was told that you hadn't answered.
- Plans from Claude show up in the chat and under Plan. Start building there, or say what should change.

### Fixed

- A terminal that shows up by itself no longer takes the keyboard while you write a message.
- Code could keep the wrong colours when the app was busy.

## 0.1.1 (2026-12-24)

A file editor, a live view for web pages, a terminal that works, and a lot more ways to arrange and colour
the app. Chats, accounts and settings carry over.

### Fixed

- The terminal in the installed app had no colours, no cursor, and text you selected wasn't marked. The
  app blocked its own styles.
- Claude in Native mode never came back after it had started something in the background, and the next
  message got no answer. It now watches it and goes on by itself. In Agent mode every model does.
- "Carry on with" and "Try again" after a limit deleted the reply so far. The next account now goes on from
  there, with everything still in the chat.
- Settings > Limits didn't say when nobody in the list could take over. Now it does, and "As listed" uses
  several accounts of the same service in your order.
- Rows and menus lit up late when the mouse was quick. They now do it at once.
- Switched-off toggles in the settings were hard to see.
- `pnpm dev` closed again right away when ZOwnCode was already open. The development version now has its
  own name and data and starts with a copy of your chats.

### Files and pages

- An editor next to the chat, for any folder on the computer. It has a file tree, tabs, search in names and
  text, replace, and a preview for Markdown and images. It never overwrites a newer version of a file
  without asking.
- A live view for HTML files, next to the code or on its own. CSS, JavaScript and links work as on a web
  server, and the page follows while you type. It has a console, a phone and a tablet width, and opens a
  dev server that already runs.
- File names in a reply open the file.
- The code that was changed is shown in the chat, also when a command did it.
- Search in Changes, by file name and by changed code.

### Chat

- A message you write while the agent works goes in after the current step, with every model. It can also
  wait until everything is done.

### Terminal

- Copy and paste with Ctrl+C and Ctrl+V, a right-click menu, search, split, zoom and names for the tabs.
- Ctrl+click opens links and files, at the right line.
- Settings > Terminal has colours, font, cursor and keys.

### Look

- Twelve layouts, with panels on the left, on the right and below the chat. Drag a panel's tab to move it,
  and save your own layouts.
- 37 themes for the whole app, with code and terminal, and any accent colour.
- Five more moving backgrounds, and settings for fonts, sizes and corners.
- Every line between two parts can be dragged. A double-click brings back the usual size.
- The message box fits into narrow chats.
- Version 0.1.1.

## 0.1.0 (2026-12-22)

The first public version.

- Code with Claude, GPT, Gemini and many other services, through a Claude or ChatGPT plan, an API key or
  another coding agent such as Gemini CLI.
- A store for models that run on your own computer. It shows what fits your graphics card and installs the
  engine too.
- The agent edits files and runs commands, and asks first as often as you want. Every change can be seen
  and undone, also after a command.
- Plan, Ask, Architect and Native mode, and workflows with several steps.
- See what is left of your plan and when it resets. Another account or model can carry on after a limit,
  if you turn that on.
- Images and short videos, from a chat of their own or while you work on a project.
- Memories, skills, MCP servers, web search and helpers.
- A chat can work in its own copy of a Git project, and you can commit from the app.
- Tray icon, notifications, a global shortcut and the `zowncode` command.
- For Linux, Windows and macOS.
