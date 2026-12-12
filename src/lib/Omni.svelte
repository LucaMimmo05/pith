<script lang="ts">
	import { onMount, tick } from 'svelte';
	import Icon from './Icon.svelte';
	import { omniSearch, type Segment } from './omni';
	import { parse, tagColour, folderOf, type Note } from './notes';

	let {
		notes,
		onopen,
		onclose
	}: {
		notes: Note[];
		/** `find` is the text to highlight in the note, empty when you just picked a recent note. */
		onopen: (uid: number, find: string) => void;
		onclose: () => void;
	} = $props();

	let query = $state('');
	let index = $state(0);
	let input: HTMLInputElement;
	let list: HTMLDivElement;

	type Row = { uid: number; title: Segment[]; lines: Segment[][]; find: string; tag?: string; when?: string; folder: string };

	const rows = $derived.by((): Row[] => {
		if (!query.trim()) {
			return [...notes]
				.sort((a, b) => b.modified - a.modified)
				.slice(0, 8)
				.map((n) => {
					const m = parse(n.content);
					return {
						uid: n.uid,
						title: [{ text: m.title, hit: false }],
						lines: m.preview ? [[{ text: m.preview.slice(0, 120), hit: false }]] : [],
						find: '',
						tag: m.tags[0],
						folder: folderOf(n.id)
					};
				});
		}
		return omniSearch(notes, query).map((h) => ({
			uid: h.note.uid,
			title: h.title,
			lines: h.lines,
			find: h.find,
			tag: parse(h.note.content).tags[0],
			folder: folderOf(h.note.id)
		}));
	});

	$effect(() => {
		query;
		index = 0;
	});

	async function move(delta: number) {
		if (!rows.length) return;
		index = (index + delta + rows.length) % rows.length;
		await tick();
		list?.querySelector('.row.on')?.scrollIntoView({ block: 'nearest' });
	}

	function choose(i = index) {
		const r = rows[i];
		if (r) onopen(r.uid, r.find);
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') {
			e.preventDefault();
			move(1);
		} else if (e.key === 'ArrowUp') {
			e.preventDefault();
			move(-1);
		} else if (e.key === 'Enter') {
			e.preventDefault();
			choose();
		} else if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			onclose();
		}
	}

	onMount(() => input.focus());
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="omni-overlay" onclick={onclose}>
	<div class="omni" role="dialog" tabindex="-1" aria-label="Search notes" onclick={(e) => e.stopPropagation()}>
		<label class="field">
			<Icon name="search" size={17} />
			<input
				bind:this={input}
				bind:value={query}
				onkeydown={onKey}
				placeholder="Search every note"
				aria-label="Search every note"
				spellcheck="false"
				autocomplete="off"
			/>
			{#if query}<button class="clear" aria-label="Clear" onclick={() => { query = ''; input.focus(); }}><Icon name="close" size={14} /></button>{/if}
		</label>

		<div class="results" bind:this={list}>
			{#if !query.trim()}<div class="label">Recent</div>{/if}
			{#each rows as r, i (r.uid)}
				<button class="row" class:on={i === index} onmousemove={() => (index = i)} onclick={() => choose(i)}>
					<span class="mk" style:--c={tagColour(r.tag)}></span>
					<span class="text">
						<span class="t">{#each r.title as s}{#if s.hit}<mark>{s.text}</mark>{:else}{s.text}{/if}{/each}{#if r.folder}<span class="where">{r.folder.split('/').join(' › ')}</span>{/if}</span>
						{#each r.lines as line}
							<span class="s">{#each line as s}{#if s.hit}<mark>{s.text}</mark>{:else}{s.text}{/if}{/each}</span>
						{/each}
					</span>
				</button>
			{/each}
			{#if query.trim() && !rows.length}
				<p class="none">No notes match “{query.trim()}”.</p>
			{/if}
		</div>

		<footer>
			<span><kbd>↑</kbd><kbd>↓</kbd> move</span>
			<span><kbd>Enter</kbd> open</span>
			<span class="grow"></span>
			<span class="tips"><code>"exact phrase"</code> <code>-skip</code> <code>tag:name</code></span>
		</footer>
	</div>
</div>

<style>
	.omni-overlay {
		position: fixed;
		inset: 0;
		z-index: 30;
		background: rgba(0, 0, 0, 0.45);
		display: flex;
		justify-content: center;
		align-items: flex-start;
		padding-top: 12vh;
	}
	.omni {
		width: min(640px, 92vw);
		max-height: 70vh;
		display: flex;
		flex-direction: column;
		background: var(--raised);
		border: 1px solid var(--selected-line);
		border-radius: 14px;
		box-shadow: var(--shadow);
		overflow: hidden;
	}
	.field {
		display: flex;
		align-items: center;
		gap: 10px;
		height: 54px;
		padding: 0 16px;
		border-bottom: 1px solid var(--line);
		color: var(--muted);
		flex: none;
	}
	.field input {
		flex: 1;
		min-width: 0;
		border: 0;
		outline: 0;
		background: transparent;
		color: var(--text);
		font-size: 16px;
	}
	.field input::placeholder {
		color: var(--faint);
	}
	.clear {
		display: grid;
		place-items: center;
		width: 24px;
		height: 24px;
		border-radius: 6px;
		color: var(--muted);
	}
	.clear:hover {
		background: var(--hover);
		color: var(--text);
	}
	.results {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: 6px;
	}
	.label {
		margin: 8px 10px 4px;
		font-size: 12px;
		color: var(--muted);
	}
	.row {
		width: 100%;
		display: flex;
		gap: 12px;
		align-items: flex-start;
		text-align: left;
		padding: 10px 12px;
		border-radius: 10px;
	}
	.row.on {
		background: var(--hover);
		box-shadow: inset 2px 0 0 var(--accent);
	}
	.mk {
		--c: var(--faint);
		width: 12px;
		height: 12px;
		margin-top: 4px;
		border-radius: 50%;
		border: 1.5px solid var(--c);
		display: grid;
		place-items: center;
		flex: none;
	}
	.mk::after {
		content: '';
		width: 4px;
		height: 4px;
		border-radius: 50%;
		background: var(--c);
	}
	.text {
		min-width: 0;
		flex: 1;
		display: grid;
		gap: 3px;
	}
	.t {
		font-weight: 500;
		font-size: 14px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.s {
		font-size: 12.5px;
		line-height: 1.45;
		color: var(--muted);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.where {
		margin-left: 10px;
		font-size: 11.5px;
		font-weight: 400;
		color: var(--faint);
	}
	mark {
		background: color-mix(in srgb, var(--accent) 28%, transparent);
		color: var(--text);
		border-radius: 3px;
		padding: 0 1px;
	}
	.none {
		margin: 0;
		padding: 28px 16px;
		text-align: center;
		color: var(--muted);
	}
	footer {
		display: flex;
		align-items: center;
		gap: 16px;
		height: 38px;
		padding: 0 16px;
		border-top: 1px solid var(--line);
		color: var(--muted);
		font-size: 12px;
		flex: none;
	}
	.grow {
		flex: 1;
	}
	footer kbd {
		margin-right: 3px;
		font-family: var(--sans);
		font-size: 11px;
		padding: 2px 6px;
		border-radius: 5px;
		background: var(--selected);
		color: var(--text);
	}
	.tips code {
		font-family: var(--mono);
		font-size: 11.5px;
		margin-left: 8px;
		color: var(--muted);
	}
	/* On a phone the search sits at the bottom, in reach of the thumb, with results above it. */
	@media (max-width: 760px) {
		.omni-overlay {
			align-items: flex-end;
			padding-top: 0;
		}
		.omni {
			width: 100%;
			max-height: 82dvh;
			flex-direction: column-reverse;
			border-radius: 18px 18px 0 0;
			border-bottom: 0;
		}
		.field {
			height: 60px;
			border-bottom: 0;
			border-top: 1px solid var(--line);
		}
	}
</style>
