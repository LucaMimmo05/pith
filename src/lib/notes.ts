export type Note = {
	uid: number;
	id: string;
	content: string;
	modified: number;
	pinned: boolean;
};

/** A note's id is its path without `.md`: `Groceries`, or `Work/Clients/Quote` inside folders. */
export const folderOf = (id: string) => (id.includes('/') ? id.slice(0, id.lastIndexOf('/')) : '');
export const nameOf = (id: string) => id.slice(id.lastIndexOf('/') + 1);
/** True when `folder` is `of` or sits somewhere inside it. */
export const inFolder = (folder: string, of: string) => folder === of || folder.startsWith(of + '/');

export type Meta = { title: string; preview: string; tags: string[] };

const stripMarks = (s: string) =>
	s
		.replace(/^\s*(#{1,6}\s+|[-*+]\s+(\[[ xX]\]\s+)?|>\s+|\d+\.\s+)/, '')
		.replace(/!\[[^\]]*\]\([^)]*\)/g, '') // pasted images
		.replace(/\[\[([^\]]+)\]\]/g, '$1') // [[links]]
		.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1') // [text](url)
		.replace(/[*_`~]/g, '')
		.trim();

export function parse(content: string): Meta {
	const lines = content.split('\n').filter((l) => l.trim());
	const title = stripMarks(lines[0] ?? '') || 'New note';
	// the tags are already shown under the preview, so they are left out of the text
	const noTags = (s: string) => s.replace(/(^|\s)#[\p{L}\p{N}_-]+/gu, '$1').replace(/\s{2,}/g, ' ').trim();
	const preview = lines.slice(1).map(stripMarks).map(noTags).filter(Boolean).join(' ').slice(0, 120);
	const tags = new Set<string>();
	for (const m of content.matchAll(/(?:^|\s)#([\p{L}\p{N}_-]+)/gu)) tags.add(m[1].toLowerCase());
	return { title, preview, tags: [...tags] };
}

const dayMs = 86_400_000;

export function formatDate(secs: number, nowMs = Date.now()): string {
	const d = new Date(secs * 1000);
	const startOfToday = new Date(nowMs).setHours(0, 0, 0, 0);
	const diff = Math.floor((startOfToday - new Date(d).setHours(0, 0, 0, 0)) / dayMs);
	if (diff <= 0) return d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
	if (diff === 1) return 'Yesterday';
	if (diff < 7) return d.toLocaleDateString('en-GB', { weekday: 'long' });
	return d.toLocaleDateString('en-GB', { day: '2-digit', month: '2-digit', year: '2-digit' });
}

/** Every word of the query must appear; title hits rank first. */
export function search(notes: Note[], query: string, limit = 30): Note[] {
	const words = query.toLowerCase().split(/\s+/).filter(Boolean);
	if (!words.length) return notes.slice(0, limit);
	const scored: [number, Note][] = [];
	for (const n of notes) {
		const title = parse(n.content).title.toLowerCase();
		const body = n.content.toLowerCase();
		if (!words.every((w) => body.includes(w) || title.includes(w))) continue;
		scored.push([words.every((w) => title.includes(w)) ? 0 : 1, n]);
	}
	return scored.sort((a, b) => a[0] - b[0] || b[1].modified - a[1].modified).slice(0, limit).map(([, n]) => n);
}

export function snippet(content: string, query: string): string {
	const first = query.toLowerCase().split(/\s+/).filter(Boolean)[0];
	const flat = content.replace(/\s+/g, ' ');
	const i = first ? flat.toLowerCase().indexOf(first) : -1;
	if (i < 0) return parse(content).preview;
	return (i > 30 ? '…' : '') + flat.slice(Math.max(0, i - 30), i + 90);
}

// A stable colour for each tag, picked from a quiet palette that never uses the accent yellow.
const tagColours = ['#8fc467', '#6fa7e8', '#b7a2e6', '#e58f6a', '#5fbfb3', '#e287b2'];

export function tagColour(tag: string | undefined): string {
	if (!tag) return 'var(--faint)';
	let h = 0;
	for (const ch of tag) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
	return tagColours[h % tagColours.length];
}
