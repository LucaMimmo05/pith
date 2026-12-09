import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export type Version = { time: number; preview: string; words: number };
export type AppInfo = { platform: string; version: string; home: string };
export type RawNote = { id: string; content: string; modified: number; pinned: boolean; origin?: string };

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

// ---- Browser fallback (only used by `pnpm dev` in a plain browser, for UI work) ----
const KEY = 'pith-mock-notes';
const load = (): RawNote[] => JSON.parse(localStorage.getItem(KEY) ?? '[]');
const store = (n: RawNote[]) => localStorage.setItem(KEY, JSON.stringify(n));
const TRASH = 'pith-mock-trash';
const loadTrash = (): RawNote[] => JSON.parse(localStorage.getItem(TRASH) ?? '[]');
const now = () => Math.floor(Date.now() / 1000);

const histories = (): Record<string, { time: number; text: string }[]> =>
	JSON.parse(localStorage.getItem('pith-mock-hist') ?? '{}');

const splitId = (id: string): [string, string] => {
	const i = id.lastIndexOf('/');
	return i < 0 ? ['', id] : [id.slice(0, i), id.slice(i + 1)];
};
const join = (folder: string, name: string) => (folder ? `${folder}/${name}` : name);
const storedFolders = (): string[] => JSON.parse(localStorage.getItem('pith-mock-folders') ?? '[]');
const saveFolders = (f: string[]) => localStorage.setItem('pith-mock-folders', JSON.stringify(f));
/** Folders made on purpose, plus every folder that holds a note. */
const mockFolders = (): string[] => {
	const all = new Set(storedFolders());
	for (const n of load()) {
		const parts = n.id.split('/').slice(0, -1);
		for (let i = 1; i <= parts.length; i++) all.add(parts.slice(0, i).join('/'));
	}
	return [...all].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
};

