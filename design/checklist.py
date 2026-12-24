"""What was asked for, by topic, with how it stands: (title, state, where or how).

State is done, part (some of it works), you (waits for an answer) or no.
"""

CHECKLIST = [
    ("Files agents leave", [
        ("Agents clean up after themselves", "done", "Each thread has its own scratch folder. It goes by itself."),
        ("See what is in the hidden folder", "done", "Three dots, Storage. Safe, look first, in use."),
        ("Threads without a project share no stash", "done", "They get their own folder too."),
        ("Clear the old mess", "done", "What is left waits under Look first, on the Storage page."),
    ]),
    ("Heavy load", [
        ("The chat stays connected", "done", "There is no server to lose. Tested with every core busy twice over."),
        ("Processor, memory and disk in a side panel", "done", "The pulse at the top right."),
        ("What each command uses, with Stop", "part", "Same panel. Works on Linux, not on the Mac yet."),
        ("Agents and builds give way to the app", "done", "They run at a lower priority."),
    ]),
    ("Agents know each other", [
        ("Who works, on what, in which project", "done", "Told at each prompt."),
        ("Builds, processes and system load", "done", "Agents can ask before they measure."),
        ("They reach out without asking you", "done", "Claude and Codex hear it while they work, others at their next prompt or BooCode tool."),
        ("A chat per project and one for all", "done", "Three dots, Agents' chat. Never in your threads."),
    ]),
    ("Prompts never get lost", [
        ("Every version you typed", "done", "The clock in the prompt, or Ctrl+Shift+H."),
        ("Merge two versions", "done", "Add single lines from any version."),
        ("Survives delete all, crash and shutdown", "done", "Kept for 14 days."),
        ("Refine button", "done", "The wand at the prompt's top right, or Ctrl+Shift+R."),
        ("Refine only a part", "done", "Select text, then Refine. It changes in place."),
        ("Your own style, learned", "done", "From your edits and a style text you can change."),
    ]),
    ("Extensions and marketplace", [
        ("Extensions, scripts, automations, routines", "done", "Settings, Extensions and Routines."),
        ("Change behavior and look", "done", "Hide parts, colors, buttons, panels, prompt filters."),
        ("Blink lights", "done", "Your keyboard blinked. Room lights are not tested."),
        ("Lights without OpenAir", "part", "Runs any command of yours. No Bluetooth of its own."),
        ("Marketplace", "done", "Extensions, skills, MCP servers, actions."),
        ("Agents know how to build all this", "done", "Three built-in skills."),
    ]),
    ("Actions, prompts and stash", [
        ("Run or add to the prompt in one click", "done", "Both buttons on every row."),
        ("Smaller catalog popup with an arrow to the page", "done", "Same arrow on actions and scores."),
        ("Stash opens large, with search", "done", "The expand button in the stash."),
        ("Goal that never pauses or gives up", "done", "Two switches on the goal."),
    ]),
    ("Models and scores", [
        ("Auto model", "done", "The switch in the model picker."),
        ("Opus 5.6 scores", "done", "In both charts."),
        ("Sideways leaderboard with the site's controls", "done", "Scores popup."),
        ("Both sites as they are, in the app", "done", "Their real pages, as tabs. No API keys."),
        ("Preset order by score, cost and limits", "done", "With a button to refresh it."),
        ("Reorder the fallback from the thread", "done", "Drag it. Accounts overlap."),
        ("Mine is now Custom", "done", ""),
    ]),
    ("Accounts and limits", [
        ("Accounts by provider, one add icon each", "done", ""),
        ("Codex and ChatGPT as one", "done", "One group in Providers."),
        ("Codex resets: alert and use", "done", "A line over the usage at the bottom left."),
        ("Claude resets", "part", "Claude tells only its own app. Use them there."),
        ("Red usage bars", "you", "A card under Decisions."),
        ("Sudo access, password once", "done", "Access button in the prompt. Can be the default."),
        ("elevate, mcp-lazy and mcp-sync built in", "done", ""),
    ]),
    ("Tasks and threads", [
        ("Task list for you and the agent", "done", "Shows by itself when the agent plans its work."),
        ("One place for threads without a project", "done", "No project. No dates."),
        ("See the shortcuts", "done", "Hold Ctrl."),
        ("Task list at the side", "done", "The card right of the chat. The list button hides it."),
        ("Panes number themselves", "done", "Top left is 1, also after a move."),
        ("Panes of different projects", "done", "Each shows its project in the project's color."),
        ("Room for long prompts", "done", "The corners button in the prompt, here and on the phone."),
        ("Pick an action without the mouse", "done", "Type !, a word, Enter."),
        ("History per project, with goals", "done", "The arrow in the Tasks popup."),
        ("Ctrl+Shift+F searches in the sidebar", "done", "No popup."),
        ("Experimental panel", "done", "The flask at the top right."),
    ]),
    ("On the phone", [
        ("Looks and works like T3 Code's app", "done", "Light and dark, same tabs, same chat."),
        ("Connect with a QR code", "done", "The devices button at the top right. Scan it in the app."),
        ("Several computers in one app", "done", "Scan each one. They sync with each other too."),
        ("Usage, tokens, pull requests, tasks", "done", ""),
        ("Pick the model, effort and account", "done", "Tap the model in the prompt."),
        ("Away from home", "done", "Through Tailscale."),
        ("Notifications", "no", "Apple allows them only through a paid developer account and a server."),
    ]),
    ("The whole app", [
        ("This page", "done", ""),
        ("Exactly like T3 Code", "you", "Every gap is a card under Decisions. Your picks decide."),
        ("What is new in T3 Code", "you", "Grouped under New in T3."),
        ("On the MacBook, linked", "done", ""),
        ("No tests with Claude or Codex", "done", "Only Google and a stand-in."),
    ]),
]
