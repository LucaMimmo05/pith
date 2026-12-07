<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { api } from '$lib/api';
	import Editor from '$lib/Editor.svelte';
	import { parse, formatDate, search, snippet, type Note } from '$lib/notes';

	let notes = $state<Note[]>([]);
	let selectedUid = $state<number | null>(null);
	let tagFilter = $state<string | null>(null);
	let loaded = $state(false);
	let editor = $state<ReturnType<typeof Editor>>();

	let paletteOpen = $state(false);
	let query = $state('');
	let cursor = $state(0);
	let paletteInput = $state<HTMLInputElement>();

	let uidCounter = 0;
	const toNote = (r: { id: string; content: string; modified: number; pinned: boolean }): Note => ({
		...r,
		uid: ++uidCounter
	});

	const selected = $derived(notes.find((n) => n.uid === selectedUid) ?? null);
	const metas = $derived(new Map(notes.map((n) => [n.uid, parse(n.content)])));

	const tags = $derived.by(() => {
		const counts = new Map<string, number>();
		for (const m of metas.values()) for (const t of m.tags) counts.set(t, (counts.get(t) ?? 0) + 1);
		return [...counts].sort((a, b) => a[0].localeCompare(b[0], 'it'));
	});

	const visible = $derived(
		notes
			.filter((n) => !tagFilter || metas.get(n.uid)?.tags.includes(tagFilter))
			.sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.modified - a.modified)
	);
	const pinned = $derived(visible.filter((n) => n.pinned));
	const others = $derived(visible.filter((n) => !n.pinned));

	const results = $derived(search(notes, query));

	// ---- saving: one save at a time, always with the latest id and content ----
	let saveTimer: ReturnType<typeof setTimeout> | undefined;
	let chain: Promise<unknown> = Promise.resolve();
	let dirtyUid: number | null = null;

	function queueSave(uid: number) {
		chain = chain.then(async () => {
			const n = notes.find((x) => x.uid === uid);
			if (!n) return;
			try {
				n.id = await api.save(n.id, n.content);
			} catch (e) {
				console.error('save failed', e);
			}
		});
		return chain;
	}

	function onEdit(value: string) {
		if (!selected) return;
		selected.content = value;
		selected.modified = Math.floor(Date.now() / 1000);
		dirtyUid = selected.uid;
		clearTimeout(saveTimer);
		const uid = selected.uid;
		saveTimer = setTimeout(() => {
			dirtyUid = null;
			queueSave(uid);
		}, 400);
	}

	async function flush() {
		clearTimeout(saveTimer);
		if (dirtyUid !== null) {
			const uid = dirtyUid;
			dirtyUid = null;
			queueSave(uid);
		}
		await chain;
	}

	async function dropIfEmpty(uid: number | null) {
		const n = notes.find((x) => x.uid === uid);
		if (n && !n.content.trim()) {
			notes = notes.filter((x) => x.uid !== uid);
			await api.discard(n.id).catch(() => {});
		}
	}

	// ---- actions ----
	async function select(uid: number) {
		if (uid === selectedUid) return;
		await flush();
		const prev = selectedUid;
		selectedUid = uid;
		await dropIfEmpty(prev);
	}

	async function newNote() {
		await flush();
		if (selected && !selected.content.trim()) {
			tagFilter = null;
			editor?.focus();
			return;
		}
		const created = toNote(await api.create());
		const prev = selectedUid;
		tagFilter = null;
		notes = [created, ...notes];
		selectedUid = created.uid;
		await dropIfEmpty(prev);
	}

	async function togglePin() {
		if (!selected) return;
		await flush();
		selected.pinned = !selected.pinned;
		await api.pin(selected.id, selected.pinned);
	}

	async function trash() {
		if (!selected) return;
		await flush();
		const gone = selected;
		const idx = visible.findIndex((n) => n.uid === gone.uid);
		const next = visible[idx + 1] ?? visible[idx - 1] ?? null;
		await api.remove(gone.id);
		notes = notes.filter((n) => n.uid !== gone.uid);
		selectedUid = next?.uid ?? null;
	}

	async function hideWindow() {
		await flush();
		await dropIfEmpty(selectedUid);
		if (!selected) selectedUid = visible[0]?.uid ?? null;
		await api.hide();
	}

	async function openPalette() {
		query = '';
		cursor = 0;
		paletteOpen = true;
		await tick();
		paletteInput?.focus();
	}

	async function closePalette() {
		paletteOpen = false;
		await tick();
		editor?.focus();
	}

	async function openResult(n: Note) {
		tagFilter = null;
		await closePalette();
		await select(n.uid);
	}

	function onKey(e: KeyboardEvent) {
		const mod = e.ctrlKey || e.metaKey;
		if (mod && e.key.toLowerCase() === 'k') {
			e.preventDefault();
			paletteOpen ? closePalette() : openPalette();
		} else if (mod && e.key.toLowerCase() === 'n') {
			e.preventDefault();
			newNote();
		} else if (mod && e.key.toLowerCase() === 'q') {
			e.preventDefault();
			flush().then(() => api.quit());
		} else if (mod && e.shiftKey && e.key.toLowerCase() === 'p') {
			e.preventDefault();
			togglePin();
		} else if (e.key === 'Escape') {
			e.preventDefault();
			paletteOpen ? closePalette() : hideWindow();
		}
	}

	function onPaletteKey(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			cursor = Math.min(cursor + 1, results.length - 1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			cursor = Math.max(cursor - 1, 0);
		} else if (e.key === 'Enter' && results[cursor]) {
			e.preventDefault();
			openResult(results[cursor]);
		}
	}

	onMount(() => {
		const unlisten: Promise<() => void>[] = [
			api.on('new-note', newNote),
			api.on('window-hidden', () => {
				flush();
			})
		];
		(async () => {
			notes = (await api.list()).map(toNote);
			loaded = true;
			if (await api.launchedWithNew()) await newNote();
			else selectedUid = notes.slice().sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.modified - a.modified)[0]?.uid ?? null;
		})();
		return () => unlisten.forEach((p) => p.then((f) => f()));
	});
