<script lang="ts">
	import Main from '$lib/Main.svelte';
	import Quick from '$lib/Quick.svelte';

	// The quick-capture window loads this same page with ?quick=1.
	const quick = typeof location !== 'undefined' && new URLSearchParams(location.search).has('quick');
</script>

{#if quick}<Quick />{:else}<Main />{/if}
