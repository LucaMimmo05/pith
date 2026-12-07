<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from './api';
	import Editor from './Editor.svelte';

	// The small capture window: type, press Esc, and the note is saved in your notes folder.
	let round = $state(0); // a new number gives a fresh, empty editor
	let content = '';
	let id: string | null = null;
	let timer: ReturnType<typeof setTimeout> | undefined;
	let chain: Promise<unknown> = Promise.resolve();
	let saved = $state(true);
	let ed = $state<ReturnType<typeof Editor>>();

	function queue() {
		const text = content;
		chain = chain.then(async () => {
			try {
				if (!text.trim() && id === null) return;
				if (id === null) id = (await api.create()).id;
				id = await api.save(id, text);
			} catch (e) {
				console.error('save failed', e);
			} finally {
				saved = timer === undefined;
			}
		});
	}

	function onEdit(v: string) {
		content = v;
		saved = false;
		clearTimeout(timer);
		timer = setTimeout(() => {
			timer = undefined;
			queue();
		}, 400);
	}

	async function done() {
		clearTimeout(timer);
		timer = undefined;
		queue();
		await chain;
		if (id !== null && !content.trim()) await api.discard(id).catch(() => {});
		content = '';
		id = null;
		saved = true;
		await api.hide();
		round++;
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' || ((e.ctrlKey || e.metaKey) && e.key === 'Enter')) {
			e.preventDefault();
			done();
		}
	}

	onMount(() => {
		const off = api.on('quick-show', async () => {
			if (id !== null || content) await done();
			round++;
		});
		// Showing the hidden window gives it focus again: put the cursor back in the note.
		const onFocus = () => ed?.focus();
		window.addEventListener('focus', onFocus);
		return () => {
			off.then((f) => f());
			window.removeEventListener('focus', onFocus);
		};
	});
</script>

<svelte:window onkeydown={onKey} />

<div class="quick">
	<div class="ed">
		{#key round}
			<Editor bind:this={ed} value="" onchange={onEdit} />
		{/key}
	</div>
	<footer>
		<span>{saved ? 'Saved' : 'Saving…'}</span>
		<span class="grow"></span>
		<span><kbd>Esc</kbd> save and close</span>
	</footer>
</div>

<style>
	.quick {
		display: flex;
		flex-direction: column;
		height: 100vh;
		background: var(--bg);
	}
	.ed {
		flex: 1;
		min-height: 0;
		padding-top: 12px;
	}
	footer {
		display: flex;
		align-items: center;
		gap: 8px;
		height: 34px;
		padding: 0 16px;
		border-top: 1px solid var(--line);
		color: var(--muted);
		font-size: 12px;
		flex: none;
	}
	.grow {
		flex: 1;
	}
	kbd {
		font-family: var(--sans);
		font-size: 11px;
		padding: 2px 7px;
		border-radius: 5px;
		background: var(--selected);
		color: var(--text);
	}
</style>
