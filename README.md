<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-light.svg">
    <img src="assets/logo.svg" alt="Pith" height="90">
  </picture>
</p>

<p align="center"><b>Note veloci e pulite per Ubuntu.</b><br>Apri con una scorciatoia, scrivi, chiudi. Le note sono file Markdown tuoi.</p>

## Perché Pith

Ogni nota è un file Markdown in `~/Notes`, quindi restano tue e leggibili da qualsiasi programma.

## Funzioni

- Layout a tre colonne: tag, lista note, editor.
- Editor Markdown con formattazione mentre scrivi e checklist cliccabili.
- Il titolo è la prima riga; il file prende il nome del titolo.
- Tag con `#parola`, note fissate in alto, cestino in `~/Notes/.trash`.
- Ricerca istantanea con `Ctrl+K`.
- Tema chiaro e scuro in base al sistema.

## Scorciatoie

| Tasti | Azione |
|---|---|
| `Ctrl+N` | Nuova nota |
| `Ctrl+K` | Cerca |
| `Ctrl+Shift+P` | Fissa / stacca |
| `Esc` | Nascondi la finestra |
| `Ctrl+Q` | Chiudi Pith |

## Nota rapida da qualsiasi app

Su Wayland le app non possono registrare scorciatoie globali. Si usa una scorciatoia di GNOME che lancia `pith --new`: l'app resta in background, quindi la finestra compare subito con una nota vuota.

```bash
P=/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/pith/
gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings "['$P']"
K=org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:$P
gsettings set $K name 'Pith: nuova nota'
gsettings set $K command "$HOME/.local/bin/pith --new"
gsettings set $K binding '<Control><Alt>n'
```

## Sviluppo

Serve Rust, Node con pnpm e le librerie di Tauri ([prerequisiti](https://tauri.app/start/prerequisites/#linux)).

```bash
pnpm install
pnpm tauri dev                 # app con ricarica automatica
pnpm tauri build --no-bundle   # binario in src-tauri/target/release/pith
```

`pnpm dev` apre solo l'interfaccia nel browser, con le note salvate in `localStorage`. Con `PITH_DIR=/percorso` l'app usa un'altra cartella al posto di `~/Notes`.

Stack: Tauri 2, SvelteKit (Svelte 5), CodeMirror 6.

## Licenza

[MIT](LICENSE)