</script>

<svelte:window onkeydown={onKey} />

<div class="app">
	<aside class="sidebar">
		<div class="brand">Pith</div>
		<nav>
			<button class="item" class:on={!tagFilter} onclick={() => (tagFilter = null)}>
				<span>Tutte le note</span><span class="count">{notes.length}</span>
			</button>
			{#if tags.length}
				<div class="label">Tag</div>
				{#each tags as [tag, count] (tag)}
					<button class="item" class:on={tagFilter === tag} onclick={() => (tagFilter = tagFilter === tag ? null : tag)}>
						<span># {tag}</span><span class="count">{count}</span>
					</button>
				{/each}
			{/if}
		</nav>
		<div class="hints">
			<kbd>Ctrl K</kbd> cerca<br />
			<kbd>Ctrl N</kbd> nuova nota
		</div>
	</aside>

	<section class="list">
		<header>
			<h2>{tagFilter ? `# ${tagFilter}` : 'Tutte le note'}</h2>
			<button class="icon" title="Nuova nota (Ctrl+N)" aria-label="Nuova nota" onclick={newNote}>
				<svg viewBox="0 0 20 20" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M10 4v12M4 10h12" /></svg>
			</button>
		</header>
		<div class="scroll">
			{#snippet row(n: Note)}
				{@const m = metas.get(n.uid)}
				<button class="note" class:on={n.uid === selectedUid} onclick={() => select(n.uid)}>
					<div class="title">{m?.title}</div>
					<div class="sub"><span class="date">{formatDate(n.modified)}</span><span class="prev">{m?.preview}</span></div>
				</button>
			{/snippet}
			{#if pinned.length}
				<div class="label">Fissate</div>
				{#each pinned as n (n.uid)}{@render row(n)}{/each}
				{#if others.length}<div class="label">Note</div>{/if}
			{/if}
			{#each others as n (n.uid)}{@render row(n)}{/each}
			{#if loaded && !visible.length}
				<p class="empty">{tagFilter ? 'Nessuna nota con questo tag.' : 'Ancora nessuna nota.'}</p>
			{/if}
		</div>
	</section>

	<main class="pane">
		{#if selected}
			<div class="actions">
				<button class="icon" class:active={selected.pinned} title="Fissa in alto (Ctrl+Shift+P)" aria-label="Fissa in alto" onclick={togglePin}>
					<svg viewBox="0 0 20 20" width="17" height="17" fill={selected.pinned ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round"><path d="M7 3h6l-1 5 3 3v1.5H5V11l3-3-1-5zM10 12.5V17" /></svg>
				</button>
				<button class="icon" title="Sposta nel cestino" aria-label="Sposta nel cestino" onclick={trash}>
					<svg viewBox="0 0 20 20" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6h12M8 6V4h4v2M6 6l.7 10h6.6L14 6M8.5 9v4.5M11.5 9v4.5" /></svg>
				</button>
			</div>
			{#key selected.uid}
				<Editor bind:this={editor} value={selected.content} onchange={onEdit} />
			{/key}
		{:else if loaded}
			<div class="blank">
				<p>Nessuna nota selezionata</p>
				<button class="primary" onclick={newNote}>Nuova nota</button>
			</div>
		{/if}
	</main>
</div>

{#if paletteOpen}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={closePalette}>
		<div class="palette" role="dialog" tabindex="-1" aria-label="Cerca nelle note" onclick={(e) => e.stopPropagation()}>
			<input
				bind:this={paletteInput}
				bind:value={query}
				oninput={() => (cursor = 0)}
				onkeydown={onPaletteKey}
				placeholder="Cerca nelle note…"
				spellcheck="false"
			/>
			<div class="results">
				{#each results as n, i (n.uid)}
					<button class="result" class:on={i === cursor} onmousemove={() => (cursor = i)} onclick={() => openResult(n)}>
						<span class="rt">{metas.get(n.uid)?.title}</span>
						<span class="rs">{snippet(n.content, query)}</span>
					</button>
				{:else}
					<p class="empty">Nessun risultato</p>
				{/each}
			</div>
		</div>
	</div>
{/if}

<style>
	.app {
		display: grid;
		grid-template-columns: 200px 290px 1fr;
		height: 100vh;
	}

	/* sidebar */
	.sidebar {
		background: var(--sidebar);
		border-right: 1px solid var(--line);
		display: flex;
		flex-direction: column;
		padding: 18px 10px 14px;
		min-height: 0;
	}
	.brand {
		font-weight: 700;
		font-size: 15px;
		letter-spacing: -0.01em;
		padding: 0 10px 16px;
	}
	nav {
		flex: 1;
		overflow-y: auto;
	}
	.item {
		width: 100%;
		display: flex;
		justify-content: space-between;
		padding: 6px 10px;
		border-radius: 7px;
		text-align: left;
	}
	.item:hover {
		background: var(--hover);
	}
	.item.on {
		background: var(--active);
		color: var(--active-text);
	}
	.count {
		color: var(--muted);
		font-variant-numeric: tabular-nums;
	}
	.item.on .count {
		color: inherit;
		opacity: 0.7;
	}
	.label {
		font-size: 11.5px;
		font-weight: 600;
		color: var(--muted);
		padding: 14px 10px 4px;
	}
	.hints {
		color: var(--muted);
		font-size: 12px;
		line-height: 2;
		padding: 0 10px;
	}
	kbd {
		font-family: var(--sans);
		font-size: 11px;
		background: var(--hover);
		border-radius: 4px;
		padding: 1px 5px;
		margin-right: 4px;
	}

	/* list */
	.list {
		background: var(--list);
		border-right: 1px solid var(--line);
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	.list header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 14px 14px 6px 18px;
	}
	h2 {
		margin: 0;
		font-size: 17px;
		font-weight: 700;
		letter-spacing: -0.01em;
	}
	.scroll {
		flex: 1;
		overflow-y: auto;
		padding: 0 8px 12px;
	}
	.note {
		width: 100%;
		display: block;
		text-align: left;
		padding: 9px 11px;
		border-radius: 8px;
		margin-bottom: 1px;
	}
	.note:hover {
		background: var(--hover);
	}
	.note.on {
		background: var(--active);
		color: var(--active-text);
	}
	.title {
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.sub {
		display: flex;
		gap: 8px;
		margin-top: 2px;
		font-size: 12.5px;
		color: var(--muted);
		min-width: 0;
	}
	.note.on .sub {
		color: inherit;
		opacity: 0.75;
	}
	.date {
		flex: none;
	}
	.prev {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.empty {
		color: var(--muted);
		text-align: center;
		padding: 28px 12px;
		margin: 0;
	}

	/* editor pane */
	.pane {
		position: relative;
		min-width: 0;
		min-height: 0;
		background: var(--bg);
	}
	.actions {
		position: absolute;
		top: 10px;
		right: 14px;
		z-index: 2;
		display: flex;
		gap: 2px;
		opacity: 0.55;
		transition: opacity 0.15s;
	}
	.pane:hover .actions {
		opacity: 1;
	}
	.icon {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 7px;
		color: var(--muted);
	}
	.icon:hover {
		background: var(--hover);
		color: var(--text);
	}
	.icon.active {
		color: var(--accent);
	}
	.blank {
		height: 100%;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: 12px;
		color: var(--muted);
	}
	.blank p {
		margin: 0;
	}
	.primary {
		background: var(--active);
		color: var(--active-text);
		padding: 7px 16px;
		border-radius: 8px;
		font-weight: 600;
	}

	/* search palette */
	.overlay {
		position: fixed;
		inset: 0;
		background: rgba(0, 0, 0, 0.28);
		display: flex;
		justify-content: center;
		align-items: flex-start;
		padding-top: 12vh;
		z-index: 10;
	}
	.palette {
		width: min(560px, 90vw);
		background: var(--bg);
		border: 1px solid var(--line);
		border-radius: 14px;
		box-shadow: var(--shadow);
		overflow: hidden;
	}
	.palette input {
		width: 100%;
		border: 0;
		outline: 0;
		background: transparent;
		color: var(--text);
		font: inherit;
		font-size: 16px;
		padding: 16px 18px;
		border-bottom: 1px solid var(--line);
	}
	.results {
		max-height: 340px;
		overflow-y: auto;
		padding: 6px;
	}
	.result {
		width: 100%;
		display: flex;
		flex-direction: column;
		gap: 2px;
		text-align: left;
		padding: 9px 12px;
		border-radius: 8px;
	}
	.result.on {
		background: var(--active);
		color: var(--active-text);
	}
	.rt {
		font-weight: 600;
	}
	.rs {
		font-size: 12.5px;
		color: var(--muted);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.result.on .rs {
		color: inherit;
		opacity: 0.75;
	}

	@media (max-width: 760px) {
		.app {
			grid-template-columns: 0 260px 1fr;
		}
		.sidebar {
			display: none;
		}
	}
</style>
