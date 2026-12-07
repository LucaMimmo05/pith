import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export type RawNote = { id: string; content: string; modified: number; pinned: boolean };

const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

// ---- Browser fallback (only used by `pnpm dev` in a plain browser, for UI work) ----
const KEY = 'pith-mock-notes';
const load = (): RawNote[] => JSON.parse(localStorage.getItem(KEY) ?? '[]');
const store = (n: RawNote[]) => localStorage.setItem(KEY, JSON.stringify(n));
const now = () => Math.floor(Date.now() / 1000);

const mock = {
	async list_notes(): Promise<RawNote[]> {
		return load().sort((a, b) => b.modified - a.modified);
	},
	async create_note(): Promise<RawNote> {
		const all = load();
		let id = 'Nuova nota';
		for (let n = 2; all.some((x) => x.id === id); n++) id = `Nuova nota ${n}`;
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
		const title = first.replace(/^#+\s*/, '').trim().slice(0, 60) || 'Nuova nota';
		if (id.replace(/ \d+$/, '') !== title) {
			let next = title;
			for (let n = 2; all.some((x) => x.id === next); n++) next = `${title} ${n}`;
			note.id = next;
		}
		store(all);
		return note.id;
	},
	async delete_note({ id }: { id: string }) {
		store(load().filter((n) => n.id !== id));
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
	async launched_with_new() {
		return false;
	},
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
	create: () => call<RawNote>('create_note'),
	save: (id: string, content: string) => call<string>('save_note', { id, content }),
	remove: (id: string) => call<void>('delete_note', { id }),
	discard: (id: string) => call<void>('discard_note', { id }),
	pin: (id: string, pinned: boolean) => call<void>('set_pinned', { id, pinned }),
	launchedWithNew: () => call<boolean>('launched_with_new'),
	hide: () => call<void>('hide_window'),
	quit: () => call<void>('quit_app'),
	on: async (event: string, handler: () => void): Promise<() => void> =>
		inTauri ? listen(event, handler) : () => {}
};
