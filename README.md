# Edgelume

A floating taskbar for Windows 10 and 11, written in Rust.

- The first start switches to Edgelume and shows a welcome screen: pick the look in three steps and see it change on the bar, or skip it.
- `Edgelume.exe` opens the settings. Pick **Edgelume** or **Windows default** there.
- Hold a tile for 1 second to pick it up and move it. Pull it up and away to remove it.
- Right-click a tile or the bar for more.
- The toolbox copies text straight from the screen, picks colours and takes screenshots. It also has switches for the microphone, staying awake, dark mode and desktop icons. An orange or green dot means that an app uses the microphone or camera.
- Clipboard: the last 60 things you copied. Off until you turn it on in the panel or under Behaviour, then Win + V opens it too. It only lives in memory, pinned texts are stored encrypted.
- Shelf: drag files onto the bar and drag them out again somewhere else. The files stay where they are until then. Drop a file on an app to open it there.
- Notes: `call Sam at 6pm` or `tea in 5 min` also reminds you.
- Search understands `5 miles in km`, `15% of 80`, `timer 10`, `note buy milk`, `screenshot` and more.
- The Windows key opens the Start menu of the bar, on the screen where the mouse is. Turn that off under Behaviour.
- Alt + Tab shows live pictures of all windows. Arrows, mouse and Shift work too, Ctrl + Alt + Tab keeps it open. Can be turned off under Behaviour.
- Notifications: what your apps send shows up in the look of the bar, with replies, choices, buttons, pictures and progress. The Notifications widget keeps the ones you missed. Can be turned off under Behaviour, then the ones from Windows are back.
- Message badges: a red number on an app with new messages. It counts the notifications since you last had the app open, and the number chat apps like Discord or Telegram show in their title. A dot means the app wants something, but not how much. Can be turned off under Behaviour.
- Customize: change how everything looks, with a live picture of it. Every single corner of the bar, tiles, panels, previews, notifications, Alt + Tab and the settings window, icon shapes, sizes, gaps, borders, shadows, colours, fonts and animations. Undo (Ctrl + Z) takes a change back, the small arrow brings back what the theme says.
- Widget themes: 15 ready sets, almost 100 looks and 24 colours, or a colour of your own for each widget. Under Customize > Widgets, or right-click a widget and pick **Next style** or **Style and colours**.
- Looks: start from a ready style, roll a random one, keep your own, or copy a look as text and send it to somebody.
- If your wallpaper leaves black lines at the edge of the screen, a button at the top of Look makes it cover everything.
- Position: the bar and its tiles can sit left, in the middle or right. You find it at the end of Look.
- Answers in the search: type a question and the answer of Google AI, Google or Bing opens inside the search panel. Free, no account and no key. It is the real page of that service, so what you ask goes to them. It only answers when you press the Ask button, and under AI you can turn it off. AI can be wrong.
- AI usage: Claude and ChatGPT are read from Claude Code and Codex on this PC. Other services need your own key, it is stored encrypted and only works for your Windows account.
- Followers and apps: tiles for YouTube, Instagram, Twitch, X, Threads, Bluesky, Mastodon, GitHub, Roblox, Steam, Minecraft, Discord, Chess.com, Lichess, coins, currencies or any number from a web address. Add them in the settings. YouTube, Instagram, Twitch, X and Threads only answer with your own key.
- Steam: your installed games with their covers, one click to play.
- Search finds programs by their file name too, like `cmd`, `regedit` or `services.msc`.
- It starts with a sign-in task called Edgelume in the Windows Task Scheduler, so it is there before the slow startup programs. Picking **Windows default** removes the task.
- If the Windows taskbar ever stays hidden, run `Edgelume.exe --restore`.

Settings, notes and the list of files on the shelf are kept in `%LOCALAPPDATA%\Edgelume`. A `data` folder next to the program, from an older version, moves there by itself.

Build: `cargo build --release`

To share a build, keep your Windows user name out of it (PowerShell):

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = "-C", "target-feature=+crt-static", "--remap-path-prefix=$env:USERPROFILE=~" -join [char]31
cargo build --release
```

Updates: looks at the releases of this project on GitHub every 30 minutes and tells you when there is a newer one (About > Tell me about updates).

Weather: open-meteo.com. Fonts: Google Sans Flex and Google Sans, SIL Open Font License 1.1 (see `assets`). AI logos: lobe-icons, MIT License. Other logos: Simple Icons, CC0. All marks belong to their owners. Minecraft servers: mcsrvstat.us. Coin prices: Coinbase. Currencies: frankfurter.dev.
