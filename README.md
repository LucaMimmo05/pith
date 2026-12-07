<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-light.svg">
    <img src="assets/logo.svg" alt="Pith" height="90">
  </picture>
</p>

<p align="center"><b>Quick, clean notes for Ubuntu.</b><br>Hit a shortcut, write, close. Your notes are plain Markdown files.</p>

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
- Export a note as HTML or PDF, and choose any folder for your notes.
- Version history: Pith keeps copies of each note in `~/Notes/.history`, and you can preview and restore any of them.
- A tray icon with quick access to Pith, a new quick note, and Quit.
- Right-click menus for the editor, notes and tags; light and dark theme, and three interface sizes.
- Small and fast: a ~6 MB native binary (Tauri), no Electron.

## Install

Download the `.deb` from the [latest release](https://github.com/LucaMimmo05/pith/releases/latest):

```bash
sudo apt install ./pith_0.8.0_amd64.deb
```

Or [build it yourself](#development).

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

You need Rust, Node with pnpm, and the [Tauri prerequisites for Linux](https://tauri.app/start/prerequisites/#linux).

```bash
pnpm install
pnpm tauri dev                 # app with hot reload
pnpm tauri build --no-bundle   # binary in src-tauri/target/release/pith
pnpm tauri build --bundles deb # .deb package
```

`pnpm dev` runs only the interface in a browser, with notes stored in `localStorage`. Set `PITH_DIR=/some/path` to use a different folder instead of `~/Notes`.

Stack: Tauri 2, SvelteKit (Svelte 5), CodeMirror 6.

## License

[MIT](LICENSE)
