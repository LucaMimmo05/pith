<script lang="ts">
	import { onMount } from 'svelte';
	import { EditorState, RangeSetBuilder } from '@codemirror/state';
	import { EditorView, keymap, drawSelection, placeholder, Decoration, ViewPlugin } from '@codemirror/view';
	import type { DecorationSet, ViewUpdate } from '@codemirror/view';
	import { history, defaultKeymap, historyKeymap, indentWithTab } from '@codemirror/commands';
	import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
	import { syntaxHighlighting, HighlightStyle } from '@codemirror/language';
	import { tags as t } from '@lezer/highlight';

	let {
		value,
		onchange,
		readonly = false,
		autofocus = true
	}: { value: string; onchange: (v: string) => void; readonly?: boolean; autofocus?: boolean } = $props();

	let host: HTMLDivElement;
	let view: EditorView;

	export function focus() {
		view?.focus();
	}

	const taskRe = /^(\s*[-*+]\s)\[([ xX])\]/;

	// First line = title, checked tasks struck through, task boxes get a pointer cursor.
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
					b.add(s, s + 3, Decoration.mark({ class: 'cm-task' }));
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
		{ decorations: (v) => v.decorations }
	);

	const toggleTask = EditorView.domEventHandlers({
		mousedown(e, view) {
			const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
			if (pos == null) return false;
			const line = view.state.doc.lineAt(pos);
			const m = taskRe.exec(line.text);
			if (!m) return false;
			const start = line.from + m[1].length;
			if (pos < start || pos > start + 3) return false;
			view.dispatch({
				changes: { from: start + 1, to: start + 2, insert: m[2] === ' ' ? 'x' : ' ' }
			});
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
		{ tag: [t.processingInstruction, t.meta, t.contentSeparator], color: 'var(--faint)' }
	]);

	const theme = EditorView.theme({
		'&': { height: '100%', background: 'transparent', color: 'var(--text)' },
		'&.cm-focused': { outline: 'none' },
		'.cm-scroller': { fontFamily: 'var(--sans)', fontSize: '14px', lineHeight: '1.75', overflow: 'auto' },
		'.cm-content': {
			maxWidth: '880px',
			padding: '8px 36px 45vh',
			caretColor: 'var(--accent)'
		},
		'.cm-line': { padding: '0' },
		// Highlight spans set their own sizes; the title line must win over them.
		'.cm-title, .cm-title span': { fontSize: '1.75rem !important', fontWeight: '700 !important', lineHeight: '1.3', letterSpacing: '-0.01em' },
		'.cm-title': { paddingBottom: '10px' },
		'.cm-line-done': { color: 'var(--muted)' },
		'.cm-task': { cursor: 'pointer', color: 'var(--accent-text)', fontFamily: 'var(--mono)' },
		'.cm-cursor': { borderLeftColor: 'var(--accent)', borderLeftWidth: '2px' },
		'.cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
			background: 'var(--selection) !important'
		},
		'.cm-placeholder': { color: 'var(--faint)' }
	});

	onMount(() => {
		view = new EditorView({
			parent: host,
			state: EditorState.create({
				doc: value,
				extensions: [
					history(),
					drawSelection(),
					keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
					markdown({ base: markdownLanguage }),
					syntaxHighlighting(highlight),
					EditorView.lineWrapping,
					EditorState.readOnly.of(readonly),
					placeholder('Start writing…'),
					decorations,
					toggleTask,
					theme,
					EditorView.updateListener.of((u) => {
						if (u.docChanged) onchange(u.state.doc.toString());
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
