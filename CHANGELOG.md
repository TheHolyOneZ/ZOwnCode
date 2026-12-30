# Changelog

## 0.2.0 (2026-12-30)

Point at your page and say what to change, let two models compete, plan tasks for the night, and answer an agent
from your phone. Plus several windows and room for a hundred projects.

### Point at it

- Open your running app in the new **Page** panel, press **Point at something** and click it. Type what should
  change, and the agent knows which part you mean, with its component and file where the page tells.
- Pick several things with Shift. Links to `localhost` in the chat and the terminal open in the panel too.
- Live updates of your dev server keep working, and the page keeps its logins and data.

### Two models, one task

- Press the button with the two columns on a new chat and choose up to four models. Each one works on the same task
  in its own copy of the project.
- See them side by side with their changes, time and tokens, tell all of them something at once, and keep the one you
  like. Its changes go into your project, the others are archived.

### Planned tasks

- Let agents start by themselves: every night, on some weekdays, every few hours, once, or as soon as your limit
  resets. Type `/later` in a chat, or open **Planned tasks** from the search.
- If a limit stops one, it goes on after the reset. If the computer was off, it starts later or is skipped, as you like.
- ZOwnCode has to be running for this. It waits in the background with its window closed.

### Your phone

- When an agent waits and you aren't at the computer, your phone rings, and you allow or deny right there. Short
  questions can be answered too. Set it up under Settings > Phone.
- It uses ntfy, a free app without an account, or your own ntfy server. It's off until you turn it on.
- Allow only appears when the phone shows everything that would happen.

### Chats and changes

- **What happened** (Ctrl+H) shows in one place what your agents finished in every project, and what needs you.
- Go on with chats from the terminal. ZOwnCode finds your Claude Code and Codex chats and opens them with everything
  that was said and done. The original stays as it is.
- Push your commits and open a pull request right after committing. The model can write the text. Nothing is ever
  pushed with force.
- Keep or undo each single change in a file, not only the whole file.

### Safer Full auto

- Turn on **Full auto stays in the project** in the approvals menu, and commands can only write in the project, in
  temporary folders and in the usual caches. It works on Linux and macOS, also for Claude Code and Codex in Native
  mode. You can add more folders under Settings > Behavior.

### In the editor

- Hold Ctrl and click a name to jump to where it's defined, or see where it's used. It works in every language by
  searching, and more exactly with the language tools you have installed.

### A calm sidebar

- The sidebar only shows the projects you're working with. After three days without use a project steps aside
  by itself, and it's back as soon as you open it. You choose how long, or keep all of them.
- The order never changes while you work, so everything stays where your hand expects it. Pin what should always
  be there.
- **All projects** (Ctrl+O) shows every project on one page, as names instead of boxes. The more you use one, the
  bigger it is. Start typing to find it, point at it for its last chats, or sort by name, folder or last use.
- Select many projects at once, also by drawing a frame around them, and pin, put away or remove them together.
- Add many folders in one go. Pick or drop a folder that holds your projects, and ZOwnCode finds them, however deep
  they are. You choose which ones to add.

### Several windows

- Open a chat, a project, a file or a panel in its own window: pull it out of the app, or right-click it.
- All windows are the same app. What you type, save, rename or change in one is there in the others, and so are
  messages that wait for their turn.
- A panel in its own window follows the chat in the main window, or stays with one chat. One click puts it back
  where it was.
- A project's window shows only that project.
- Windows that were open are there again after a restart.

### Two editors

- **Editor** is what you know: any file, from anywhere, and it stays the usual one. **New note** starts an empty page
  in ZOwnCode's own folder, for whatever you want to jot down.
- **Project editor** only has the files you opened in this chat. Every other chat keeps its own.

### Better

- The microphone is now next to Send, and says **Speak** when there's room.
- Choose the mode new chats start in under Settings > Behavior: Agent, Plan, Ask, Architect or Native. If a model can't
  do Native, that chat starts in Agent.
- Skills work in Native mode too. Claude Code, Codex and other agents get the skills you added to ZOwnCode, and none
  twice that they already have.

### Fixed

- The moving background stuttered while you scrolled fast through a chat. Now it glides to a stop and picks up again.
- Skills that only a kit switches on couldn't be loaded.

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
