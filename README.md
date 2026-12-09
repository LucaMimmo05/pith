<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-light.svg">
    <img src="assets/logo.svg" alt="Pith" height="90">
  </picture>
</p>

<p align="center"><b>Quick, clean notes for Ubuntu and Windows.</b><br>Hit a shortcut, write, close. Your notes are plain Markdown files.</p>

<p align="center"><img src="assets/screenshot.png" alt="Pith: sidebar with tags, note list, and an editor showing a link, a checklist, an image and the tag suggestions" width="860"></p>

## Why Pith

Every note is a Markdown file in `~/Notes`, so your notes stay yours: readable by any program, easy to sync with Syncthing, Dropbox or git, and never locked into an app.

## Features

- Three-column layout: tags, note list, editor.
- Markdown that formats as you type: the symbols hide except on the line you are editing, and checklists are clickable.
- The first line is the title, and the file is named after it.
- `#tags` with autocomplete, pinned notes, and a trash folder at `~/Notes/.trash`.
- `[[Links]]` between notes: type `[[` to pick a note, `Ctrl+click` to open it (or create it).
- Paste or drop images; they are stored in `~/Notes/attachments`.
- Deep search with `Ctrl+K`: ranked results with highlighted snippets, typo tolerance, `"exact phrases"`, `-exclude` and `tag:name`. Opening a result highlights the match. Find in the open note with `Ctrl+F`.
- A small quick-capture window (`pith --new`): write, press `Esc`, done.
- Daily note (`Ctrl+D`), "Linked from" backlinks, and a list grouped by date (or sorted by title).
- Tables and syntax-coloured code blocks, bullet lists that continue as you type.
- Rename or merge a tag across all notes, optional automatic trash emptying, and start at login.
- Edits made by other programs show up on their own, so syncing the folder just works.
- Export a note as HTML or PDF (PDF on Linux only for now), and choose any folder for your notes.
- Version history: Pith keeps copies of each note in `~/Notes/.history`, and you can preview and restore any of them.
- A tray icon with quick access to Pith, a new quick note, and Quit.
- Right-click menus for the editor, notes and tags; light and dark theme, and three interface sizes.
- Small and fast: a ~6 MB native binary (Tauri), no Electron.

## A closer look

<p align="center"><img src="assets/demo-quick-note.gif" alt="The quick-capture window: type a note with a tag, and it is saved on its own" width="560"></p>
<p align="center"><sub>Quick capture (<code>pith --new</code>): write, press <code>Esc</code>, done.</sub></p>

<p align="center"><img src="assets/screenshot-search.png" alt="The Ctrl+K search finding two notes from a query with two typos, with the matches highlighted" width="860"></p>
<p align="center"><sub><code>Ctrl+K</code> searches every note and forgives typos.</sub></p>

<p align="center"><img src="assets/screenshot-history.png" alt="The version history dialog with three saved versions of a note and a Restore this version button" width="860"></p>
<p align="center"><sub>Every note keeps its earlier versions, and you can restore any of them.</sub></p>

## Install

Download the `.deb` from the [latest release](https://github.com/LucaMimmo05/pith/releases/latest):

```bash
sudo apt install ./pith_0.10.1_amd64.deb
```

Or [build it yourself](#development).

### Windows (pre-release)

Download the `-setup.exe` installer from the [releases page](https://github.com/LucaMimmo05/pith/releases) (or the `windows` workflow artifact). It is a pre-release with some limits:

- The installer is **not signed**, so Windows SmartScreen shows a warning: click **More info > Run anyway**.
- **No PDF export** yet (HTML and Markdown export work).
- **No global shortcut** yet: use the tray icon's **Quick note** (or `pith.exe --new`) to start a note from anywhere.
- If you sync the notes folder (Syncthing, OneDrive, Dropbox), the sync tool can briefly lock a file while Pith saves it.
- Notes live in `C:\Users\<you>\Notes` by default, and the settings in `%APPDATA%\pith`.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| `Ctrl+N` | New note |
| `Ctrl+K` | Search every note |
| `Ctrl+D` | Today's note |
| `Ctrl+Shift+P` | Pin / unpin |
| `Esc` | Hide the window |
| `Ctrl+Q` | Quit Pith |

## Quick note from any app

On Windows there is no global shortcut yet (a known limit): use the tray icon's **Quick note**.

On Wayland, apps cannot register global shortcuts. Instead, bind a GNOME shortcut to `pith --new`. Pith keeps running in the background (closing the window only hides it), so the window appears instantly with an empty note.

```bash
P=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/pith/
gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings "['$P']"
K=org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:$P
gsettings set $K name 'Pith: new note'
gsettings set $K command "pith --new"
gsettings set $K binding '<Control><Alt>n'
```

## Development

You need Rust, Node with pnpm, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
pnpm install
pnpm tauri dev                 # app with hot reload
pnpm tauri build --no-bundle   # binary in src-tauri/target/release/pith
pnpm tauri build --bundles deb # .deb package (Linux)
pnpm tauri build --bundles nsis # installer (Windows)
```

`pnpm dev` runs only the interface in a browser, with notes stored in `localStorage`. Set `PITH_DIR=/some/path` to use a different folder instead of `~/Notes`.

Stack: Tauri 2, SvelteKit (Svelte 5), CodeMirror 6.

## License

[MIT](LICENSE)
