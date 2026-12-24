# Changelog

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
