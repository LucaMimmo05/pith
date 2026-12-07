<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { api } from '$lib/api';
	import Editor from '$lib/Editor.svelte';
	import Icon from '$lib/Icon.svelte';
	import { parse, search, snippet, type Note } from '$lib/notes';

	type View = 'all' | 'pinned' | 'trash';

	let notes = $state<Note[]>([]);
	let trashed = $state<Note[]>([]);
	let view = $state<View>('all');
	let tagFilter = $state<string | null>(null);
	let query = $state('');
	let selectedUid = $state<number | null>(null);
	let loaded = $state(false);

	let sidebarOpen = $state(true);
	let listOpen = $state(true);
	let menu = $state<'more' | 'info' | null>(null);
	let showKeys = $state(false);
	let toast = $state('');
	let confirmPurge = $state(false);
	let searchFocused = $state(false);

	let editor = $state<ReturnType<typeof Editor>>();
	let searchEl = $state<HTMLInputElement>();

	let uidCounter = 0;
	const toNote = (r: { id: string; content: string; modified: number; pinned: boolean }): Note => ({
		...r,
		uid: ++uidCounter
	});

	const inTrash = $derived(view === 'trash');
	const source = $derived(inTrash ? trashed : notes);
	const metas = $derived(new Map([...notes, ...trashed].map((n) => [n.uid, parse(n.content)])));
	const selected = $derived(source.find((n) => n.uid === selectedUid) ?? null);
	const selectedMeta = $derived(selected ? metas.get(selected.uid) : null);

	const tags = $derived.by(() => {
		const counts = new Map<string, number>();
		for (const n of notes) for (const t of metas.get(n.uid)?.tags ?? []) counts.set(t, (counts.get(t) ?? 0) + 1);
		return [...counts].sort((a, b) => a[0].localeCompare(b[0]));
	});
	const pinnedCount = $derived(notes.filter((n) => n.pinned).length);

	// A query searches every note, whatever tag or view is open (the trash only searches itself).
	const base = $derived(
		query.trim() && !inTrash
			? notes
			: source
					.filter((n) => view !== 'pinned' || n.pinned)
					.filter((n) => !tagFilter || metas.get(n.uid)?.tags.includes(tagFilter))
	);
	const listed = $derived(
		query.trim()
			? search(base, query, 200)
			: [...base].sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.modified - a.modified)
	);

	const heading = $derived(
		tagFilter ? `#${tagFilter}` : view === 'pinned' ? 'Pinned' : view === 'trash' ? 'Trash' : 'All notes'
	);
	const words = $derived(selected ? (selected.content.match(/\S+/g)?.length ?? 0) : 0);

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
		if (!selected || inTrash) return;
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

	function say(message: string) {
		toast = message;
		setTimeout(() => (toast = ''), 1600);
	}

	// ---- navigation ----
	async function select(uid: number | null) {
		if (uid === selectedUid) return;
		await flush();
		const prev = selectedUid;
		selectedUid = uid;
		confirmPurge = false;
		menu = null;
		if (!inTrash) await dropIfEmpty(prev);
	}

	async function go(next: View, tag: string | null = null) {
		await flush();
		const prev = selectedUid;
		if (!inTrash) await dropIfEmpty(prev);
		view = next;
		tagFilter = tag;
		query = '';
		menu = null;
		confirmPurge = false;
		if (next === 'trash') trashed = (await api.trash()).map(toNote);
		await tick();
		selectedUid = listed[0]?.uid ?? null;
	}

	function selectRelative(delta: number) {
		if (!listed.length) return;
		const i = listed.findIndex((n) => n.uid === selectedUid);
		const next = listed[Math.min(Math.max(i + delta, 0), listed.length - 1)];
		if (next) select(next.uid);
	}

	// ---- actions ----
	async function newNote() {
		if (inTrash) await go('all');
		await flush();
		query = '';
		if (selected && !selected.content.trim()) {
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
		if (!selected || inTrash) return;
		await flush();
		selected.pinned = !selected.pinned;
		await api.pin(selected.id, selected.pinned);
	}

	async function moveToTrash() {
		if (!selected || inTrash) return;
		await flush();
		const gone = selected;
		const idx = listed.findIndex((n) => n.uid === gone.uid);
		const next = listed[idx + 1] ?? listed[idx - 1] ?? null;
		await api.remove(gone.id);
		notes = notes.filter((n) => n.uid !== gone.uid);
		trashed = (await api.trash()).map(toNote);
		menu = null;
		selectedUid = next?.uid ?? null;
	}

	async function restore() {
		if (!selected || !inTrash) return;
		const gone = selected;
		const idx = listed.findIndex((n) => n.uid === gone.uid);
		const next = listed[idx + 1] ?? listed[idx - 1] ?? null;
		await api.restore(gone.id);
		trashed = trashed.filter((n) => n.uid !== gone.uid);
		notes = (await api.list()).map(toNote);
		selectedUid = next?.uid ?? null;
		say('Note restored');
	}

	async function purge() {
		if (!selected || !inTrash) return;
		if (!confirmPurge) {
			confirmPurge = true;
			setTimeout(() => (confirmPurge = false), 3000);
			return;
		}
		const gone = selected;
		const idx = listed.findIndex((n) => n.uid === gone.uid);
		const next = listed[idx + 1] ?? listed[idx - 1] ?? null;
		await api.purge(gone.id);
		trashed = trashed.filter((n) => n.uid !== gone.uid);
		confirmPurge = false;
		selectedUid = next?.uid ?? null;
	}

	async function copyText(text: string, done: string) {
		menu = null;
		try {
			await navigator.clipboard.writeText(text);
			say(done);
		} catch {
			say('Could not copy');
		}
	}

	async function hideWindow() {
		await flush();
		await dropIfEmpty(selectedUid);
		if (!selected && !inTrash) selectedUid = listed[0]?.uid ?? null;
		await api.hide();
	}

	function focusSearch() {
		listOpen = true;
		tick().then(() => {
			searchEl?.focus();
			searchEl?.select();
		});
	}

	function togglePanel(which: 'sidebar' | 'list') {
		if (which === 'sidebar') sidebarOpen = !sidebarOpen;
		else listOpen = !listOpen;
		localStorage.setItem('pith-panels', JSON.stringify({ sidebarOpen, listOpen }));
	}

	function onKey(e: KeyboardEvent) {
		const mod = e.ctrlKey || e.metaKey;
		const key = e.key.toLowerCase();
		if (mod && key === 'k') {
			e.preventDefault();
			focusSearch();
		} else if (mod && key === 'n') {
			e.preventDefault();
			newNote();
		} else if (mod && key === 'q') {
			e.preventDefault();
			flush().then(() => api.quit());
		} else if (mod && e.shiftKey && key === 'p') {
			e.preventDefault();
			togglePin();
		} else if (mod && key === '/') {
			e.preventDefault();
			showKeys = !showKeys;
		} else if (e.key === 'Escape') {
			e.preventDefault();
			if (showKeys) showKeys = false;
			else if (menu) menu = null;
			else if (searchFocused && query) query = '';
			else if (searchFocused) editor?.focus();
			else hideWindow();
		}
	}

	function onSearchKey(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			selectRelative(1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			selectRelative(-1);
		} else if (e.key === 'Enter') {
			e.preventDefault();
			editor?.focus();
		}
	}

	function onWindowClick(e: MouseEvent) {
		if (menu && !(e.target as Element).closest('[data-pop]')) menu = null;
	}

	onMount(() => {
		try {
			const saved = JSON.parse(localStorage.getItem('pith-panels') ?? '{}');
			sidebarOpen = saved.sidebarOpen ?? true;
			listOpen = saved.listOpen ?? true;
		} catch {}
		const unlisten: Promise<() => void>[] = [
			api.on('new-note', newNote),
			api.on('window-hidden', () => {
				flush();
			})
		];
		(async () => {
			notes = (await api.list()).map(toNote);
			trashed = (await api.trash()).map(toNote);
			loaded = true;
			if (await api.launchedWithNew()) await newNote();
			else selectedUid = listed[0]?.uid ?? null;
		})();
		return () => unlisten.forEach((p) => p.then((f) => f()));
	});
</script>

<svelte:window onkeydown={onKey} onclick={onWindowClick} />

<div class="app" style:grid-template-columns="{sidebarOpen ? '212px' : '0px'} {listOpen ? '300px' : '0px'} minmax(0, 1fr)">
	<aside class="sidebar" class:closed={!sidebarOpen} aria-label="Navigation">
		<div class="brand"><img src="/icon.svg" alt="" width="22" height="22" /><span>Pith</span></div>
		<nav>
			<button class="nav" class:on={view === 'all' && !tagFilter} onclick={() => go('all')}>
				<Icon name="note" /><span class="grow">All notes</span><span class="count">{notes.length}</span>
			</button>
			<button class="nav" class:on={view === 'pinned'} onclick={() => go('pinned')}>
				<Icon name="pin" /><span class="grow">Pinned</span><span class="count">{pinnedCount}</span>
			</button>
			<button class="nav" class:on={view === 'trash'} onclick={() => go('trash')}>
				<Icon name="trash" /><span class="grow">Trash</span><span class="count">{trashed.length}</span>
			</button>

			{#if tags.length}
				<div class="group">Tags</div>
				{#each tags as [tag, count] (tag)}
					<button class="nav tag" class:on={tagFilter === tag && view === 'all'} onclick={() => go('all', tagFilter === tag ? null : tag)}>
						<span class="hash">#</span><span class="grow">{tag}</span><span class="count">{count}</span>
					</button>
				{/each}
			{/if}
		</nav>
		<div class="foot">
			<button class="nav" onclick={() => (showKeys = true)}><Icon name="keyboard" /><span class="grow">Keyboard shortcuts</span></button>
			<div class="path">~/Notes</div>
		</div>
	</aside>

	<section class="list" class:closed={!listOpen} aria-label="Notes">
		<header>
			<button class="icon" title="Toggle sidebar" aria-label="Toggle sidebar" onclick={() => togglePanel('sidebar')}><Icon name="panel" /></button>
			<h2>{heading}</h2>
			<button class="icon" title="New note (Ctrl+N)" aria-label="New note" onclick={newNote}><Icon name="compose" /></button>
		</header>
		<label class="search">
			<Icon name="search" size={15} />
			<input
				bind:this={searchEl}
				bind:value={query}
				onkeydown={onSearchKey}
				onfocus={() => (searchFocused = true)}
				onblur={() => (searchFocused = false)}
				placeholder="Search all notes and tags"
				spellcheck="false"
				autocomplete="off"
			/>
		</label>
		<div class="scroll">
			{#each listed as n (n.uid)}
				{@const m = metas.get(n.uid)}
				<button class="note" class:on={n.uid === selectedUid} onclick={() => select(n.uid)}>
					<span class="title">{m?.title}</span>
					{#if n.pinned && !inTrash}<span class="pin" title="Pinned"><Icon name="pin" size={13} /></span>{/if}
					<span class="prev">{query.trim() ? snippet(n.content, query) : m?.preview || 'No additional text'}</span>
				</button>
			{/each}
			{#if loaded && !listed.length}
				<p class="empty">
					{#if query.trim()}No results for “{query.trim()}”.
					{:else if inTrash}Trash is empty.
					{:else if view === 'pinned'}No pinned notes.
					{:else if tagFilter}No notes with this tag.
					{:else}No notes yet.{/if}
				</p>
			{/if}
		</div>
	</section>

	<main class="pane">
		<div class="bar">
			<button class="icon" title="Toggle note list" aria-label="Toggle note list" onclick={() => togglePanel('list')}><Icon name="panel" /></button>
			<span class="grow"></span>
			{#if selected && inTrash}
				<span class="badge">In trash</span>
				<button class="text" onclick={restore}><Icon name="restore" size={15} />Restore</button>
				<button class="text danger" class:armed={confirmPurge} onclick={purge}>
					<Icon name="trash" size={15} />{confirmPurge ? 'Click again to delete' : 'Delete forever'}
				</button>
			{:else if selected}
				<button class="icon" class:open={menu === 'more'} data-pop title="More" aria-label="More actions" aria-expanded={menu === 'more'} onclick={() => (menu = menu === 'more' ? null : 'more')}>
					<Icon name="more" />
				</button>
				<button class="icon" class:open={menu === 'info'} data-pop title="Note info" aria-label="Note info" aria-expanded={menu === 'info'} onclick={() => (menu = menu === 'info' ? null : 'info')}>
					<Icon name="info" />
				</button>
			{/if}
		</div>

		{#if menu === 'more' && selected}
			<div class="popover" data-pop role="menu">
				<button role="menuitemcheckbox" aria-checked={selected.pinned} onclick={togglePin}>
					<span>Pin to top</span><span class="box" class:checked={selected.pinned}>{#if selected.pinned}<Icon name="check" size={13} />{/if}</span>
				</button>
				<button role="menuitem" onclick={() => copyText(selected.content, 'Markdown copied')}><span>Copy as Markdown</span><Icon name="copy" size={15} /></button>
				<button role="menuitem" onclick={async () => copyText(await api.path(selected.id), 'Path copied')}><span>Copy file path</span><Icon name="copy" size={15} /></button>
				<div class="sep"></div>
				<button role="menuitem" class="danger" onclick={moveToTrash}><span>Move to trash</span><Icon name="trash" size={15} /></button>
			</div>
		{:else if menu === 'info' && selected}
			<div class="popover info" data-pop>
				<dl>
					<dt>Words</dt><dd>{words}</dd>
					<dt>Characters</dt><dd>{selected.content.length}</dd>
					<dt>Modified</dt><dd>{new Date(selected.modified * 1000).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' })}</dd>
					<dt>File</dt><dd class="file">{selected.id}.md</dd>
				</dl>
			</div>
		{/if}

		<div class="editor">
			{#if selected}
				{#key selected.uid}
					<Editor bind:this={editor} value={selected.content} onchange={onEdit} readonly={inTrash} autofocus={!searchFocused} />
				{/key}
			{:else if loaded}
				<div class="blank">
					<p>{inTrash ? 'Select a note to preview it.' : 'No note selected'}</p>
					{#if !inTrash}<button class="primary" onclick={newNote}>New note</button>{/if}
				</div>
			{/if}
		</div>

		<footer class="crumbs">
			<span>{heading}</span>
			{#if selected}
				<Icon name="chevron" size={13} /><span class="current">{selectedMeta?.title}</span>
				<span class="grow"></span><span>{words} {words === 1 ? 'word' : 'words'}</span>
			{/if}
		</footer>
	</main>
</div>

{#if showKeys}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={() => (showKeys = false)}>
		<div class="dialog" role="dialog" tabindex="-1" aria-label="Keyboard shortcuts" onclick={(e) => e.stopPropagation()}>
			<header>
				<h3>Keyboard shortcuts</h3>
				<button class="icon" aria-label="Close" onclick={() => (showKeys = false)}><Icon name="close" /></button>
			</header>
			<dl class="keys">
				<dt>New note</dt><dd><kbd>Ctrl</kbd><kbd>N</kbd></dd>
				<dt>Search</dt><dd><kbd>Ctrl</kbd><kbd>K</kbd></dd>
				<dt>Pin or unpin</dt><dd><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>P</kbd></dd>
				<dt>Hide the window</dt><dd><kbd>Esc</kbd></dd>
				<dt>Quit Pith</dt><dd><kbd>Ctrl</kbd><kbd>Q</kbd></dd>
				<dt>This list</dt><dd><kbd>Ctrl</kbd><kbd>/</kbd></dd>
			</dl>
		</div>
	</div>
{/if}

{#if toast}<div class="toast" role="status">{toast}</div>{/if}

<style>
	.app {
		display: grid;
		height: 100vh;
		transition: grid-template-columns 0.18s ease;
	}
	.grow {
		flex: 1;
		min-width: 0;
	}

	/* shared controls */
	.icon {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 8px;
		color: var(--muted);
		flex: none;
	}
	.icon:hover,
	.icon.open {
		background: var(--hover);
		color: var(--text);
	}
	.icon:active {
		transform: scale(0.94);
		background: var(--press);
	}

	/* sidebar */
	.sidebar {
		background: var(--sidebar);
		border-right: 1px solid var(--line);
		display: flex;
		flex-direction: column;
		padding: 14px 10px 10px;
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	.sidebar.closed,
	.list.closed {
		visibility: hidden;
		border-right-color: transparent;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 9px;
		padding: 2px 10px 16px;
		font-weight: 700;
		font-size: 14.5px;
		letter-spacing: -0.01em;
		white-space: nowrap;
	}
	nav {
		flex: 1;
		overflow-y: auto;
		min-height: 0;
	}
	.nav {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 10px;
		height: 32px;
		padding: 0 10px;
		border-radius: 8px;
		text-align: left;
		color: var(--text);
		white-space: nowrap;
	}
	.nav :global(svg) {
		color: var(--muted);
		flex: none;
	}
	.nav:hover {
		background: var(--hover);
	}
	.nav:active {
		background: var(--press);
	}
	.nav.on {
		background: var(--selected);
	}
	.nav.on :global(svg) {
		color: var(--text);
	}
	.count {
		color: var(--muted);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.group {
		margin: 18px 10px 6px;
		font-size: 12px;
		font-weight: 600;
		color: var(--muted);
	}
	.tag .hash {
		width: 16px;
		text-align: center;
		color: var(--faint);
	}
	.tag .grow {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.foot {
		border-top: 1px solid var(--line);
		padding-top: 8px;
		margin-top: 8px;
	}
	.path {
		padding: 4px 10px 0;
		font-size: 12px;
		color: var(--faint);
	}

	/* list */
	.list {
		background: var(--list);
		border-right: 1px solid var(--line);
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	.list header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		height: 48px;
		padding: 0 10px;
		flex: none;
	}
	h2 {
		margin: 0;
		font-size: 13.5px;
		font-weight: 600;
		white-space: nowrap;
	}
	.search {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 0 12px 8px;
		height: 34px;
		padding: 0 11px;
		border-radius: 9px;
		background: var(--bg);
		border: 1px solid var(--line);
		color: var(--muted);
		flex: none;
		transition: border-color 0.12s;
	}
	.search:focus-within {
		border-color: var(--accent);
		color: var(--text);
	}
	.search input {
		flex: 1;
		min-width: 0;
		border: 0;
		outline: 0;
		background: transparent;
		color: var(--text);
	}
	.search input::placeholder {
		color: var(--muted);
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: 0 8px 12px;
	}
	.note {
		position: relative;
		width: 100%;
		display: block;
		text-align: left;
		padding: 10px 12px;
		border-radius: 9px;
		margin-bottom: 2px;
	}
	.note:hover {
		background: var(--hover);
	}
	.note.on {
		background: var(--selected);
	}
	.title {
		display: block;
		font-weight: 600;
		padding-right: 18px;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.prev {
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		margin-top: 3px;
		font-size: 12.5px;
		line-height: 1.45;
		color: var(--muted);
	}
	.pin {
		position: absolute;
		top: 11px;
		right: 11px;
		color: var(--green);
		display: grid;
	}
	.empty {
		color: var(--muted);
		text-align: center;
		padding: 28px 16px;
		margin: 0;
	}

	/* editor pane */
	.pane {
		position: relative;
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		background: var(--bg);
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 4px;
		height: 48px;
		padding: 0 12px;
		border-bottom: 1px solid var(--line);
		flex: none;
	}
	.editor {
		flex: 1;
		min-height: 0;
		padding-top: 22px;
	}
	.badge {
		font-size: 12px;
		color: var(--muted);
		padding-right: 6px;
	}
	.text {
		display: flex;
		align-items: center;
		gap: 6px;
		height: 30px;
		padding: 0 11px;
		border-radius: 8px;
		color: var(--text);
	}
	.text:hover {
		background: var(--hover);
	}
	.text:active {
		background: var(--press);
		transform: scale(0.97);
	}
	.text.danger {
		color: var(--red);
	}
	.text.danger.armed {
		background: var(--red);
		color: #fff;
	}
	.crumbs {
		display: flex;
		align-items: center;
		gap: 6px;
		height: 40px;
		padding: 0 18px;
		border-top: 1px solid var(--line);
		color: var(--muted);
		font-size: 12.5px;
		flex: none;
		white-space: nowrap;
	}
	.crumbs .current {
		color: var(--text);
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
		flex: 0 1 auto;
	}
	.crumbs :global(svg) {
		color: var(--faint);
		flex: none;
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
		background: var(--accent);
		color: var(--accent-ink);
		padding: 8px 16px;
		border-radius: 9px;
		font-weight: 600;
	}
	.primary:hover {
		filter: brightness(1.08);
	}
	.primary:active {
		transform: scale(0.97);
	}

	/* popovers */
	.popover {
		position: absolute;
		top: 44px;
		right: 12px;
		z-index: 5;
		width: 224px;
		padding: 6px;
		background: var(--raised);
		border: 1px solid var(--line);
		border-radius: 12px;
		box-shadow: var(--shadow);
	}
	.popover button {
		width: 100%;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		height: 34px;
		padding: 0 10px;
		border-radius: 7px;
		text-align: left;
	}
	.popover button:hover {
		background: var(--hover);
	}
	.popover button :global(svg) {
		color: var(--muted);
	}
	.popover .danger,
	.popover .danger :global(svg) {
		color: var(--red);
	}
	.sep {
		height: 1px;
		background: var(--line);
		margin: 5px 4px;
	}
	.box {
		display: grid;
		place-items: center;
		width: 17px;
		height: 17px;
		border-radius: 5px;
		border: 1.5px solid var(--faint);
	}
	.box.checked {
		background: var(--green);
		border-color: var(--green);
	}
	.box.checked :global(svg) {
		color: #fff;
	}
	.info dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 8px 14px;
		margin: 0;
		padding: 8px 10px;
	}
	.info dt {
		color: var(--muted);
	}
	.info dd {
		margin: 0;
		text-align: right;
	}
	.info .file {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* shortcuts dialog */
	.overlay {
		position: fixed;
		inset: 0;
		background: rgba(0, 0, 0, 0.45);
		display: grid;
		place-items: center;
		z-index: 10;
	}
	.dialog {
		width: min(400px, 90vw);
		background: var(--raised);
		border: 1px solid var(--line);
		border-radius: 14px;
		box-shadow: var(--shadow);
		padding: 8px 18px 18px;
	}
	.dialog header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		height: 44px;
	}
	h3 {
		margin: 0;
		font-size: 14px;
	}
	.keys {
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 12px 16px;
		margin: 8px 0 0;
	}
	.keys dt {
		color: var(--muted);
	}
	.keys dd {
		margin: 0;
		display: flex;
		gap: 4px;
		justify-content: flex-end;
	}
	kbd {
		font-family: var(--sans);
		font-size: 11.5px;
		min-width: 22px;
		text-align: center;
		padding: 2px 7px;
		border-radius: 5px;
		background: var(--selected);
		color: var(--text);
	}

	.toast {
		position: fixed;
		left: 50%;
		bottom: 56px;
		transform: translateX(-50%);
		background: var(--raised);
		border: 1px solid var(--line);
		border-radius: 9px;
		box-shadow: var(--shadow);
		padding: 8px 14px;
		z-index: 20;
	}

	@media (max-width: 760px) {
		.sidebar {
			display: none;
		}
	}
</style>
