<script lang="ts">
	import { onMount } from 'svelte';
	import { EditorState, RangeSetBuilder } from '@codemirror/state';
	import { EditorView, keymap, drawSelection, placeholder, Decoration, ViewPlugin, WidgetType } from '@codemirror/view';
	import type { Panel } from '@codemirror/view';
	import type { Range } from '@codemirror/state';
	import { api } from './api';
	import type { DecorationSet, ViewUpdate } from '@codemirror/view';
	import { history, defaultKeymap, historyKeymap, indentWithTab } from '@codemirror/commands';
	import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
	import { languages } from '@codemirror/language-data';
	import { syntaxHighlighting, HighlightStyle, syntaxTree } from '@codemirror/language';
	import { tags as t } from '@lezer/highlight';
	import {
		search,
		searchKeymap,
		openSearchPanel,
		closeSearchPanel,
		SearchQuery,
		setSearchQuery,
		getSearchQuery,
		findNext,
		findPrevious
	} from '@codemirror/search';
	import { autocompletion } from '@codemirror/autocomplete';
	import type { CompletionContext } from '@codemirror/autocomplete';

	let {
		value,
		onchange,
		readonly = false,
		autofocus = true,
		tint = 'var(--faint)',
		tags = () => [],
		titles = () => [],
		onopen = () => {}
	}: {
		value: string;
		onchange: (v: string) => void;
		readonly?: boolean;
		autofocus?: boolean;
		tint?: string;
		/** Existing tags (without the #), offered when you type # */
		tags?: () => string[];
		/** Titles of all notes, offered when you type [[ */
		titles?: () => string[];
		/** Called when a [[link]] is Ctrl+clicked */
		onopen?: (title: string) => void;
	} = $props();

	let host: HTMLDivElement;
	let view: EditorView;

	export function openFind() {
		if (!view) return;
		view.focus();
		openSearchPanel(view);
		const field = view.dom.querySelector<HTMLInputElement>('.pith-find input');
		field?.focus();
		field?.select();
	}

	export function focus() {
		view?.focus();
	}

	/** Highlights the first match of a search term, as opening a search result does. */
	export function findText(term: string) {
		if (!view || !term) return;
		view.dispatch({ selection: { anchor: 0 }, effects: setSearchQuery.of(new SearchQuery({ search: term })) });
		openSearchPanel(view);
		findNext(view);
		view.focus();
	}

	// ---- actions for the right-click menu ----
	export const hasSelection = () => !!view && !view.state.selection.main.empty;

	export function selectedText(): string {
		if (!view) return '';
		const { from, to } = view.state.selection.main;
		return view.state.sliceDoc(from, to);
	}

	export function selectAll() {
		if (!view) return;
		view.focus();
		view.dispatch({ selection: { anchor: 0, head: view.state.doc.length } });
	}

	export function replaceSelection(text: string) {
		if (!view || readonly) return;
		view.dispatch(view.state.replaceSelection(text));
		view.focus();
	}

	/** Puts marks around the selection (or removes them if they are already there). */
	export function wrapSelection(before: string, after = before) {
		if (!view || readonly) return;
		const { from, to } = view.state.selection.main;
		const text = view.state.sliceDoc(from, to);
		if (text.length >= before.length + after.length && text.startsWith(before) && text.endsWith(after)) {
			view.dispatch({ changes: { from, to, insert: text.slice(before.length, text.length - after.length) } });
		} else if (from === to) {
			view.dispatch({ changes: { from, insert: before + after }, selection: { anchor: from + before.length } });
		} else {
			view.dispatch({
				changes: { from, to, insert: before + text + after },
				selection: { anchor: from + before.length, head: from + before.length + text.length }
			});
		}
		view.focus();
	}

	export function insertLink() {
		if (!view || readonly) return;
		const { from, to } = view.state.selection.main;
		const text = view.state.sliceDoc(from, to) || 'link';
		const insert = `[${text}](url)`;
		const start = from + text.length + 3;
		view.dispatch({ changes: { from, to, insert }, selection: { anchor: start, head: start + 3 } });
		view.focus();
	}

	/** Adds a prefix such as "- " to every selected line, or takes it off if all of them have it. */
	export function toggleLinePrefix(prefix: string) {
		if (!view || readonly) return;
		const doc = view.state.doc;
		const { from, to } = view.state.selection.main;
		const lines = [];
		for (let n = doc.lineAt(from).number; n <= doc.lineAt(to).number; n++) lines.push(doc.line(n));
		const all = lines.every((l) => l.text.startsWith(prefix));
		view.dispatch({
			changes: lines.map((l) => (all ? { from: l.from, to: l.from + prefix.length } : { from: l.from, insert: prefix }))
		});
		view.focus();
	}

	/** Turns the selected lines into a heading of that level (or back into plain text if they already are one). */
	export function setHeading(level: number) {
		if (!view || readonly) return;
		const doc = view.state.doc;
		const { from, to } = view.state.selection.main;
		const mark = '#'.repeat(level) + ' ';
		const changes = [];
		for (let n = doc.lineAt(from).number; n <= doc.lineAt(to).number; n++) {
			const l = doc.line(n);
			const old = /^#{1,6} ?/.exec(l.text)?.[0] ?? '';
			changes.push({ from: l.from, to: l.from + old.length, insert: old === mark ? '' : mark });
		}
		view.dispatch({ changes });
		view.focus();
	}

	/** Adds a #tag to the end of the note, on the last line if that line only holds tags. */
	export function addTag(tag: string) {
		if (!view) return;
		const text = view.state.doc.toString().replace(/\s+$/, '');
		const lastLine = text.slice(text.lastIndexOf('\n') + 1);
		const onlyTags = text.includes('\n') && /^\s*(#[\p{L}\p{N}_-]+\s*)+$/u.test(lastLine);
		const next = !text ? `#${tag}` : onlyTags ? `${text} #${tag}` : `${text}\n\n#${tag}`;
		view.dispatch({
			changes: { from: 0, to: view.state.doc.length, insert: next },
			selection: { anchor: next.length }
		});
	}

	/** Replaces the document with text that changed on disk, keeping the cursor where it was. */
	let applyingExternal = false;
	export function setValue(next: string) {
		if (!view || view.state.doc.toString() === next) return;
		const head = Math.min(view.state.selection.main.head, next.length);
		applyingExternal = true;
		view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: next }, selection: { anchor: head } });
		applyingExternal = false;
	}

	// The ring in front of the title takes the colour of the note's first tag.
	$effect(() => {
		host?.style.setProperty('--c', tint);
	});

	// A compact find bar: field, "2 of 5", previous, next, match case, close.
	function createFindPanel(view: EditorView): Panel {
		const icon = (d: string) =>
			`<svg viewBox="0 0 20 20" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${d}"/></svg>`;
		const button = (label: string, html: string, onclick: () => void) => {
			const b = document.createElement('button');
			b.type = 'button';
			b.title = label;
			b.setAttribute('aria-label', label);
			b.innerHTML = html;
			b.onclick = onclick;
			return b;
		};

		const dom = document.createElement('div');
		dom.className = 'pith-find';
		const lens = document.createElement('span');
		lens.className = 'pith-find-lens';
		lens.innerHTML = icon('M9 3.5a5.5 5.5 0 1 0 0 11a5.5 5.5 0 1 0 0-11zM13.2 13.2L17 17');
		const input = document.createElement('input');
		input.type = 'text';
		input.placeholder = 'Find in note';
		input.setAttribute('aria-label', 'Find in note');
		input.spellcheck = false;
		input.autocomplete = 'off';
		const count = document.createElement('span');
		count.className = 'pith-find-count';
		let caseSensitive = false;

		const commit = () =>
			view.dispatch({ effects: setSearchQuery.of(new SearchQuery({ search: input.value, caseSensitive })) });
		const caseBtn = button('Match case', 'Aa', () => {
			caseSensitive = !caseSensitive;
			caseBtn.setAttribute('aria-pressed', String(caseSensitive));
			commit();
			findNext(view);
		});
		caseBtn.className = 'pith-find-case';
		caseBtn.setAttribute('aria-pressed', 'false');
		const prev = button('Previous match (Shift+Enter)', icon('M5 12l5-5 5 5'), () => findPrevious(view));
		const next = button('Next match (Enter)', icon('M5 8l5 5 5-5'), () => findNext(view));
		const close = button('Close (Esc)', icon('M5.5 5.5l9 9M14.5 5.5l-9 9'), () => {
			closeSearchPanel(view);
			view.focus();
		});

		// The search extension selects the field's text when it jumps to a match; typing must go on after it.
		const jump = (go: (v: EditorView) => boolean) => {
			const { selectionStart: from, selectionEnd: to } = input;
			go(view);
			if (document.activeElement === input) input.setSelectionRange(from, to);
		};
		input.oninput = () => {
			commit();
			jump(findNext);
		};
		input.onkeydown = (e) => {
			if (e.key === 'Enter') {
				e.preventDefault();
				(e.shiftKey ? findPrevious : findNext)(view);
			} else if (e.key === 'Escape') {
				e.preventDefault();
				closeSearchPanel(view);
				view.focus();
			}
		};
		dom.append(lens, input, count, prev, next, caseBtn, close);

		const refresh = (state: EditorState) => {
			const q = getSearchQuery(state);
			if (!q.search) {
				count.textContent = '';
				return;
			}
			let total = 0;
			let current = 0;
			const sel = state.selection.main;
			const cursor = q.getCursor(state);
			for (let r = cursor.next(); !r.done && total < 9999; r = cursor.next()) {
				total++;
				if (r.value.from === sel.from && r.value.to === sel.to) current = total;
			}
			count.textContent = total ? (current ? `${current} of ${total}` : `${total} found`) : 'No results';
			count.classList.toggle('none', !total);
		};

		return {
			dom,
			top: true,
			mount() {
				const q = getSearchQuery(view.state);
				if (q.search && !input.value) input.value = q.search;
				refresh(view.state);
				input.focus();
				input.select();
			},
			update(u: ViewUpdate) {
				if (u.docChanged || u.selectionSet || u.transactions.some((tr) => tr.effects.some((e) => e.is(setSearchQuery)))) {
					refresh(u.state);
				}
			}
		};
	}

	// Typing # offers the tags already used in other notes.
	function tagCompletions(ctx: CompletionContext) {
		const m = ctx.matchBefore(/(?:^|\s)#[\p{L}\p{N}_-]*/u);
		if (!m) return null;
		const hash = m.text.lastIndexOf('#');
		const typed = m.text.slice(hash + 1).toLowerCase();
		const options = tags()
			.filter((tag) => tag.toLowerCase().startsWith(typed) && tag.toLowerCase() !== typed)
			.map((label) => ({ label, type: 'keyword' }));
		if (!options.length) return null;
		return { from: m.from + hash + 1, options, validFor: /^[\p{L}\p{N}_-]*$/u };
	}

	// Typing [[ offers the titles of your other notes.
	function linkCompletions(ctx: CompletionContext) {
		const m = ctx.matchBefore(/\[\[[^\]\n]*/);
		if (!m) return null;
		const typed = m.text.slice(2).toLowerCase();
		const options = titles()
			.filter((t) => t && t.toLowerCase().includes(typed))
			.slice(0, 50)
			.map((label) => ({ label, type: 'text', apply: `${label}]]` }));
		if (!options.length) return null;
		return { from: m.from + 2, options, validFor: /^[^\]\n]*$/ };
	}

	const taskRe = /^(\s*[-*+]\s)\[([ xX])\]/;
	const tagRe = /(?:^|\s)(#[\p{L}\p{N}_-]+)/gu;

	class CheckWidget extends WidgetType {
		done: boolean;
		constructor(done: boolean) {
			super();
			this.done = done;
		}
		eq(other: CheckWidget) {
			return other.done === this.done;
		}
		toDOM() {
			const el = document.createElement('span');
			el.className = this.done ? 'cm-check done' : 'cm-check';
			if (this.done) {
				el.innerHTML =
					'<svg viewBox="0 0 20 20" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M5 10.5l3.5 3.5L15 6.5"/></svg>';
			}
			return el;
		}
		ignoreEvent() {
			return false;
		}
	}

	// Title line, checklist boxes and #tags.
	function decorate(view: EditorView): DecorationSet {
		const b = new RangeSetBuilder<Decoration>();
		const doc = view.state.doc;
		let lastLine = -1;
		for (const { from, to } of view.visibleRanges) {
			for (let pos = from; pos <= to; ) {
				const line = doc.lineAt(pos);
				pos = line.to + 1;
				if (line.number === lastLine) continue;
				lastLine = line.number;
				const m = taskRe.exec(line.text);
				const classes = [line.number === 1 ? 'cm-title' : '', m && m[2] !== ' ' ? 'cm-line-done' : '']
					.filter(Boolean)
					.join(' ');
				if (classes) b.add(line.from, line.from, Decoration.line({ class: classes }));
				if (m) {
					const s = line.from + m[1].length;
					b.add(s, s + 3, Decoration.replace({ widget: new CheckWidget(m[2] !== ' ') }));
				}
				for (const tag of line.text.matchAll(tagRe)) {
					const start = line.from + (tag.index ?? 0) + tag[0].length - tag[1].length;
					b.add(start, start + tag[1].length, Decoration.mark({ class: 'cm-tag' }));
				}
			}
		}
		return b.finish();
	}

	const decorations = ViewPlugin.fromClass(
		class {
			decorations: DecorationSet;
			constructor(view: EditorView) {
				this.decorations = decorate(view);
			}
			update(u: ViewUpdate) {
				if (u.docChanged || u.viewportChanged) this.decorations = decorate(u.view);
			}
		},
		{
			decorations: (v) => v.decorations,
			provide: (plugin) => EditorView.atomicRanges.of((view) => view.plugin(plugin)?.decorations ?? Decoration.none)
		}
	);

	// Pasted images live in ~/Notes/attachments and are written as ![](attachments/name.png).
	const imageRe = /^!\[([^\]]*)\]\((attachments\/[^)\s]+)\)$/;
	const wikiRe = /\[\[([^\]\n]+)\]\]/g;

	class BulletWidget extends WidgetType {
		eq() {
			return true;
		}
		toDOM() {
			const dot = document.createElement('span');
			dot.className = 'cm-bullet';
			dot.textContent = '•';
			return dot;
		}
	}

	class ImageWidget extends WidgetType {
		path: string;
		alt: string;
		constructor(path: string, alt: string) {
			super();
			this.path = path;
			this.alt = alt;
		}
		eq(other: ImageWidget) {
			return other.path === this.path && other.alt === this.alt;
		}
		toDOM(view: EditorView) {
			const img = document.createElement('img');
			img.className = 'cm-image';
			img.alt = this.alt;
			api
				.attachment(this.path)
				.then((url) => {
					img.onload = () => view.requestMeasure();
					img.src = url;
				})
				.catch(() => {
					const gone = document.createElement('span');
					gone.className = 'cm-image-missing';
					gone.textContent = `Missing image ${this.path}`;
					img.replaceWith(gone);
					view.requestMeasure();
				});
			return img;
		}
	}

	// Markdown symbols disappear, except on the lines the cursor or selection is on.
	function hideMarks(view: EditorView): DecorationSet {
		const doc = view.state.doc;
		const active = new Set<number>();
		if (view.hasFocus && !readonly) {
			for (const r of view.state.selection.ranges) {
				for (let n = doc.lineAt(r.from).number; n <= doc.lineAt(r.to).number; n++) active.add(n);
			}
		}
		const out: Range<Decoration>[] = [];
		const isActive = (pos: number) => active.has(doc.lineAt(pos).number);
		const hide = (from: number, to: number) => {
			if (to <= from || isActive(from) || doc.lineAt(from).number !== doc.lineAt(to).number) return;
			out.push(Decoration.replace({}).range(from, to));
		};
		for (const { from, to } of view.visibleRanges) {
			syntaxTree(view.state).iterate({
				from,
				to,
				enter: (node) => {
					const parent = node.node.parent?.name;
					switch (node.name) {
						case 'HeaderMark': {
							const next = doc.sliceString(node.to, node.to + 1);
							hide(node.from, node.to + (next === ' ' ? 1 : 0));
							break;
						}
						case 'EmphasisMark':
						case 'StrikethroughMark':
							hide(node.from, node.to);
							break;
						case 'CodeMark':
							if (parent === 'InlineCode') hide(node.from, node.to);
							break;
						case 'Link': {
							// [text](url): hide the opening bracket, and everything from "]" on.
							const marks: number[] = [];
							for (let c = node.node.firstChild; c; c = c.nextSibling) {
								if (c.name === 'LinkMark') marks.push(c.from);
							}
							if (marks.length >= 2 && doc.sliceString(marks[1], marks[1] + 2) === '](') {
								hide(marks[0], marks[0] + 1);
								hide(marks[1], node.to);
							}
							break;
						}
						case 'ListMark': {
							// "-", "*" or "+" in a bullet list becomes a dot, unless it starts a checklist item or the cursor is on the line.
							const mark = doc.sliceString(node.from, node.to);
							if (parent !== 'ListItem' || !/^[-*+]$/.test(mark) || node.node.parent?.parent?.name !== 'BulletList') break;
							const line = doc.lineAt(node.from);
							if (isActive(node.from) || taskRe.test(line.text)) break;
							out.push(Decoration.replace({ widget: new BulletWidget() }).range(node.from, node.to));
							break;
						}
						case 'Table': {
							const first = doc.lineAt(node.from).number;
							const last = doc.lineAt(node.to).number;
							for (let n = first; n <= last; n++) {
								const kind = n === first ? ' cm-table-head' : n === first + 1 ? ' cm-table-sep' : '';
								out.push(Decoration.line({ class: `cm-table${kind}` }).range(doc.line(n).from));
							}
							break;
						}
						case 'Image': {
							const m = imageRe.exec(doc.sliceString(node.from, node.to));
							if (!m) break;
							const widget = new ImageWidget(m[2], m[1]);
							if (isActive(node.from)) out.push(Decoration.widget({ widget, side: 1 }).range(node.to));
							else out.push(Decoration.replace({ widget }).range(node.from, node.to));
							return false;
						}
					}
				}
			});
			// [[links]] to other notes
			let lastLine = -1;
			for (let pos = from; pos <= to; ) {
				const line = doc.lineAt(pos);
				pos = line.to + 1;
				if (line.number === lastLine) continue;
				lastLine = line.number;
				for (const m of line.text.matchAll(wikiRe)) {
					const start = line.from + (m.index ?? 0);
					const end = start + m[0].length;
					out.push(Decoration.mark({ class: 'cm-wikilink' }).range(start, end));
					hide(start, start + 2);
					hide(end - 2, end);
				}
			}
		}
		return Decoration.set(out, true);
	}

	const hiddenMarks = ViewPlugin.fromClass(
		class {
			decorations: DecorationSet;
			constructor(view: EditorView) {
				this.decorations = hideMarks(view);
			}
			update(u: ViewUpdate) {
				if (u.docChanged || u.selectionSet || u.viewportChanged || u.focusChanged) {
					this.decorations = hideMarks(u.view);
				}
			}
		},
		{
			decorations: (v) => v.decorations,
			provide: (plugin) => EditorView.atomicRanges.of((view) => view.plugin(plugin)?.decorations ?? Decoration.none)
		}
	);

	// Ctrl+click on a [[link]] opens that note.
	const openLinks = EditorView.domEventHandlers({
		mousedown(e, view) {
			if (!(e.ctrlKey || e.metaKey)) return false;
			const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
			if (pos === null) return false;
			const line = view.state.doc.lineAt(pos);
			for (const m of line.text.matchAll(wikiRe)) {
				const start = line.from + (m.index ?? 0);
				if (pos >= start && pos <= start + m[0].length) {
					e.preventDefault();
					onopen(m[1].trim());
					return true;
				}
			}
			return false;
		}
	});

	const imageTypes: Record<string, string> = {
		'image/png': 'png',
		'image/jpeg': 'jpg',
		'image/gif': 'gif',
		'image/webp': 'webp'
	};

	function toBase64(file: File): Promise<string> {
		return new Promise((resolve, reject) => {
			const reader = new FileReader();
			reader.onload = () => resolve(String(reader.result).split(',')[1] ?? '');
			reader.onerror = () => reject(reader.error);
			reader.readAsDataURL(file);
		});
	}

	async function insertImages(view: EditorView, files: File[], at?: number) {
		let target = at;
		for (const file of files) {
			try {
				const path = await api.attach(await toBase64(file), imageTypes[file.type]);
				// The note may have changed while the image was being stored: read the position now.
				const pos = Math.min(target ?? view.state.selection.main.head, view.state.doc.length);
				const line = view.state.doc.lineAt(pos);
				const lead = pos > line.from && line.text.slice(0, pos - line.from).trim() ? '\n' : '';
				const insert = `${lead}![](${path})\n`;
				view.dispatch({ changes: { from: pos, insert }, selection: { anchor: pos + insert.length } });
				target = undefined;
			} catch (e) {
				console.error('could not attach image', e);
			}
		}
	}

	const pasteImages = EditorView.domEventHandlers({
		paste(e, view) {
			if (readonly) return false;
			const files = [...(e.clipboardData?.files ?? [])].filter((f) => imageTypes[f.type]);
			if (!files.length) return false;
			e.preventDefault();
			insertImages(view, files);
			return true;
		},
		drop(e, view) {
			if (readonly) return false;
			const files = [...(e.dataTransfer?.files ?? [])].filter((f) => imageTypes[f.type]);
			if (!files.length) return false;
			e.preventDefault();
			insertImages(view, files, view.posAtCoords({ x: e.clientX, y: e.clientY }) ?? undefined);
			return true;
		}
	});

	const toggleTask = EditorView.domEventHandlers({
		mousedown(e, view) {
			const box = e.target instanceof Element ? e.target.closest('.cm-check') : null;
			if (!box) return false;
			const line = view.state.doc.lineAt(view.posAtDOM(box));
			const m = taskRe.exec(line.text);
			if (!m) return false;
			const start = line.from + m[1].length;
			view.dispatch({ changes: { from: start + 1, to: start + 2, insert: m[2] === ' ' ? 'x' : ' ' } });
			e.preventDefault();
			return true;
		}
	});

	const highlight = HighlightStyle.define([
		{ tag: t.heading1, fontSize: '1.3em', fontWeight: '700' },
		{ tag: t.heading2, fontSize: '1.12em', fontWeight: '700' },
		{ tag: t.heading3, fontWeight: '700' },
		{ tag: [t.heading4, t.heading5, t.heading6], fontWeight: '650' },
		{ tag: t.strong, fontWeight: '700' },
		{ tag: t.emphasis, fontStyle: 'italic' },
		{ tag: t.strikethrough, textDecoration: 'line-through', color: 'var(--muted)' },
		{ tag: t.monospace, fontFamily: 'var(--mono)', fontSize: '0.92em', background: 'var(--code-bg)', borderRadius: '4px' },
		{ tag: t.link, color: 'var(--accent-text)', textDecoration: 'underline', textUnderlineOffset: '3px' },
		{ tag: t.url, color: 'var(--muted)' },
		{ tag: t.quote, color: 'var(--muted)', fontStyle: 'italic' },
		{ tag: [t.processingInstruction, t.meta, t.contentSeparator], color: 'var(--faint)' },
		// code blocks
		{ tag: [t.keyword, t.controlKeyword, t.modifier, t.operatorKeyword], color: 'var(--syn-keyword)' },
		{ tag: [t.string, t.regexp, t.special(t.string)], color: 'var(--syn-string)' },
		{ tag: [t.number, t.bool, t.null, t.atom], color: 'var(--syn-number)' },
		{ tag: [t.comment, t.lineComment, t.blockComment], color: 'var(--syn-comment)', fontStyle: 'italic' },
		{ tag: [t.function(t.variableName), t.function(t.propertyName), t.labelName], color: 'var(--syn-fn)' },
		{ tag: [t.typeName, t.className, t.tagName, t.namespace], color: 'var(--syn-type)' },
		{ tag: [t.propertyName, t.attributeName, t.definition(t.variableName)], color: 'var(--syn-prop)' }
	]);

	const theme = EditorView.theme({
		'&': { height: '100%', background: 'transparent', color: 'var(--text)' },
		'&.cm-focused': { outline: 'none' },
		'.cm-scroller': { fontFamily: 'var(--sans)', fontSize: 'var(--editor-size, 14px)', lineHeight: '1.85', overflow: 'auto' },
		'.cm-content': {
			maxWidth: '880px',
			padding: '8px 44px 45vh',
			caretColor: 'var(--accent)'
		},
		'.cm-line': { padding: '0' },
		// Highlight spans set their own sizes; the title line must win over them.
		'.cm-title, .cm-title span': {
			fontFamily: 'var(--display) !important',
			fontSize: 'calc(var(--editor-size, 14px) * 1.7) !important',
			fontWeight: '600 !important',
			lineHeight: '1.3',
			letterSpacing: '-0.01em'
		},
		'.cm-title': { position: 'relative', paddingBottom: '12px' },
		// The pith: a ring with a dot at its core, in the colour of the note's first tag.
		'.cm-title::before': {
			content: '""',
			position: 'absolute',
			left: '-26px',
			top: '12px',
			width: '14px',
			height: '14px',
			boxSizing: 'border-box',
			borderRadius: '50%',
			border: '2px solid var(--c, var(--faint))',
			background: 'radial-gradient(circle, var(--c, var(--faint)) 0 2.5px, transparent 3px)'
		},
		'.cm-line-done': { color: 'var(--muted)', textDecoration: 'line-through' },
		'.cm-tag': { color: 'var(--accent-text)' },
		'.cm-check': {
			display: 'inline-grid',
			placeItems: 'center',
			width: '15px',
			height: '15px',
			boxSizing: 'border-box',
			borderRadius: '4px',
			border: '1.5px solid var(--faint)',
			verticalAlign: '-2px',
			cursor: 'pointer',
			transition: 'background-color 0.12s, border-color 0.12s'
		},
		'.cm-check:hover': { borderColor: 'var(--accent)' },
		'.cm-check.done': { background: 'var(--accent)', borderColor: 'var(--accent)', color: 'var(--accent-ink)' },
		'.cm-cursor': { borderLeftColor: 'var(--accent)', borderLeftWidth: '2px' },
		'.cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
			background: 'var(--selection) !important'
		},
		'.cm-placeholder': { color: 'var(--faint)' },
		'.cm-panels': { background: 'transparent', color: 'var(--text)', border: '0' },
		'.cm-panels-top': { borderBottom: '0' },
		'.pith-find': {
			display: 'flex',
			alignItems: 'center',
			gap: '2px',
			maxWidth: '460px',
			margin: '10px 44px 0',
			padding: '5px 6px 5px 12px',
			background: 'var(--raised)',
			border: '1px solid var(--selected-line)',
			borderRadius: '12px',
			boxShadow: 'var(--shadow)',
			fontFamily: 'var(--sans)'
		},
		'.pith-find-lens': { display: 'grid', color: 'var(--faint)', marginRight: '6px' },
		'.pith-find input': {
			flex: '1',
			minWidth: '0',
			background: 'transparent',
			border: '0',
			outline: 'none',
			color: 'var(--text)',
			font: 'inherit',
			fontSize: '13.5px',
			padding: '4px 0'
		},
		'.pith-find input::placeholder': { color: 'var(--faint)' },
		'.pith-find-count': {
			color: 'var(--muted)',
			fontSize: '12px',
			fontVariantNumeric: 'tabular-nums',
			whiteSpace: 'nowrap',
			padding: '0 8px'
		},
		'.pith-find-count.none': { color: 'var(--red)' },
		'.pith-find button': {
			display: 'grid',
			placeItems: 'center',
			height: '28px',
			minWidth: '28px',
			padding: '0 6px',
			border: '0',
			borderRadius: '8px',
			background: 'transparent',
			color: 'var(--muted)',
			cursor: 'pointer',
			font: 'inherit',
			fontSize: '12px'
		},
		'.pith-find button:hover': { background: 'var(--hover)', color: 'var(--text)' },
		'.pith-find button[aria-pressed=true]': { background: 'var(--accent)', color: 'var(--accent-ink)' },
		'.cm-searchMatch': { background: 'rgba(242, 193, 78, 0.28)', borderRadius: '3px' },
		'.cm-searchMatch-selected': { background: 'rgba(242, 193, 78, 0.6)' },
		'.cm-tooltip': {
			background: 'var(--raised)',
			border: '1px solid var(--selected-line)',
			borderRadius: '10px',
			boxShadow: 'var(--shadow)',
			overflow: 'hidden',
			color: 'var(--text)'
		},
		'.cm-tooltip.cm-tooltip-autocomplete > ul': {
			fontFamily: 'var(--sans)',
			fontSize: '13px',
			padding: '4px',
			maxHeight: '240px',
			minWidth: '160px'
		},
		'.cm-tooltip.cm-tooltip-autocomplete > ul > li': {
			padding: '5px 10px',
			borderRadius: '7px',
			lineHeight: '1.4',
			color: 'var(--text)'
		},
		'.cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]': {
			background: 'var(--hover)',
			color: 'var(--text)',
			boxShadow: 'inset 2px 0 0 var(--accent)'
		},
		'.cm-tooltip-autocomplete .cm-completionMatchedText': {
			textDecoration: 'none',
			color: 'var(--accent-text)',
			fontWeight: '600'
		},
		'.cm-tooltip-autocomplete .cm-completionIcon': { display: 'none' },
		// tables stay readable as plain text: monospace so the columns line up, and a soft band
		'.cm-table': { fontFamily: 'var(--mono)', fontSize: '0.9em', background: 'var(--code-bg)', padding: '0 10px !important' },
		'.cm-table-head': { fontWeight: '600', borderRadius: '8px 8px 0 0', paddingTop: '2px !important' },
		'.cm-table-sep, .cm-table-sep span': { color: 'var(--muted) !important', fontSize: '0.62em', lineHeight: '1.3', letterSpacing: '0.1em' },
		'.cm-bullet': { color: 'var(--text)', display: 'inline-block', width: '1ch', textAlign: 'center', fontSize: '1.3em', lineHeight: '1' },
		'.cm-wikilink': {
			color: 'var(--accent-text)',
			textDecoration: 'underline dotted',
			textUnderlineOffset: '3px',
			cursor: 'pointer'
		},
		'.cm-image': { display: 'block', maxWidth: '100%', maxHeight: '420px', borderRadius: '10px', margin: '6px 0' },
		'.cm-image-missing': { color: 'var(--faint)', fontStyle: 'italic' }

	});

	onMount(() => {
		view = new EditorView({
			parent: host,
			state: EditorState.create({
				doc: value,
				extensions: [
					history(),
					drawSelection(),
					// Ctrl+D belongs to the daily note; the editor must not use it to delete a character.
						keymap.of([
							{ key: 'Mod-d', run: () => true },
							{ key: 'Mod-b', run: () => (wrapSelection('**'), true) },
							{ key: 'Mod-i', run: () => (wrapSelection('*'), true) }
						]),
						keymap.of([...searchKeymap.filter((k) => k.key !== 'Mod-d'), ...defaultKeymap, ...historyKeymap, indentWithTab]),
					markdown({ base: markdownLanguage, codeLanguages: languages }),
					syntaxHighlighting(highlight),
					EditorView.lineWrapping,
					EditorState.readOnly.of(readonly),
					placeholder('Start writing…'),
					decorations,
					hiddenMarks,
					toggleTask,
						openLinks,
						pasteImages,
						search({ top: true, createPanel: createFindPanel }),
						autocompletion({ override: [tagCompletions, linkCompletions], icons: false }),
					theme,
					EditorView.updateListener.of((u) => {
						if (u.docChanged && !applyingExternal) onchange(u.state.doc.toString());
					})
				]
			})
		});
		if (!readonly && autofocus) {
			view.focus();
			view.dispatch({ selection: { anchor: view.state.doc.length } });
		}
		return () => view.destroy();
	});
</script>

<div class="editor" bind:this={host}></div>

<style>
	.editor {
		height: 100%;
		min-height: 0;
	}
</style>
