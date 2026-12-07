import { parse, type Note } from './notes';

/**
 * Deep search across all notes.
 *   words            every word must be found (typos tolerated for longer words)
 *   "a phrase"       the exact phrase
 *   -word            leave out notes containing it
 *   tag:name         only notes with that tag (also #name)
 */
export type Query = { terms: string[]; phrases: string[]; exclude: string[]; tags: string[] };

export type Segment = { text: string; hit: boolean };

export type Hit = {
	note: Note;
	score: number;
	title: Segment[];
	lines: Segment[][];
	/** The text to look for inside the note once it is open. */
	find: string;
};

/** Lowercase, without accents, one code point in for one out so offsets still line up. */
export function norm(s: string): string {
	let out = '';
	for (const ch of s) {
		const base = ch.normalize('NFD');
		const first = String.fromCodePoint(base.codePointAt(0)!);
		out += first.toLowerCase();
	}
	return out;
}

export function parseQuery(raw: string): Query {
	const q: Query = { terms: [], phrases: [], exclude: [], tags: [] };
	for (const m of raw.matchAll(/(-?)"([^"]+)"|(\S+)/g)) {
		if (m[2] !== undefined) {
			const text = norm(m[2].trim());
			if (!text) continue;
			(m[1] ? q.exclude : q.phrases).push(text);
			continue;
		}
		let w = m[3];
		const minus = w.startsWith('-') && w.length > 1;
		if (minus) w = w.slice(1);
		const tag = /^(?:tag:|#)(.+)$/i.exec(w);
		if (tag && !minus) {
			q.tags.push(norm(tag[1]));
			continue;
		}
		const word = norm(w);
		if (!word) continue;
		(minus ? q.exclude : q.terms).push(word);
	}
	return q;
}

export const isEmptyQuery = (q: Query) => !q.terms.length && !q.phrases.length && !q.tags.length;

/** Edit distance where swapping two neighbouring letters counts as one typo; gives up past `max`. */
function levenshtein(a: string, b: string, max: number): number {
	if (Math.abs(a.length - b.length) > max) return max + 1;
	let older: number[] = [];
	let prev = Array.from({ length: b.length + 1 }, (_, i) => i);
	for (let i = 1; i <= a.length; i++) {
		const cur = [i];
		let low = i;
		for (let j = 1; j <= b.length; j++) {
			let v = Math.min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
			if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) v = Math.min(v, older[j - 2] + 1);
			cur[j] = v;
			if (v < low) low = v;
		}
		if (low > max) return max + 1;
		older = prev;
		prev = cur;
	}
	return prev[b.length];
}

const maxTypos = (len: number) => (len >= 8 ? 2 : len >= 5 ? 1 : 0);
const wordRe = /[\p{L}\p{N}_]+/gu;

/** Ranges (in the normalised text) where a term matches: as written, or as a close misspelling. */
function termRanges(text: string, term: string): { from: number; to: number; exact: boolean }[] {
	const out: { from: number; to: number; exact: boolean }[] = [];
	for (let i = text.indexOf(term); i >= 0; i = text.indexOf(term, i + term.length)) {
		out.push({ from: i, to: i + term.length, exact: true });
	}
	const typos = maxTypos(term.length);
	if (typos) {
		for (const m of text.matchAll(wordRe)) {
			const w = m[0];
			if (w === term || w.includes(term)) continue;
			if (levenshtein(term, w, typos) <= typos) out.push({ from: m.index!, to: m.index! + w.length, exact: false });
		}
	}
	return out;
}

function segments(original: string, ranges: { from: number; to: number }[]): Segment[] {
	const sorted = [...ranges].sort((a, b) => a.from - b.from);
	const out: Segment[] = [];
	let at = 0;
	for (const r of sorted) {
		if (r.from < at) {
			if (r.to > at) {
				// overlapping: extend the previous highlight
				out[out.length - 1].text += original.slice(at, r.to);
				at = r.to;
			}
			continue;
		}
		if (r.from > at) out.push({ text: original.slice(at, r.from), hit: false });
		out.push({ text: original.slice(r.from, r.to), hit: true });
		at = r.to;
	}
	if (at < original.length) out.push({ text: original.slice(at), hit: false });
	return out;
}

