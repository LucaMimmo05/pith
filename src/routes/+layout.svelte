<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { applySettings, loadSettings } from '$lib/settings';

	let { children } = $props();

	// Both windows share the settings; a change in one reaches the other.
	onMount(() => {
		applySettings(loadSettings());
		const onStorage = () => applySettings(loadSettings());
		window.addEventListener('storage', onStorage);
		return () => window.removeEventListener('storage', onStorage);
	});
</script>

{@render children()}
