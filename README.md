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
- Instant search across notes with `Ctrl+K`, and find in the open note with `Ctrl+F`.
- Edits made by other programs show up on their own, so syncing the folder just works.
- Export a note as HTML or PDF, and choose any folder for your notes.
- Light and dark theme, following your system.
- Small and fast: a ~6 MB native binary (Tauri), no Electron.

## Install

Download the `.deb` from the [latest release](https://github.com/LucaMimmo05/pith/releases/latest):

```bash
sudo apt install ./pith_0.6.0_amd64.deb
```

Or [build it yourself](#development).

## Keyboard shortcuts

| Keys | Action |
|---|---|
| `Ctrl+N` | New note |
| `Ctrl+K` | Search |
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