function lineRanges(line: string, q: Query): { from: number; to: number }[] {
	const out: { from: number; to: number }[] = [];
	for (const p of q.phrases) for (const r of termRanges(line, p).filter((r) => r.exact)) out.push(r);
	for (const t of q.terms) for (const r of termRanges(line, t)) out.push(r);
	return out;
}

/** A line cut down to a window around its first match. */
function excerpt(line: string, ranges: { from: number; to: number }[]): Segment[] {
	const first = Math.min(...ranges.map((r) => r.from));
	const start = Math.max(0, first - 42);
	const end = Math.min(line.length, first + 90);
	const shown = line.slice(start, end);
	const segs = segments(
		shown,
		ranges.filter((r) => r.to > start && r.from < end).map((r) => ({ from: Math.max(r.from, start) - start, to: Math.min(r.to, end) - start }))
	);
	if (start > 0) segs.unshift({ text: '…', hit: false });
	if (end < line.length) segs.push({ text: '…', hit: false });
	return segs;
}

const stripLine = (l: string) =>
	l
		.replace(/^\s*(#{1,6}\s+|[-*+]\s+(\[[ xX]\]\s+)?|>\s+|\d+\.\s+)/, '')
		.replace(/!\[[^\]]*\]\([^)]*\)/g, '')
		.replace(/\[\[([^\]]+)\]\]/g, '$1')
		.trim();

export function omniSearch(notes: Note[], raw: string, limit = 40, nowSecs = Date.now() / 1000): Hit[] {
	const q = parseQuery(raw);
	if (isEmptyQuery(q)) return [];
	const hits: Hit[] = [];
	for (const note of notes) {
		const meta = parse(note.content);
		const tags = meta.tags.map(norm);
		if (!q.tags.every((t) => tags.some((x) => x === t || x.startsWith(t)))) continue;
		const full = norm(note.content);
		if (q.exclude.some((e) => full.includes(e))) continue;
		const title = norm(meta.title);

		let score = 0;
		let ok = true;
		for (const p of q.phrases) {
			if (!full.includes(p)) {
				ok = false;
				break;
			}
			score += title.includes(p) ? 120 : 45;
		}
		if (!ok) continue;
		for (const t of q.terms) {
			const inBody = termRanges(full, t);
			if (!inBody.length) {
				ok = false;
				break;
			}
			const exactBody = inBody.filter((r) => r.exact).length;
			score += Math.min(exactBody, 5) * 4 + (exactBody ? 0 : 3);
			const inTitle = termRanges(title, t);
			if (inTitle.some((r) => r.exact)) score += 60 + (title === t || title.startsWith(t) ? 30 : 0);
			else if (inTitle.length) score += 30;
			if (tags.some((x) => x === t)) score += 25;
		}
		if (!ok) continue;
		score += q.tags.length * 10;
		const ageDays = Math.max(0, (nowSecs - note.modified) / 86_400);
		score += 6 / (1 + ageDays / 14);

		// snippets: up to three body lines that hold a match (headings first)
		const lines = note.content.split('\n');
		const picked: { line: string; ranges: { from: number; to: number }[]; heading: boolean }[] = [];
		let titleSeen = false;
		for (const raw of lines) {
			if (!raw.trim()) continue;
			if (!titleSeen) {
				titleSeen = true;
				continue; // the first line is the title, shown on its own
			}
			const clean = stripLine(raw);
			const ranges = lineRanges(norm(clean), q);
			if (ranges.length) picked.push({ line: clean, ranges, heading: /^\s*#{1,6}\s/.test(raw) });
		}
		picked.sort((a, b) => Number(b.heading) - Number(a.heading));
		const shown = picked.slice(0, 3);
		if (shown.some((p) => p.heading)) score += 15;

		const titleRanges = lineRanges(title, q);
		const firstRange = (() => {
			const src = shown[0] ?? null;
			if (src) {
				const r = src.ranges.reduce((a, b) => (a.from <= b.from ? a : b));
				return src.line.slice(r.from, r.to);
			}
			if (titleRanges.length) {
				const r = titleRanges.reduce((a, b) => (a.from <= b.from ? a : b));
				return meta.title.slice(r.from, r.to);
			}
			return '';
		})();

		hits.push({
			note,
			score,
			title: segments(meta.title, titleRanges),
			lines: shown.map((p) => excerpt(p.line, p.ranges)),
			find: firstRange
		});
	}
	return hits.sort((a, b) => b.score - a.score || b.note.modified - a.note.modified).slice(0, limit);
}
