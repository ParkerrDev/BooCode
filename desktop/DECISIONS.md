# Desktop decisions

The original checkout had a README and icon. The desktop, terminal and shell share the Rust store for projects, history, prompt reuse, provider readings and preferences. Rune renders snapshots on Linux and macOS. The Omarchy palette follows the current theme on disk. Explicit dark, black and light choices override it.

## Workspace

The desktop and terminal save the same ordered list of up to four open thread IDs. A new split starts with an empty draft. Sending the first prompt creates a thread. Blank panes and unsent drafts stay local to the window. Opening a thread that is already visible focuses its pane. A narrow window uses tabs so the active prompt remains usable.

Each pane owns its input state. Delegating opens another pane linked to the parent thread. Editing a saved message uses a separate buffer. A close request protects unsent drafts and active runs. A folder or project switch preserves the draft for that project and thread.

## Runtime

Provider processes run on worker threads. Bounded channels and Rune wake notifications deliver partial output. A store read reconciles the final history. Provider limits and resets appear only when the provider reports them. Artificial Analysis runs on an explicit search. The application uses Rune's native renderer and does not embed a browser.

## Keyboard

Use Command in place of Control on macOS. Press F1 to see the shortcuts in the app.

| Action | Keys |
| --- | --- |
| Split, focus, maximize or restore | Ctrl+T, Ctrl+1 through Ctrl+4, Ctrl+M |
| Close the current pane, quit | Ctrl+W, Ctrl+Q |
| Start a thread, delegate to another provider | Ctrl+N, Ctrl+D |
| New project, toggle sidebar | Ctrl+O, Ctrl+B |
| Prompt catalog, settings, refresh | Ctrl+K, Ctrl+Comma, Ctrl+R |
| Send, insert a line break | Enter, Shift+Enter |
| Save a message edit, dismiss a panel | Ctrl+Enter, Esc |
