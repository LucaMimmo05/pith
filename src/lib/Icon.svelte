<script lang="ts">
	const paths: Record<string, string> = {
		note: 'M5.5 3h6l4 4v9a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11.5 3v4h4',
		pin: 'M7 3h6l-1 5 3 3v1.5H5V11l3-3-1-5zM10 12.5V17',
		hash: 'M8.2 3.5 7 16.5M13 3.5l-1.2 13M4 7.5h12.5M3.5 12.5H16',
		trash: 'M4 6h12M8 6V4h4v2M6 6l.7 10h6.6L14 6M8.5 9v4.5M11.5 9v4.5',
		search: 'M9 3.5a5.5 5.5 0 1 0 0 11a5.5 5.5 0 1 0 0-11zM13.2 13.2L17 17',
		compose: 'M4 16h3l8.2-8.2a1.4 1.4 0 0 0 0-2l-1-1a1.4 1.4 0 0 0-2 0L4 13v3zM11 6l3 3',
		sidebar:
			'M4.5 4h11A1.5 1.5 0 0 1 17 5.5v9a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 3 14.5v-9A1.5 1.5 0 0 1 4.5 4zM7 4v12',
		list: 'M4 5.5h12M4 10h12M4 14.5h8',
		panel:
			'M4.5 4h11A1.5 1.5 0 0 1 17 5.5v9a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 3 14.5v-9A1.5 1.5 0 0 1 4.5 4zM8 4v12',
		more: 'M5 10h.01M10 10h.01M15 10h.01',
		info: 'M10 3a7 7 0 1 0 0 14a7 7 0 1 0 0-14zM10 9v4.5M10 6.6v.01',
		copy: 'M8 7.5h6.5a1 1 0 0 1 1 1V15a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V8.5a1 1 0 0 1 1-1zM12.5 7.5V5.5a1 1 0 0 0-1-1H5.5a1 1 0 0 0-1 1V12a1 1 0 0 0 1 1H7',
		check: 'M5 10.5l3.5 3.5L15 6.5',
		restore: 'M4.5 10a5.5 5.5 0 1 1 1.7 4M4.5 5v5h5',
		keyboard:
			'M4 5.5h12A1.5 1.5 0 0 1 17.5 7v6a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 13V7A1.5 1.5 0 0 1 4 5.5zM6 9h.01M9 9h.01M12 9h.01M15 9h.01M7 12h6',
		chevron: 'M8 5l5 5-5 5',
		close: 'M5.5 5.5l9 9M14.5 5.5l-9 9',
		plus: 'M10 4.5v11M4.5 10h11',
		folder: 'M3 6.5A1.5 1.5 0 0 1 4.5 5H8l1.8 2H15.5A1.5 1.5 0 0 1 17 8.5v6a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 3 14.5v-8z',
		sliders: 'M4 6h7M15 6h1M4 14h1M9 14h7M13 4v4M7 12v4',
		sort: 'M6 4v12M6 16l-2.5-2.5M6 16l2.5-2.5M14 16V4M14 4l-2.5 2.5M14 4l2.5 2.5',
		calendar:
			'M4.5 5h11a1 1 0 0 1 1 1v9.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM3.5 8.5h13M7 3.5v3M13 3.5v3',
		link: 'M8.5 11.5a3 3 0 0 0 4.2 0l2.3-2.3a3 3 0 0 0-4.2-4.2l-.8.8M11.5 8.5a3 3 0 0 0-4.2 0L5 10.8a3 3 0 0 0 4.2 4.2l.8-.8',
		file: 'M5.5 3h6l4 4v9a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM11.5 3v4h4M7.5 11h5M7.5 14h5'
	};

	let { name, size = 16 }: { name: keyof typeof paths | string; size?: number } = $props();
	const dots = $derived(name === 'more');
</script>

<svg
	viewBox="0 0 20 20"
	width={size}
	height={size}
	fill="none"
	stroke="currentColor"
	stroke-width={dots ? 2.6 : 1.5}
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden="true"
>
	<path d={paths[name]} />
</svg>