const mock = {
	async list_notes(): Promise<RawNote[]> {
		return load().sort((a, b) => b.modified - a.modified);
	},
	async create_note({ folder }: { folder?: string | null } = {}): Promise<RawNote> {
		const all = load();
		const f = folder ?? '';
		let id = join(f, 'New note');
		for (let n = 2; all.some((x) => x.id === id); n++) id = join(f, `New note ${n}`);
		const note = { id, content: '', modified: now(), pinned: false };
		store([...all, note]);
		return note;
	},
	async save_note({ id, content }: { id: string; content: string }): Promise<string> {
		const all = load();
		const note = all.find((n) => n.id === id);
		if (!note) return id;
		note.content = content;
		note.modified = now();
		const first = content.split('\n').find((l) => l.trim()) ?? '';
		const title = first.replace(/^#+\s*/, '').trim().slice(0, 60) || 'New note';
		const [folder, name] = splitId(id);
		if (name.replace(/ \d+$/, '') !== title) {
			let next = join(folder, title);
			for (let n = 2; all.some((x) => x.id === next); n++) next = join(folder, `${title} ${n}`);
			note.id = next;
		}
		store(all);
		return note.id;
	},
	async delete_note({ id }: { id: string }) {
		const all = load();
		const found = all.find((n) => n.id === id);
		const [origin, name] = splitId(id);
		const gone = found && { ...found, id: name, origin };
		if (gone) localStorage.setItem(TRASH, JSON.stringify([gone, ...loadTrash()]));
		store(all.filter((n) => n.id !== id));
	},
	async list_trash(): Promise<RawNote[]> {
		return loadTrash();
	},
	async restore_note({ id }: { id: string }): Promise<string> {
		const gone = loadTrash().find((n) => n.id === id);
		if (!gone) return id;
		const all = load();
		const folder = gone.origin && mockFolders().includes(gone.origin) ? gone.origin : '';
		let next = join(folder, id);
		for (let n = 2; all.some((x) => x.id === next); n++) next = join(folder, `${id} ${n}`);
		store([...all, { id: next, content: gone.content, modified: gone.modified, pinned: false }]);
		localStorage.setItem(TRASH, JSON.stringify(loadTrash().filter((n) => n.id !== id)));
		return next;
	},
	async purge_note({ id }: { id: string }) {
		localStorage.setItem(TRASH, JSON.stringify(loadTrash().filter((n) => n.id !== id)));
	},
	async note_file_path({ id }: { id: string }): Promise<string> {
		return `~/Notes/${id}.md`;
	},
	async discard_note({ id }: { id: string }) {
		store(load().filter((n) => !(n.id === id && !n.content.trim())));
	},
	async set_pinned({ id, pinned }: { id: string; pinned: boolean }) {
		const all = load();
		const note = all.find((n) => n.id === id);
		if (note) note.pinned = pinned;
		store(all);
	},
	async get_notes_dir(): Promise<string> {
		return localStorage.getItem('pith-mock-dir') ?? '/home/you/Notes';
	},
	async set_notes_dir({ path }: { path: string }): Promise<string> {
		if (!path.startsWith('/') && !path.startsWith('~')) throw 'Use a full path, like /home/you/Notes';
		localStorage.setItem('pith-mock-dir', path);
		return path;
	},
	async save_attachment({ data, ext }: { data: string; ext: string }): Promise<string> {
		const all = JSON.parse(localStorage.getItem('pith-mock-att') ?? '{}');
		const name = `attachments/image-${Date.now()}.${ext}`;
		all[name] = `data:image/${ext};base64,${data}`;
		localStorage.setItem('pith-mock-att', JSON.stringify(all));
		return name;
	},
	async read_attachment({ path }: { path: string }): Promise<string> {
		const url = JSON.parse(localStorage.getItem('pith-mock-att') ?? '{}')[path];
		if (!url) throw 'missing';
		return url;
	},
	async export_note({ name, ext }: { name: string; ext: string; content: string }): Promise<string> {
		return `/home/you/Downloads/${name}.${ext}`;
	},
	async export_pdf({ name }: { name: string }): Promise<string> {
		window.print();
		return `/home/you/Downloads/${name}.pdf`;
	},
	async purge_old_trash({ days }: { days: number }): Promise<number> {
		void days;
		return 0;
	},
	async list_versions({ id }: { id: string }): Promise<Version[]> {
		return histories()[id]?.map((v) => ({ time: v.time, preview: v.text.split('\n').find((l) => l.trim()) ?? '', words: v.text.split(/\s+/).filter(Boolean).length })) ?? [];
	},
	async read_version({ id, time }: { id: string; time: number }): Promise<string> {
		return histories()[id]?.find((v) => v.time === time)?.text ?? '';
	},
	async snapshot_note({ id }: { id: string }) {
		const text = load().find((n) => n.id === id)?.content;
		if (!text?.trim()) return;
		const all = histories();
		const list = (all[id] ??= []);
		if (list[0]?.text !== text) list.unshift({ time: now(), text });
		localStorage.setItem('pith-mock-hist', JSON.stringify(all));
	},
	async list_folders(): Promise<string[]> {
		return mockFolders();
	},
	async create_folder({ path }: { path: string }) {
		saveFolders([...new Set([...storedFolders(), path])]);
	},
	async rename_folder({ from, to }: { from: string; to: string }) {
		if (to === from || to.startsWith(from + '/')) throw 'a folder cannot go inside itself';
		if (mockFolders().includes(to)) throw 'a folder with that name already exists';
		const re = (x: string) => (x === from || x.startsWith(from + '/') ? to + x.slice(from.length) : x);
		store(load().map((n) => ({ ...n, id: re(n.id) })));
		saveFolders(storedFolders().map(re));
	},
	async delete_folder({ path }: { path: string }) {
		if (load().some((n) => n.id.startsWith(path + '/')) || mockFolders().some((f) => f.startsWith(path + '/'))) throw 'The folder is not empty';
		saveFolders(storedFolders().filter((f) => f !== path));
	},
	async move_note({ id, folder }: { id: string; folder: string }): Promise<string> {
		const all = load();
		const note = all.find((n) => n.id === id);
		const [current, name] = splitId(id);
		if (!note || current === folder) return id;
		let next = join(folder, name);
		for (let n = 2; all.some((x) => x.id === next); n++) next = join(folder, `${name} ${n}`);
		note.id = next;
		if (folder) saveFolders([...new Set([...storedFolders(), folder])]);
		store(all);
		return next;
	},
	async set_zoom({ factor }: { factor: number }) {
		void factor;
	},
	async pick_folder(): Promise<string | null> {
		return window.prompt('Folder (browser preview only)', '/home/you/Notes');
	},
	async get_autostart(): Promise<boolean> {
		return localStorage.getItem('pith-mock-autostart') === '1';
	},
	async set_autostart({ on }: { on: boolean }) {
		localStorage.setItem('pith-mock-autostart', on ? '1' : '0');
	},
	async app_info(): Promise<AppInfo> {
		return { platform: 'linux', version: '0.9.0', home: '/home/you' };
	},
	async open_notes_dir() {},
	async open_releases() {},
	async hide_window() {},
	async quit_app() {}
};

type Cmd = keyof typeof mock;
function call<T>(cmd: Cmd, args?: Record<string, unknown>): Promise<T> {
	if (inTauri) return invoke<T>(cmd, args);
	return (mock[cmd] as (a?: never) => Promise<T>)(args as never);
}

export const api = {
	list: () => call<RawNote[]>('list_notes'),
	create: (folder?: string | null) => call<RawNote>('create_note', { folder: folder ?? null }),
	save: (id: string, content: string) => call<string>('save_note', { id, content }),
	remove: (id: string) => call<void>('delete_note', { id }),
	discard: (id: string) => call<void>('discard_note', { id }),
	trash: () => call<RawNote[]>('list_trash'),
	restore: (id: string) => call<string>('restore_note', { id }),
	purge: (id: string) => call<void>('purge_note', { id }),
	path: (id: string) => call<string>('note_file_path', { id }),
	pin: (id: string, pinned: boolean) => call<void>('set_pinned', { id, pinned }),
	folders: () => call<string[]>('list_folders'),
	createFolder: (path: string) => call<void>('create_folder', { path }),
	renameFolder: (from: string, to: string) => call<void>('rename_folder', { from, to }),
	deleteFolder: (path: string) => call<void>('delete_folder', { path }),
	moveNote: (id: string, folder: string) => call<string>('move_note', { id, folder }),
	notesDir: () => call<string>('get_notes_dir'),
	setNotesDir: (path: string) => call<string>('set_notes_dir', { path }),
	attach: (data: string, ext: string) => call<string>('save_attachment', { data, ext }),
	attachment: (path: string) => call<string>('read_attachment', { path }),
	exportNote: (name: string, ext: string, content: string) => call<string>('export_note', { name, ext, content }),
	exportPdf: (name: string) => call<string>('export_pdf', { name }),
	purgeOldTrash: (days: number) => call<number>('purge_old_trash', { days }),
	versions: (id: string) => call<Version[]>('list_versions', { id }),
	version: (id: string, time: number) => call<string>('read_version', { id, time }),
	snapshot: (id: string) => call<void>('snapshot_note', { id }),
	setZoom: (factor: number) => call<void>('set_zoom', { factor }),
	pickFolder: () => call<string | null>('pick_folder'),
	autostart: () => call<boolean>('get_autostart'),
	setAutostart: (on: boolean) => call<void>('set_autostart', { on }),
	appInfo: () => call<AppInfo>('app_info'),
	openFolder: () => call<void>('open_notes_dir'),
	openReleases: () => call<void>('open_releases'),
	hide: () => call<void>('hide_window'),
	quit: () => call<void>('quit_app'),
	on: async (event: string, handler: () => void): Promise<() => void> =>
		inTauri ? listen(event, handler) : () => {}
};
