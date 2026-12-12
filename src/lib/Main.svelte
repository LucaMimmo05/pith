<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { api, type Version } from '$lib/api';
	import Editor from '$lib/Editor.svelte';
	import Icon from '$lib/Icon.svelte';
	import { marked } from 'marked';
	import Omni from '$lib/Omni.svelte';
	import { parse, tagColour, folderOf, nameOf, inFolder, type Note } from '$lib/notes';
	import { loadSettings, saveSettings, newerVersion, dismissUpdate, type Settings } from '$lib/settings';

	type View = 'all' | 'pinned' | 'trash';

	let notes = $state<Note[]>([]);
	let trashed = $state<Note[]>([]);
	let view = $state<View>('all');
	let tagFilter = $state<string | null>(null);
	let selectedUid = $state<number | null>(null);
	let loaded = $state(false);

	let sidebarOpen = $state(true);
	let listOpen = $state(true);
	let menu = $state<'more' | 'info' | 'tag' | 'sort' | null>(null);
	let tagInput = $state('');
	let tagEl = $state<HTMLInputElement>();
	let showSettings = $state(false);
	let showOmni = $state(false);
	let showRename = $state(false);
	let showHistory = $state(false);
	// folders: real sub-folders of the notes folder
	let folders = $state<string[]>([]);
	let folderFilter = $state<string | null>(null);
	let openFolders = $state<string[]>([]);
	let dropOn = $state<string | null>(null); // folder ('' for the top) a note is being dragged over
	let dragUid: number | null = null;
	let dirDlg = $state<{ mode: 'new' | 'rename'; path: string } | null>(null);
	let dirName = $state('');
	let dirErr = $state('');
	let showMove = $state(false);
	let moveQuery = $state('');
	let moveIndex = $state(0);
	let versions = $state<Version[]>([]);
	let pickedTime = $state<number | null>(null);
	let pickedText = $state('');
	let renameInput = $state('');
	let settings = $state<Settings>(loadSettings());
	let autostart = $state(false);
	let newVersion = $state('');
	let folderInput = $state('');
	let folderError = $state('');
	let folderPath = $state('');
	let platform = $state('linux');
	// Phone layout: one screen at a time (the note list or a note), the sidebar as a drawer.
	let mobile = $state(false);
	let screen = $state<'list' | 'note'>('list');
	let drawer = $state(false);
	let home = $state('');
	// Shortens the home folder to `~`, on any OS.
	function tilde(p: string) {
		if (!home) return p;
		const win = platform === 'windows';
		const norm = (x: string) => (win ? x.replace(/\\/g, '/').toLowerCase() : x);
		const h = norm(home).replace(/\/+$/, '');
		const q = norm(p);
		return q === h || q.startsWith(h + '/') ? '~' + p.slice(h.length) : p;
	}
	let showKeys = $state(false);
	let toast = $state('');
	let confirmPurge = $state(false);
	let notesDir = $state('~/Notes');
	let status = $state<'saved' | 'saving'>('saved');

	function focusSelect(el: HTMLInputElement) {
		el.focus();
		el.select();
	}

	let editor = $state<ReturnType<typeof Editor>>();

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
	const tint = $derived(tagColour(selectedMeta?.tags[0]));
	const filePath = $derived(
		selected ? `${notesDir}/${inTrash ? '.trash/' : ''}${selected.id}.md` : ''
	);

	const tags = $derived.by(() => {
		const counts = new Map<string, number>();
		for (const n of notes) for (const t of metas.get(n.uid)?.tags ?? []) counts.set(t, (counts.get(t) ?? 0) + 1);
		return [...counts].sort((a, b) => a[0].localeCompare(b[0]));
	});
	const pinnedCount = $derived(notes.filter((n) => n.pinned).length);

	// the sidebar tree: a folder shows only when every folder above it is open
	const folderRows = $derived.by(() => {
		const counts = new Map<string, number>();
		for (const n of notes) {
			const parts = folderOf(n.id).split('/').filter(Boolean);
			for (let i = 1; i <= parts.length; i++) {
				const f = parts.slice(0, i).join('/');
				counts.set(f, (counts.get(f) ?? 0) + 1);
			}
		}
		return folders
			.filter((f) => {
				const up = folderOf(f);
				return !up || up.split('/').every((_, i, a) => openFolders.includes(a.slice(0, i + 1).join('/')));
			})
			.map((f) => ({
				path: f,
				name: nameOf(f),
				depth: f.split('/').length - 1,
				kids: folders.some((x) => folderOf(x) === f),
				count: counts.get(f) ?? 0
			}));
	});
	const crumb = $derived(folderFilter && folderFilter.includes('/') ? folderFilter.split('/').join(' › ') : '');

	const base = $derived(
		source
			.filter((n) => view !== 'pinned' || n.pinned)
			.filter((n) => !tagFilter || metas.get(n.uid)?.tags.includes(tagFilter))
			.filter((n) => folderFilter === null || inFolder(folderOf(n.id), folderFilter))
	);

	function dayLabel(secs: number): string {
		const today = new Date().setHours(0, 0, 0, 0);
		const days = Math.floor((today - new Date(secs * 1000).setHours(0, 0, 0, 0)) / 86_400_000);
		if (days <= 0) return 'Today';
		if (days === 1) return 'Yesterday';
		if (days <= 7) return 'Previous 7 days';
		if (days <= 30) return 'Previous 30 days';
		return new Date(secs * 1000).toLocaleDateString('en-GB', { month: 'long', year: 'numeric' });
	}

	// The list is grouped by when a note was last changed (or just A to Z), with pinned notes on top.
	const groups = $derived.by(() => {
		const byTitle = settings.sort === 'title';
		const pool = [...base].sort((a, b) =>
			byTitle
				? (metas.get(a.uid)?.title ?? a.id).localeCompare(metas.get(b.uid)?.title ?? b.id, undefined, { sensitivity: 'base', numeric: true })
				: b.modified - a.modified
		);
		const out: { label: string; items: Note[] }[] = [];
		for (const n of pool) {
			const label = n.pinned && !inTrash && view !== 'pinned' ? 'Pinned' : byTitle ? 'Notes' : dayLabel(n.modified);
			let g = out.find((x) => x.label === label);
			if (!g) out.push((g = { label, items: [] }));
			g.items.push(n);
		}
		return out.sort((a, b) => Number(b.label === 'Pinned') - Number(a.label === 'Pinned'));
	});
	const listed = $derived(groups.flatMap((g) => g.items));

	// Notes that link to this one with [[its title]].
	const backlinks = $derived.by(() => {
		if (!selected || inTrash) return [];
		const keys = new Set([(selectedMeta?.title ?? '').toLowerCase(), selected.id.toLowerCase(), nameOf(selected.id).toLowerCase()]);
		return notes.filter((n) => {
			if (n.uid === selected.uid) return false;
			for (const m of n.content.matchAll(/\[\[([^\]\n]+)\]\]/g)) if (keys.has(m[1].trim().toLowerCase())) return true;
			return false;
		});
	});

	const heading = $derived(
		tagFilter ? `#${tagFilter}` : folderFilter ? nameOf(folderFilter) : view === 'pinned' ? 'Pinned' : view === 'trash' ? 'Trash' : 'All notes'
	);
	const words = $derived(selected ? (selected.content.match(/\S+/g)?.length ?? 0) : 0);

	// ---- saving: one save at a time, always with the latest id and content ----
	let saveTimer: ReturnType<typeof setTimeout> | undefined;
	let chain: Promise<unknown> = Promise.resolve();
	let dirtyUid: number | null = null;
	let inflight = 0;

	function queueSave(uid: number) {
		inflight++;
		status = 'saving';
		chain = chain
			.then(async () => {
				const n = notes.find((x) => x.uid === uid);
				if (!n) return;
				try {
					n.id = await api.save(n.id, n.content);
				} catch (e) {
					console.error('save failed', e);
				}
			})
			.finally(() => {
				inflight--;
				if (inflight === 0 && dirtyUid === null && saveTimer === undefined) status = 'saved';
			});
		return chain;
	}

	function onEdit(value: string) {
		if (!selected || inTrash) return;
		quiet();
		selected.content = value;
		selected.modified = Math.floor(Date.now() / 1000);
		dirtyUid = selected.uid;
		status = 'saving';
		clearTimeout(saveTimer);
		const uid = selected.uid;
		saveTimer = setTimeout(() => {
			saveTimer = undefined;
			dirtyUid = null;
			queueSave(uid);
		}, 400);
	}

	async function flush() {
		clearTimeout(saveTimer);
		saveTimer = undefined;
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

	// ---- changes made outside Pith ----
	// Our own writes pause the check for a moment so a half-finished save is never mistaken for an edit.
	let quietUntil = 0;
	const quiet = () => (quietUntil = Date.now() + 1500);

	function merge(current: Note[], fresh: { id: string; content: string; modified: number; pinned: boolean }[]) {
		const byId = new Map(current.map((n) => [n.id, n]));
		let changed = fresh.length !== current.length;
		const next = fresh.map((r) => {
			const old = byId.get(r.id);
			if (!old) {
				changed = true;
				return toNote(r);
			}
			if (old.content !== r.content || old.pinned !== r.pinned || old.modified !== r.modified) {
				old.content = r.content;
				old.pinned = r.pinned;
				old.modified = r.modified;
				changed = true;
			}
			return old;
		});
		return changed ? next : current;
	}

	async function refresh() {
		if (!loaded || Date.now() < quietUntil || inflight > 0 || saveTimer !== undefined || dirtyUid !== null) return;
		try {
			const [fresh, gone, fol] = await Promise.all([api.list(), api.trash(), api.folders().catch(() => folders)]);
			if (Date.now() < quietUntil || inflight > 0 || saveTimer !== undefined || dirtyUid !== null) return;
			const before = selected?.content;
			notes = merge(notes, fresh);
			trashed = merge(trashed, gone);
			if (fol.join('\n') !== folders.join('\n')) folders = fol;
			if (selectedUid !== null && !source.some((n) => n.uid === selectedUid)) selectedUid = listed[0]?.uid ?? null;
			else if (selected && !inTrash && selected.content !== before) editor?.setValue(selected.content);
		} catch {
			// the folder may be briefly unavailable; try again on the next tick
		}
	}

	// ---- tags, links, export, folder ----
	const existingTags = $derived(
		tags.map(([t]) => t).filter((t) => !selectedMeta?.tags.some((x) => x.toLowerCase() === t.toLowerCase()))
	);

	async function openTagMenu() {
		tagInput = '';
		menu = 'tag';
		await tick();
		tagEl?.focus();
	}

	function addTag(raw: string) {
		const tag = raw.trim().replace(/^#+/, '').replace(/\s+/g, '-').replace(/[^\p{L}\p{N}_-]/gu, '');
		if (!tag || !selected || inTrash) return;
		menu = null;
		editor?.addTag(tag);
	}

	/** Opens today's note, titled like "Tuesday, 8 December 2026", creating it the first time. */
	async function openDaily() {
		const d = new Date();
		const pad = (n: number) => String(n).padStart(2, '0');
		const day = d.toLocaleDateString('en-US', { weekday: 'long' });
		const month = d.toLocaleDateString('en-US', { month: 'long' });
		const title = `${day}, ${d.getDate()} ${month} ${d.getFullYear()}`;
		const oldTitle = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`; // earlier versions
		if (inTrash || tagFilter || folderFilter !== null || view !== 'all') await go('all');
		const has = (t: string) => notes.some((n) => (metas.get(n.uid)?.title ?? n.id).toLowerCase() === t.toLowerCase());
		await openByTitle(!has(title) && has(oldTitle) ? oldTitle : title);
	}

	async function openByTitle(title: string) {
		const key = title.toLowerCase();
		const hit = notes.find((n) => (metas.get(n.uid)?.title ?? n.id).toLowerCase() === key || n.id.toLowerCase() === key || nameOf(n.id).toLowerCase() === key);
		if (hit) return select(hit.uid);
		// A link to a note that doesn't exist yet creates it.
		await flush();
		const created = toNote(await api.create());
		created.content = `# ${title}\n\n`;
		const prev = selectedUid;
		notes = [created, ...notes];
		selectedUid = created.uid;
		screen = 'note';
		quiet();
		await queueSave(created.uid);
		await dropIfEmpty(prev);
		say('Note created');
	}

	const escapeHtml = (t: string) => t.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

	/** The note as HTML, with pasted images embedded so it stands on its own. */
	async function renderBody(content: string) {
		const plain = content.replace(/\[\[([^\]\n]+)\]\]/g, '$1'); // [[links]] become plain titles
		let body = marked.parse(plain, { async: false, gfm: true }) as string;
		for (const path of new Set([...body.matchAll(/src="(attachments\/[^"]+)"/g)].map((m) => m[1]))) {
			try {
				body = body.split(`src="${path}"`).join(`src="${await api.attachment(path)}"`);
			} catch {}
		}
		return body;
	}

	let printHtml = $state('');

	async function exportPdf() {
		if (!selected) return;
		menu = null;
		const title = metas.get(selected.uid)?.title ?? selected.id;
		try {
			printHtml = await renderBody(selected.content);
			await tick();
			await new Promise((r) => setTimeout(r, 400)); // let images decode before printing
			const path = await api.exportPdf(title);
			say(`Saved to ${tilde(path)}`);
		} catch {
			say('Could not export');
		}
	}

	async function exportHtml() {
		if (!selected) return;
		menu = null;
		const title = metas.get(selected.uid)?.title ?? selected.id;
		const body = await renderBody(selected.content);
		const html = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
<style>
body{font:16px/1.7 system-ui,-apple-system,'Segoe UI',Ubuntu,sans-serif;color:#1f1e1c;max-width:720px;margin:48px auto;padding:0 24px}
h1,h2,h3{line-height:1.3}h1{font-size:2rem}a{color:#946400}img{max-width:100%;border-radius:10px}
code{background:#f1efea;padding:.1em .35em;border-radius:4px;font-size:.92em}pre{background:#f1efea;padding:14px;border-radius:10px;overflow:auto}pre code{background:none;padding:0}
blockquote{margin:0;padding-left:16px;border-left:3px solid #f2c14e;color:#76736c}
</style></head><body>
${body}
</body></html>`;
		try {
			const path = await api.exportNote(title, 'html', html);
			say(`Saved to ${tilde(path)}`);
		} catch {
			say('Could not export');
		}
	}

	async function openSettings() {
		folderInput = folderPath || notesDir;
		folderError = '';
		showSettings = true;
		autostart = await api.autostart().catch(() => false);
	}

	function change(patch: Partial<Settings>) {
		settings = { ...settings, ...patch };
		saveSettings(settings);
		if ('trashDays' in patch) emptyOldTrash();
	}

	async function toggleAutostart() {
		const next = !autostart;
		try {
			await api.setAutostart(next);
			autostart = next;
		} catch {
			say('Could not change start at login');
		}
	}

	async function emptyOldTrash() {
		if (settings.trashDays <= 0) return;
		try {
			if (await api.purgeOldTrash(settings.trashDays)) trashed = (await api.trash()).map(toNote);
		} catch {}
	}

	// ---- version history ----
	const whenText = (secs: number) =>
		new Date(secs * 1000).toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

	async function openHistory() {
		if (!selected || inTrash) return;
		menu = null;
		await flush();
		versions = await api.versions(selected.id).catch(() => []);
		pickedTime = null;
		pickedText = '';
		showHistory = true;
		if (versions[0]) await pickVersion(versions[0].time);
	}

	async function pickVersion(time: number) {
		if (!selected) return;
		pickedTime = time;
		pickedText = await api.version(selected.id, time).catch(() => '');
	}

	async function restoreVersion() {
		if (!selected || pickedTime === null) return;
		const note = selected;
		quiet();
		await api.snapshot(note.id).catch(() => {}); // today's text stays in the history too
		note.content = pickedText;
		note.modified = Math.floor(Date.now() / 1000);
		editor?.setValue(pickedText);
		await queueSave(note.uid);
		showHistory = false;
		say('Version restored');
	}

	// ---- renaming or merging a tag across all notes ----
	function openRename() {
		if (!tagFilter) return;
		renameInput = tagFilter;
		showRename = true;
	}

	async function renameTag() {
		const from = tagFilter;
		const to = renameInput.trim().replace(/^#+/, '').replace(/\s+/g, '-').replace(/[^\p{L}\p{N}_-]/gu, '').toLowerCase();
		if (!from || !to || to === from) {
			showRename = false;
			return;
		}
		await flush();
		quiet();
		inflight++;
		const re = new RegExp(`(^|\\s)#${from.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?![\\p{L}\\p{N}_-])`, 'giu');
		let count = 0;
		try {
			for (const n of notes) {
				const next = n.content.replace(re, (_, pre) => `${pre}#${to}`);
				if (next === n.content) continue;
				n.content = next;
				n.modified = Math.floor(Date.now() / 1000);
				n.id = await api.save(n.id, next);
				count++;
			}
		} finally {
			inflight--;
		}
		quiet();
		if (selected && !inTrash) editor?.setValue(selected.content);
		showRename = false;
		tagFilter = to;
		say(`#${from} is now #${to} in ${count} ${count === 1 ? 'note' : 'notes'}`);
	}

	async function chooseFolder() {
		folderError = '';
		try {
			const picked = await api.pickFolder();
			if (!picked) return;
			folderInput = picked;
			await changeFolder();
		} catch (e) {
			folderError = String(e);
		}
	}

	async function changeFolder() {
		folderError = '';
		try {
			await flush();
			await dropIfEmpty(selectedUid);
			const dir = await api.setNotesDir(folderInput);
			folderPath = dir;
			notesDir = tilde(dir);
			notes = (await api.list()).map(toNote);
			trashed = (await api.trash()).map(toNote);
			folders = await api.folders().catch(() => []);
			view = 'all';
			tagFilter = null;
			folderFilter = null;
			selectedUid = listed[0]?.uid ?? null;
			showSettings = false;
			say('Notes folder changed');
		} catch (e) {
			folderError = String(e);
		}
	}

	// ---- folders ----
	const saveOpen = () => localStorage.setItem('pith-folders-open', JSON.stringify(openFolders));

	function toggleFolder(path: string) {
		openFolders = openFolders.includes(path) ? openFolders.filter((f) => f !== path) : [...openFolders, path];
		saveOpen();
	}

	/** Opens every folder above `path` so its row is visible. */
	function revealFolder(path: string) {
		const parts = path.split('/');
		const up = parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join('/'));
		openFolders = [...new Set([...openFolders, ...up])];
		saveOpen();
	}

	/** Folder names: no slashes inside a part, no leading dots, nothing a file system refuses. */
	function cleanFolder(raw: string): string {
		return raw
			.split('/')
			.map((p) => p.replace(/[\\:*?"<>|\u0000-\u001f]/g, '').trim().replace(/^\.+/, '').trim().slice(0, 60))
			.filter(Boolean)
			.join('/');
	}

	async function loadFolders() {
		folders = await api.folders().catch(() => folders);
	}

	function openDirDialog(mode: 'new' | 'rename', path: string) {
		dirDlg = { mode, path };
		dirName = mode === 'rename' ? nameOf(path) : '';
		dirErr = '';
	}

	async function submitDir() {
		if (!dirDlg) return;
		const name = cleanFolder(dirName.replace(/\//g, ' '));
		if (!name) {
			dirErr = 'Enter a folder name.';
			return;
		}
		try {
			await flush();
			quiet();
			if (dirDlg.mode === 'new') {
				const path = dirDlg.path ? `${dirDlg.path}/${name}` : name;
				await api.createFolder(path);
				revealFolder(path);
				if (dirDlg.path && !openFolders.includes(dirDlg.path)) toggleFolder(dirDlg.path);
				dirDlg = null;
				await loadFolders();
				await go('all', null, path);
			} else {
				const from = dirDlg.path;
				const to = folderOf(from) ? `${folderOf(from)}/${name}` : name;
				if (to !== from) {
					const keepId = selected?.id;
					await api.renameFolder(from, to);
					const re = (x: string) => (inFolder(x, from) ? to + x.slice(from.length) : x);
					openFolders = openFolders.map(re);
					saveOpen();
					if (folderFilter !== null) folderFilter = re(folderFilter);
					notes = (await api.list()).map(toNote);
					await loadFolders();
					if (keepId) selectedUid = notes.find((n) => n.id === re(keepId))?.uid ?? listed[0]?.uid ?? null;
				}
				dirDlg = null;
			}
		} catch (e) {
			dirErr = String(e);
		}
	}

	async function deleteDir(path: string) {
		try {
			await api.deleteFolder(path);
			openFolders = openFolders.filter((f) => !inFolder(f, path));
			saveOpen();
			await loadFolders();
			if (folderFilter !== null && inFolder(folderFilter, path)) await go('all');
			say('Folder removed');
		} catch (e) {
			say(String(e));
		}
	}

	async function moveTo(uid: number, folder: string) {
		const n = notes.find((x) => x.uid === uid);
		if (!n || folderOf(n.id) === folder) return;
		quiet();
		await flush();
		try {
			n.id = await api.moveNote(n.id, folder);
			if (folder) revealFolder(folder + '/x');
			await loadFolders();
			await tick();
			if (selectedUid !== null && !listed.some((x) => x.uid === selectedUid)) selectedUid = listed[0]?.uid ?? null;
			say(folder ? `Moved to ${folder.split('/').join(' › ')}` : 'Moved to the top');
		} catch (e) {
			say(String(e));
		}
	}

	function openMove() {
		if (!selected || inTrash) return;
		menu = null;
		moveQuery = '';
		moveIndex = 0;
		showMove = true;
	}

	/** Rows of the "Move to" list: the top, the folders that match, and "New folder" for a name that is not there yet. */
	const moveRows = $derived.by(() => {
		const q = moveQuery.trim().toLowerCase();
		const here = selected ? folderOf(selected.id) : '';
		const rows: { path: string; label: string; create?: boolean }[] = [];
		if (!q || 'notes top level'.includes(q)) rows.push({ path: '', label: 'Notes (top level)' });
		for (const f of folders) if (!q || f.toLowerCase().includes(q)) rows.push({ path: f, label: f.split('/').join(' › ') });
		const wanted = cleanFolder(moveQuery);
		if (wanted && !folders.some((f) => f.toLowerCase() === wanted.toLowerCase())) {
			rows.push({ path: wanted, label: `New folder “${wanted.split('/').join(' › ')}”`, create: true });
		}
		return rows.filter((r) => r.create || r.path !== here);
	});

	async function chooseMove(i = moveIndex) {
		const row = moveRows[i];
		if (!row || !selected) return;
		const uid = selected.uid;
		showMove = false;
		await moveTo(uid, row.path);
		editor?.focus();
	}

	function onMoveKey(e: KeyboardEvent) {
		if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			if (moveRows.length) moveIndex = (moveIndex + (e.key === 'ArrowDown' ? 1 : -1) + moveRows.length) % moveRows.length;
		} else if (e.key === 'Enter') {
			e.preventDefault();
			chooseMove();
		}
	}

	$effect(() => {
		moveQuery;
		moveIndex = 0;
	});

	// dragging a note onto a folder in the sidebar
	function dragNote(e: DragEvent, uid: number) {
		dragUid = uid;
		e.dataTransfer?.setData('text/plain', String(uid));
		if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
	}

	function overFolder(e: DragEvent, path: string) {
		if (dragUid === null) return;
		e.preventDefault();
		dropOn = path;
	}

	async function dropOnFolder(e: DragEvent, path: string) {
		e.preventDefault();
		const uid = dragUid;
		dragUid = null;
		dropOn = null;
		if (uid !== null) await moveTo(uid, path);
	}

	// ---- navigation ----
	async function select(uid: number | null) {
		if (uid !== null) screen = 'note';
		if (uid === selectedUid) return;
		await flush();
		const prev = selectedUid;
		selectedUid = uid;
		confirmPurge = false;
		menu = null;
		if (!inTrash) await dropIfEmpty(prev);
	}

	async function go(next: View, tag: string | null = null, folder: string | null = null) {
		await flush();
		const prev = selectedUid;
		if (!inTrash) await dropIfEmpty(prev);
		view = next;
		tagFilter = tag;
		folderFilter = folder;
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
		quiet();
		if (inTrash) await go('all');
		await flush();
		if (selected && !selected.content.trim()) {
			editor?.focus();
			return;
		}
		const created = toNote(await api.create(folderFilter));
		const prev = selectedUid;
		tagFilter = null;
		notes = [created, ...notes];
		selectedUid = created.uid;
		screen = 'note';
		await dropIfEmpty(prev);
	}

	async function togglePin() {
		if (!selected || inTrash) return;
		quiet();
		await flush();
		selected.pinned = !selected.pinned;
		await api.pin(selected.id, selected.pinned);
	}

	async function moveToTrash() {
		if (!selected || inTrash) return;
		quiet();
		await flush();
		const gone = selected;
		const idx = listed.findIndex((n) => n.uid === gone.uid);
		const next = listed[idx + 1] ?? listed[idx - 1] ?? null;
		await api.remove(gone.id);
		notes = notes.filter((n) => n.uid !== gone.uid);
		trashed = (await api.trash()).map(toNote);
		menu = null;
		selectedUid = next?.uid ?? null;
		if (mobile) screen = 'list';
	}

	async function restore() {
		if (!selected || !inTrash) return;
		const gone = selected;
		const idx = listed.findIndex((n) => n.uid === gone.uid);
		const next = listed[idx + 1] ?? listed[idx - 1] ?? null;
		await api.restore(gone.id);
		trashed = trashed.filter((n) => n.uid !== gone.uid);
		notes = (await api.list()).map(toNote);
		folders = await api.folders().catch(() => folders);
		selectedUid = next?.uid ?? null;
		if (mobile) screen = 'list';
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
		if (mobile) screen = 'list';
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

	function openOmni() {
		menu = null;
		showOmni = true;
	}

	async function openResult(uid: number, find: string) {
		showOmni = false;
		if (inTrash || view !== 'all' || tagFilter || folderFilter !== null) await go('all');
		await select(uid);
		await tick();
		if (find) setTimeout(() => editor?.findText(find), 60);
		else editor?.focus();
	}

	function togglePanel(which: 'sidebar' | 'list') {
		if (which === 'sidebar') sidebarOpen = !sidebarOpen;
		else listOpen = !listOpen;
		localStorage.setItem('pith-panels', JSON.stringify({ sidebarOpen, listOpen }));
	}

	function onKey(e: KeyboardEvent) {
		if (e.key === 'Escape' && e.defaultPrevented) return; // the editor used it (closing the tag list)
		const mod = e.ctrlKey || e.metaKey;
		const key = e.key.toLowerCase();
		if (showOmni && !(mod && key === 'k')) return; // the search window handles its own keys
		if (ctx && e.key === 'Escape') {
			e.preventDefault();
			ctx = null;
			return;
		}
		if (mod && key === 'k') {
			e.preventDefault();
			showOmni = !showOmni;
		} else if (mod && !e.shiftKey && key === 'd') {
			e.preventDefault();
			openDaily();
		} else if (mod && !e.shiftKey && key === 'f') {
			e.preventDefault();
			if (selected) editor?.openFind();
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
			else if (showMove) showMove = false;
			else if (dirDlg) dirDlg = null;
			else if (showSettings) showSettings = false;
			else if (showRename) showRename = false;
			else if (showHistory) showHistory = false;
			else if (menu) menu = null;
			else hideWindow();
		}
	}

	function onWindowClick(e: MouseEvent) {
		if (menu && !(e.target as Element).closest('[data-pop]')) menu = null;
		ctx = null;
	}

	// ---- right-click menu: it depends on what you click ----
	type Item = { label: string; hint?: string; run: () => void; danger?: boolean; off?: boolean } | 'sep';
	let ctx = $state<{ x: number; y: number; items: Item[] } | null>(null);

	async function clip(text: string, done: string) {
		try {
			await navigator.clipboard.writeText(text);
			say(done);
		} catch {
			say('Could not copy');
		}
	}

	async function paste() {
		try {
			editor?.replaceSelection(await navigator.clipboard.readText());
		} catch {
			say('Press Ctrl+V to paste');
		}
	}

	function editorItems(): Item[] {
		const sel = editor?.hasSelection() ?? false;
		const copy: Item[] = [
			{ label: 'Copy', hint: 'Ctrl+C', off: !sel, run: () => clip(editor?.selectedText() ?? '', 'Copied') },
			{ label: 'Select all', hint: 'Ctrl+A', run: () => editor?.selectAll() }
		];
		if (inTrash) return copy;
		return [
			{ label: 'Cut', hint: 'Ctrl+X', off: !sel, run: async () => { await clip(editor?.selectedText() ?? '', 'Cut'); editor?.replaceSelection(''); } },
			...copy.slice(0, 1),
			{ label: 'Paste', hint: 'Ctrl+V', run: paste },
			copy[1],
			'sep',
			{ label: 'Bold', hint: 'Ctrl+B', run: () => editor?.wrapSelection('**') },
			{ label: 'Italic', hint: 'Ctrl+I', run: () => editor?.wrapSelection('*') },
			{ label: 'Strikethrough', run: () => editor?.wrapSelection('~~') },
			{ label: 'Code', run: () => editor?.wrapSelection('`') },
			{ label: 'Link', run: () => editor?.insertLink() },
			'sep',
			{ label: 'Heading 1', run: () => editor?.setHeading(1) },
			{ label: 'Heading 2', run: () => editor?.setHeading(2) },
			{ label: 'Bullet list', run: () => editor?.toggleLinePrefix('- ') },
			{ label: 'Checklist', run: () => editor?.toggleLinePrefix('- [ ] ') },
			{ label: 'Quote', run: () => editor?.toggleLinePrefix('> ') },
			'sep',
			{ label: 'Link to a note', hint: '[[', run: () => editor?.wrapSelection('[[', ']]') },
			{ label: 'Add tag', run: openTagMenu },
			{ label: 'Find in note', hint: 'Ctrl+F', run: () => editor?.openFind() },
			{ label: 'Version history', run: openHistory }
		];
	}

	function noteItems(uid: number): Item[] {
		const onNote = (fn: () => unknown) => async () => {
			await select(uid);
			await fn();
		};
		if (inTrash) {
			return [
				{ label: 'Restore', run: onNote(restore) },
				{ label: 'Copy file path', run: onNote(() => clip(filePath, 'Path copied')) }
			];
		}
		const n = notes.find((x) => x.uid === uid);
		return [
			{ label: 'Open', run: () => select(uid) },
			{ label: n?.pinned ? 'Unpin' : 'Pin to top', hint: 'Ctrl+Shift+P', run: onNote(togglePin) },
			'sep',
			{ label: 'Copy as Markdown', run: onNote(() => clip(selected?.content ?? '', 'Markdown copied')) },
			{ label: 'Copy file path', run: onNote(() => clip(filePath, 'Path copied')) },
			{ label: 'Export as HTML', run: onNote(exportHtml) },
			...(platform === 'linux' ? [{ label: 'Export as PDF', run: onNote(exportPdf) }] : []),
			{ label: 'Version history', run: onNote(openHistory) },
			'sep',
			{ label: 'Move to folder…', run: onNote(openMove) },
			{ label: 'Move to trash', danger: true, run: onNote(moveToTrash) }
		];
	}

	function tagItems(tag: string): Item[] {
		return [
			{ label: `Show #${tag}`, run: () => go('all', tag) },
			{ label: 'Rename or merge…', run: async () => { await go('all', tag); openRename(); } }
		];
	}

	const folderItems = (path: string): Item[] => [
		{ label: 'Show notes', run: () => go('all', null, path) },
		{ label: 'New subfolder…', run: () => openDirDialog('new', path) },
		{ label: 'Rename…', run: () => openDirDialog('rename', path) },
		'sep',
		{ label: 'Delete folder', danger: true, run: () => deleteDir(path) }
	];

	const generalItems = (): Item[] => [
		{ label: 'New note', hint: 'Ctrl+N', run: newNote },
		{ label: 'New folder…', run: () => openDirDialog('new', '') },
		{ label: "Today's note", hint: 'Ctrl+D', run: openDaily },
		{ label: 'Search every note', hint: 'Ctrl+K', run: openOmni },
		'sep',
		{ label: 'Settings', run: openSettings },
		{ label: 'Keyboard shortcuts', hint: 'Ctrl+/', run: () => (showKeys = true) }
	];

	function onContext(e: MouseEvent) {
		const t = e.target as HTMLElement;
		if (t.closest('input, textarea, .overlay, .omni-overlay, .cm-panels')) return; // fields keep the system menu
		e.preventDefault();
		menu = null;
		const noteEl = t.closest<HTMLElement>('[data-uid]');
		const tagEl = t.closest<HTMLElement>('[data-tag]');
		const dirEl = t.closest<HTMLElement>('[data-folder]');
		let items: Item[];
		if (t.closest('.cm-editor') && selected) items = editorItems();
		else if (noteEl) items = noteItems(Number(noteEl.dataset.uid));
		else if (tagEl) items = tagItems(tagEl.dataset.tag!);
		else if (dirEl) items = folderItems(dirEl.dataset.folder!);
		else items = generalItems();
		const height = items.reduce((h, i) => h + (i === 'sep' ? 11 : 32), 12);
		ctx = {
			x: Math.max(8, Math.min(e.clientX, window.innerWidth - 236)),
			y: Math.max(8, Math.min(e.clientY, window.innerHeight - height - 8)),
			items
		};
	}

	function runItem(item: Exclude<Item, 'sep'>) {
		ctx = null;
		if (!item.off) item.run();
	}

	onMount(() => {
		const mq = window.matchMedia('(max-width: 760px)');
		mobile = mq.matches;
		mq.addEventListener('change', (e) => (mobile = e.matches));
		try {
			const saved = JSON.parse(localStorage.getItem('pith-panels') ?? '{}');
			sidebarOpen = saved.sidebarOpen ?? true;
			listOpen = saved.listOpen ?? true;
		} catch {}
		try {
			openFolders = JSON.parse(localStorage.getItem('pith-folders-open') ?? '[]');
		} catch {}
		api
			.appInfo()
			.then((i) => {
				platform = i.platform;
				home = i.home;
				newerVersion(i.version, settings.checkUpdates).then((v) => (newVersion = v));
			})
			.catch(() => {})
			.then(() => api.notesDir())
			.then((p) => {
				folderPath = p;
				notesDir = tilde(p);
			})
			.catch(() => {});
		const unlisten: Promise<() => void>[] = [
			api.on('tray-quit', () => flush().then(() => api.quit())),
			api.on('window-hidden', () => {
				flush();
			})
		];
		(async () => {
			notes = (await api.list()).map(toNote);
			trashed = (await api.trash()).map(toNote);
			folders = await api.folders().catch(() => []);
			loaded = true;
			selectedUid = listed[0]?.uid ?? null;
			emptyOldTrash();
		})();
		const poll = setInterval(() => {
			if (document.visibilityState === 'visible') refresh();
		}, 2000);
		const onFocus = () => refresh();
		window.addEventListener('focus', onFocus);
		return () => {
			clearInterval(poll);
			window.removeEventListener('focus', onFocus);
			unlisten.forEach((p) => p.then((f) => f()));
		};
	});
</script>

<svelte:window onkeydown={onKey} onclick={onWindowClick} oncontextmenu={onContext} onblur={() => (ctx = null)} />

<div class="app" class:mobile style:grid-template-columns={mobile ? null : `${sidebarOpen ? '220px' : '60px'} ${listOpen ? '312px' : '0px'} minmax(0, 1fr)`}>
	{#if mobile && drawer}
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<div class="scrim" onclick={() => (drawer = false)}></div>
	{/if}
	<aside class="sidebar" class:rail={!sidebarOpen && !mobile} class:open={drawer} aria-label="Navigation">
		<div class="brand"><img src="/icon.svg" alt="" width="24" height="24" /><span class="display">Pith</span>
			<button class="icon push" title={sidebarOpen ? 'Hide sidebar' : 'Show sidebar'} aria-label={sidebarOpen ? 'Hide sidebar' : 'Show sidebar'} onclick={() => togglePanel('sidebar')}><Icon name="sidebar" /></button>
		</div>
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions, a11y_no_noninteractive_element_interactions -->
		<nav onclick={(e) => { if (mobile && !(e.target as Element).closest('.tw')) drawer = false; }}>
			<div class="group first">Library</div>
			<button class="nav" title="All notes" class:on={view === 'all' && !tagFilter && folderFilter === null} class:drop={dropOn === ''} ondragover={(e) => overFolder(e, '')} ondragleave={() => (dropOn = null)} ondrop={(e) => dropOnFolder(e, '')} onclick={() => go('all')}>
				<Icon name="note" /><span class="grow">All notes</span><span class="count">{notes.length}</span>
			</button>
			<button class="nav" title="Today's note (Ctrl+D)" onclick={openDaily}>
				<Icon name="calendar" /><span class="grow">Today's note</span>
			</button>
			<button class="nav" title="Pinned" class:on={view === 'pinned'} onclick={() => go('pinned')}>
				<Icon name="pin" /><span class="grow">Pinned</span><span class="count">{pinnedCount}</span>
			</button>
			<button class="nav" title="Trash" class:on={view === 'trash'} onclick={() => go('trash')}>
				<Icon name="trash" /><span class="grow">Trash</span><span class="count">{trashed.length}</span>
			</button>

			<div class="group folders">
				<span>Folders</span>
				<button class="plus" title="New folder" aria-label="New folder" onclick={() => openDirDialog('new', '')}><Icon name="plus" size={14} /></button>
			</div>
			{#each folderRows as f (f.path)}
				<div class="frow" style:--d={f.depth}>
					<button
						class="nav"
						data-folder={f.path}
						title={f.path.split('/').join(' › ')}
						class:on={folderFilter === f.path && view === 'all' && !tagFilter}
						class:drop={dropOn === f.path}
						ondragover={(e) => overFolder(e, f.path)}
						ondragleave={() => (dropOn = null)}
						ondrop={(e) => dropOnFolder(e, f.path)}
						onclick={() => go('all', null, folderFilter === f.path ? null : f.path)}
					>
						<Icon name="folder" /><span class="grow ell">{f.name}</span><span class="count">{f.count}</span>
					</button>
					{#if f.kids}
						<button class="tw" aria-label={openFolders.includes(f.path) ? 'Collapse' : 'Expand'} onclick={() => toggleFolder(f.path)}><span class:rot={openFolders.includes(f.path)}><Icon name="chevron" size={13} /></span></button>
					{/if}
				</div>
			{/each}

			{#if tags.length}
				<div class="group">Tags</div>
				{#each tags as [tag, count] (tag)}
					<button class="nav" data-tag={tag} title={`#${tag}`} class:on={tagFilter === tag && view === 'all'} onclick={() => go('all', tagFilter === tag ? null : tag)}>
						<span class="mk" style:--c={tagColour(tag)}></span><span class="grow ell">{tag}</span><span class="count">{count}</span>
					</button>
				{/each}
			{/if}
		</nav>
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<div class="foot" onclick={() => mobile && (drawer = false)}>
			{#if newVersion}
				<div class="update">
					<button class="nav" title="Open the download page" onclick={() => api.openReleases()}>
						<span class="mk" style:--c="var(--accent)"></span><span class="grow ell">Pith {newVersion} is out</span>
					</button>
					<button class="x" aria-label="Dismiss" title="Dismiss" onclick={() => { dismissUpdate(newVersion); newVersion = ''; }}><Icon name="close" size={13} /></button>
				</div>
			{/if}
			{#if platform !== 'android'}<button class="nav" title="Open notes folder" onclick={() => api.openFolder()}><Icon name="folder" /><span class="grow ell">Open {notesDir}</span></button>{/if}
			<button class="nav" title="Settings" onclick={openSettings}><Icon name="sliders" /><span class="grow">Settings</span></button>
			{#if !mobile}<button class="nav" title="Shortcuts" onclick={() => (showKeys = true)}><Icon name="keyboard" /><span class="grow">Shortcuts</span></button>{/if}
		</div>
	</aside>

	<section class="list" class:closed={!listOpen && !mobile} class:hide={mobile && screen !== 'list'} aria-label="Notes">
		<div class="tools">
			{#if mobile}<button class="icon" aria-label="Menu" onclick={() => (drawer = true)}><Icon name="sidebar" /></button>{/if}
			<button class="search" onclick={openOmni} aria-label="Search every note">
			<Icon name="search" size={15} /><span class="grow">Search</span>{#if !mobile}<kbd>Ctrl K</kbd>{/if}
		</button>
		<button class="add" title="New note (Ctrl+N)" aria-label="New note" onclick={newNote}><Icon name="plus" size={17} /></button>
		</div>
		<header>
			<h2 class="display">{heading}</h2>
			{#if tagFilter && !inTrash}
				<button class="icon" title="Rename or merge tag" aria-label="Rename or merge tag" onclick={openRename}><Icon name="hash" size={15} /></button>
			{/if}
			{#if folderFilter !== null && !inTrash}
				<button class="icon" title="New subfolder" aria-label="New subfolder" onclick={() => openDirDialog('new', folderFilter!)}><Icon name="plus" size={15} /></button>
			{/if}
			<button class="icon" class:open={menu === 'sort'} data-pop title="Sort" aria-label="Sort notes" onclick={() => (menu = menu === 'sort' ? null : 'sort')}><Icon name="sort" size={15} /></button>
		</header>
		{#if crumb}<div class="crumb">{crumb}</div>{/if}
		{#if menu === 'sort'}
			<div class="popover sortpop" data-pop role="menu">
				<button role="menuitemradio" aria-checked={settings.sort === 'modified'} onclick={() => { change({ sort: 'modified' }); menu = null; }}>
					<span>Date modified</span>{#if settings.sort === 'modified'}<Icon name="check" size={14} />{/if}
				</button>
				<button role="menuitemradio" aria-checked={settings.sort === 'title'} onclick={() => { change({ sort: 'title' }); menu = null; }}>
					<span>Title</span>{#if settings.sort === 'title'}<Icon name="check" size={14} />{/if}
				</button>
			</div>
		{/if}
		<div class="scroll">
			{#each groups as g (g.label)}
				{#if g.label !== 'Notes' || groups.length > 1}<div class="when">{g.label}</div>{/if}
				{#each g.items as n (n.uid)}
					{@const m = metas.get(n.uid)}
					{@const colour = tagColour(m?.tags[0])}
					<button class="note" data-uid={n.uid} class:on={n.uid === selectedUid} draggable={!inTrash} ondragstart={(e) => dragNote(e, n.uid)} ondragend={() => { dragUid = null; dropOn = null; }} onclick={() => select(n.uid)}>
						<span class="mk" style:--c={colour}></span>
						<span class="body">
							<span class="title">{m?.title}</span>
							<span class="prev">{m?.preview || 'No additional text'}</span>
							{#if m?.tags.length}<span class="chip" style:--c={colour}>{m.tags[0]}</span>{/if}
							{#if folderOf(n.id) && folderFilter === null && !inTrash}<span class="where"><Icon name="folder" size={12} />{folderOf(n.id).split('/').join(' › ')}</span>{/if}
						</span>
						{#if n.pinned && !inTrash}<span class="pin" title="Pinned"><Icon name="pin" size={13} /></span>{/if}
					</button>
				{/each}
			{/each}
			{#if loaded && !listed.length}
				<p class="empty">
					{#if inTrash}Trash is empty.
					{:else if view === 'pinned'}No pinned notes.
					{:else if tagFilter}No notes with this tag.
					{:else if folderFilter !== null}This folder is empty.
					{:else}No notes yet.{/if}
				</p>
			{/if}
		</div>
	</section>

	<main class="pane" class:hide={mobile && screen !== 'note'}>
		<div class="bar">
			{#if mobile}
				<button class="icon" aria-label="Back to notes" onclick={async () => { await select(null); screen = 'list'; }}><Icon name="chevron" /></button>
			{:else}
			<button class="icon" title={listOpen ? 'Hide note list' : 'Show note list'} aria-label="Toggle note list" onclick={() => togglePanel('list')}><Icon name="list" /></button>
			{/if}
			{#if selected && !mobile}
				<button class="file" title="Copy file path" onclick={() => copyText(filePath, 'Path copied')}><Icon name="file" size={14} /><span>{filePath}</span></button>
			{/if}
			<span class="grow"></span>
			{#if selected && inTrash}
				<span class="badge">In trash</span>
				<button class="text" onclick={restore}><Icon name="restore" size={15} />Restore</button>
				<button class="text danger" class:armed={confirmPurge} onclick={purge}>
					<Icon name="trash" size={15} />{confirmPurge ? 'Click again to delete' : 'Delete forever'}
				</button>
			{:else if selected}
				<button class="icon" class:lit={selected.pinned} title="Pin to top (Ctrl+Shift+P)" aria-label="Pin to top" aria-pressed={selected.pinned} onclick={togglePin}>
					<Icon name="pin" />
				</button>
				<button class="icon" class:open={menu === 'info'} data-pop title="Note info" aria-label="Note info" aria-expanded={menu === 'info'} onclick={() => (menu = menu === 'info' ? null : 'info')}>
					<Icon name="info" />
				</button>
				<button class="icon" class:open={menu === 'more'} data-pop title="More" aria-label="More actions" aria-expanded={menu === 'more'} onclick={() => (menu = menu === 'more' ? null : 'more')}>
					<Icon name="more" />
				</button>
			{/if}
		</div>

		{#if menu === 'more' && selected}
			<div class="popover" data-pop role="menu">
				<button role="menuitemcheckbox" aria-checked={selected.pinned} onclick={togglePin}>
					<span>Pin to top</span><span class="box" class:checked={selected.pinned}>{#if selected.pinned}<Icon name="check" size={13} />{/if}</span>
				</button>
				<button role="menuitem" onclick={openTagMenu}><span>Add tag</span><Icon name="hash" size={15} /></button>
				<button role="menuitem" onclick={openHistory}><span>Version history</span><Icon name="restore" size={15} /></button>
				<button role="menuitem" onclick={openMove}><span>Move to folder…</span><Icon name="folder" size={15} /></button>
				<button role="menuitem" onclick={() => copyText(selected.content, 'Markdown copied')}><span>Copy as Markdown</span><Icon name="copy" size={15} /></button>
				<button role="menuitem" onclick={exportHtml}><span>Export as HTML</span><Icon name="file" size={15} /></button>
				{#if platform === 'linux'}
					<button role="menuitem" onclick={exportPdf}><span>Export as PDF</span><Icon name="file" size={15} /></button>
				{/if}
				<button role="menuitem" onclick={() => copyText(filePath, 'Path copied')}><span>Copy file path</span><Icon name="copy" size={15} /></button>
				<div class="sep"></div>
				<button role="menuitem" class="danger" onclick={moveToTrash}><span>Move to trash</span><Icon name="trash" size={15} /></button>
			</div>
		{:else if menu === 'tag' && selected}
			<div class="popover tagpop" data-pop>
				<form onsubmit={(e) => { e.preventDefault(); addTag(tagInput); }}>
					<input bind:this={tagEl} bind:value={tagInput} placeholder="Tag name" aria-label="Tag name" spellcheck="false" autocomplete="off" />
				</form>
				{#if existingTags.length}
					<div class="chips">
						{#each existingTags.filter((t) => t.toLowerCase().includes(tagInput.trim().replace(/^#/, '').toLowerCase())) as t (t)}
							<button type="button" class="tagchip" style:--c={tagColour(t)} onclick={() => addTag(t)}>{t}</button>
						{/each}
					</div>
				{/if}
			</div>
		{:else if menu === 'info' && selected}
			<div class="popover info" data-pop>
				<dl>
					<dt>Words</dt><dd>{words}</dd>
					<dt>Characters</dt><dd>{selected.content.length}</dd>
					<dt>Modified</dt><dd>{new Date(selected.modified * 1000).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' })}</dd>
					<dt>File</dt><dd class="ell">{selected.id}.md</dd>
				</dl>
			</div>
		{/if}

		<div class="editor">
			{#if selected}
				{#key selected.uid}
					<Editor bind:this={editor} value={selected.content} onchange={onEdit} readonly={inTrash} autofocus={!showOmni} {tint} tags={() => tags.map(([t]) => t)} titles={() => notes.map((n) => metas.get(n.uid)?.title ?? n.id)} onopen={openByTitle} />
				{/key}
			{:else if loaded}
				<div class="blank">
					<p>{inTrash ? 'Select a note to preview it.' : 'No note selected'}</p>
					{#if !inTrash}<button class="primary" onclick={newNote}>New note</button>{/if}
				</div>
			{/if}
		</div>

		{#if backlinks.length}
			<div class="links">
				<Icon name="link" size={14} /><span class="lead">Linked from</span>
				{#each backlinks as b (b.uid)}
					<button class="linkchip" title={metas.get(b.uid)?.title} onclick={() => select(b.uid)}>{metas.get(b.uid)?.title ?? b.id}</button>
				{/each}
			</div>
		{/if}

		<footer class="status">
			{#if selected && !inTrash}<span>{status === 'saving' ? 'Saving…' : 'Saved'}</span>{/if}
			<span class="grow"></span>
			{#if selected}<span>{words} {words === 1 ? 'word' : 'words'}</span>{/if}
		</footer>
	</main>
</div>

{#if showKeys}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={() => (showKeys = false)}>
		<div class="dialog" role="dialog" tabindex="-1" aria-label="Keyboard shortcuts" onclick={(e) => e.stopPropagation()}>
			<header>
				<h3 class="display">Keyboard shortcuts</h3>
				<button class="icon" aria-label="Close" onclick={() => (showKeys = false)}><Icon name="close" /></button>
			</header>
			<dl class="keys">
				<dt>New note</dt><dd><kbd>Ctrl</kbd><kbd>N</kbd></dd>
				<dt>Search all notes</dt><dd><kbd>Ctrl</kbd><kbd>K</kbd></dd>
				<dt>Today's note</dt><dd><kbd>Ctrl</kbd><kbd>D</kbd></dd>
				<dt>Quick note from anywhere</dt><dd><kbd>pith --new</kbd></dd>
				<dt>Find in this note</dt><dd><kbd>Ctrl</kbd><kbd>F</kbd></dd>
				<dt>Open a [[link]]</dt><dd><kbd>Ctrl</kbd><kbd>Click</kbd></dd>
				<dt>Pin or unpin</dt><dd><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>P</kbd></dd>
				<dt>Hide the window</dt><dd><kbd>Esc</kbd></dd>
				<dt>Quit Pith</dt><dd><kbd>Ctrl</kbd><kbd>Q</kbd></dd>
				<dt>This list</dt><dd><kbd>Ctrl</kbd><kbd>/</kbd></dd>
			</dl>
		</div>
	</div>
{/if}

<article class="print-root" aria-hidden="true">{@html printHtml}</article>

{#if showSettings}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={() => (showSettings = false)}>
		<div class="dialog wide" role="dialog" tabindex="-1" aria-label="Settings" onclick={(e) => e.stopPropagation()}>
			<header>
				<h3 class="display">Settings</h3>
				<button class="icon" aria-label="Close" onclick={() => (showSettings = false)}><Icon name="close" /></button>
			</header>
			<div class="prefs">
				<div class="pref">
					<div class="what"><strong>Theme</strong></div>
					<div class="seg" role="radiogroup" aria-label="Theme">
						{#each [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']] as [v, label] (v)}
							<button role="radio" aria-checked={settings.theme === v} class:on={settings.theme === v} onclick={() => change({ theme: v as Settings['theme'] })}>{label}</button>
						{/each}
					</div>
				</div>
				<div class="pref">
					<div class="what"><strong>Interface size</strong></div>
					<div class="seg" role="radiogroup" aria-label="Interface size">
						{#each [['small', 'Small'], ['medium', 'Medium'], ['large', 'Large']] as [v, label] (v)}
							<button role="radio" aria-checked={settings.size === v} class:on={settings.size === v} onclick={() => change({ size: v as Settings['size'] })}>{label}</button>
						{/each}
					</div>
				</div>
				{#if platform !== 'android'}<div class="pref">
					<div class="what"><strong>Start at login</strong><span>Opens hidden, so <code>pith --new</code> is instant</span></div>
					<button class="switch" role="switch" aria-checked={autostart} aria-label="Start at login" class:on={autostart} onclick={toggleAutostart}><span></span></button>
				</div>{/if}
				<div class="pref">
					<div class="what"><strong>Empty trash automatically</strong><span>Deletes notes for good after this long</span></div>
					<div class="seg" role="radiogroup" aria-label="Empty trash automatically">
						{#each [[0, 'Never'], [7, '7 days'], [30, '30 days'], [90, '90 days']] as [v, label] (v)}
							<button role="radio" aria-checked={settings.trashDays === v} class:on={settings.trashDays === v} onclick={() => change({ trashDays: v as number })}>{label}</button>
						{/each}
					</div>
				</div>
				<div class="pref">
					<div class="what"><strong>Check for updates</strong><span>Looks on GitHub when Pith starts and tells you here</span></div>
					<button class="switch" role="switch" aria-checked={settings.checkUpdates} aria-label="Check for updates" class:on={settings.checkUpdates} onclick={() => change({ checkUpdates: !settings.checkUpdates })}><span></span></button>
				</div>
				{#if platform !== 'android'}<div class="folder">
					<div class="what"><strong>Notes folder</strong><span>Plain Markdown files. Notes in the old folder stay where they are.</span></div>
					<div class="row">
						<span class="path ell" title={folderPath}>{notesDir}</span>
						<button type="button" class="primary" onclick={chooseFolder}>Choose…</button>
					</div>
					{#if folderError}<p class="err">{folderError}</p>{/if}
				</div>{/if}
			</div>
		</div>
	</div>
{/if}

{#if showHistory && selected}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={() => (showHistory = false)}>
		<div class="dialog history" role="dialog" tabindex="-1" aria-label="Version history" onclick={(e) => e.stopPropagation()}>
			<header>
				<h3 class="display">Version history</h3>
				<button class="icon" aria-label="Close" onclick={() => (showHistory = false)}><Icon name="close" /></button>
			</header>
			{#if versions.length}
				<div class="vbody">
					<div class="vlist">
						{#each versions as v (v.time)}
							<button class="vrow" class:on={v.time === pickedTime} onclick={() => pickVersion(v.time)}>
								<span class="vwhen">{whenText(v.time)}</span>
								<span class="vprev ell">{v.preview || 'Empty'}</span>
								<span class="vwords">{v.words} {v.words === 1 ? 'word' : 'words'}</span>
							</button>
						{/each}
					</div>
					<pre class="vtext">{pickedText}</pre>
				</div>
				<div class="actions">
					<button type="button" class="text" onclick={() => (showHistory = false)}>Close</button>
					<button type="button" class="primary" disabled={pickedTime === null} onclick={restoreVersion}>Restore this version</button>
				</div>
			{:else}
				<p class="vnone">No earlier versions yet. While you write, Pith keeps a copy of each note every few minutes.</p>
			{/if}
		</div>
	</div>
{/if}

{#if showRename && tagFilter}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={() => (showRename = false)}>
		<div class="dialog" role="dialog" tabindex="-1" aria-label="Rename tag" onclick={(e) => e.stopPropagation()}>
			<header>
				<h3 class="display">Rename #{tagFilter}</h3>
				<button class="icon" aria-label="Close" onclick={() => (showRename = false)}><Icon name="close" /></button>
			</header>
			<form class="folder" onsubmit={(e) => { e.preventDefault(); renameTag(); }}>
				<p>Changes the tag in every note. Pick a name that already exists to merge the two tags.</p>
					<input bind:value={renameInput} use:focusSelect aria-label="New tag name" spellcheck="false" autocomplete="off" />
				<div class="actions">
					<button type="button" class="text" onclick={() => (showRename = false)}>Cancel</button>
					<button type="submit" class="primary">Rename</button>
				</div>
			</form>
		</div>
	</div>
{/if}

{#if dirDlg}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={() => (dirDlg = null)}>
		<div class="dialog" role="dialog" tabindex="-1" aria-label={dirDlg.mode === 'new' ? 'New folder' : 'Rename folder'} onclick={(e) => e.stopPropagation()}>
			<header>
				<h3 class="display">{dirDlg.mode === 'new' ? (dirDlg.path ? `New folder in ${nameOf(dirDlg.path)}` : 'New folder') : `Rename ${nameOf(dirDlg.path)}`}</h3>
				<button class="icon" aria-label="Close" onclick={() => (dirDlg = null)}><Icon name="close" /></button>
			</header>
			<form class="folder" onsubmit={(e) => { e.preventDefault(); submitDir(); }}>
				<p>A real folder inside your notes folder, so other programs see it too.</p>
				<input bind:value={dirName} use:focusSelect aria-label="Folder name" placeholder="Folder name" spellcheck="false" autocomplete="off" />
				{#if dirErr}<p class="err">{dirErr}</p>{/if}
				<div class="actions">
					<button type="button" class="text" onclick={() => (dirDlg = null)}>Cancel</button>
					<button type="submit" class="primary">{dirDlg.mode === 'new' ? 'Create' : 'Rename'}</button>
				</div>
			</form>
		</div>
	</div>
{/if}

{#if showMove && selected}
	<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
	<div class="overlay" onclick={() => (showMove = false)}>
		<div class="dialog movebox" role="dialog" tabindex="-1" aria-label="Move to folder" onclick={(e) => e.stopPropagation()}>
			<header>
				<h3 class="display">Move to folder</h3>
				<button class="icon" aria-label="Close" onclick={() => (showMove = false)}><Icon name="close" /></button>
			</header>
			<input bind:value={moveQuery} use:focusSelect onkeydown={onMoveKey} aria-label="Search folders or type a new name" placeholder="Search folders, or type a new one" spellcheck="false" autocomplete="off" />
			<div class="moves" role="listbox">
				{#each moveRows as r, i (r.path + (r.create ? '+' : ''))}
					<button role="option" aria-selected={i === moveIndex} class:on={i === moveIndex} class:create={r.create} onmousemove={() => (moveIndex = i)} onclick={() => chooseMove(i)}>
						<Icon name={r.create ? 'plus' : 'folder'} size={15} /><span class="ell">{r.label}</span>
					</button>
				{/each}
				{#if !moveRows.length}<p class="none">No other folders yet. Type a name to make one.</p>{/if}
			</div>
		</div>
	</div>
{/if}

{#if showOmni}
	<Omni {notes} onopen={openResult} onclose={() => { showOmni = false; editor?.focus(); }} />
{/if}

{#if ctx}
	<div class="ctx" role="menu" tabindex="-1" style:left="{ctx.x}px" style:top="{ctx.y}px" onmousedown={(e) => e.preventDefault()}>
		{#each ctx.items as item}
			{#if item === 'sep'}
				<div class="sep"></div>
			{:else}
				<button role="menuitem" class:danger={item.danger} disabled={item.off} onclick={(e) => { e.stopPropagation(); runItem(item); }}>
					<span>{item.label}</span>{#if item.hint}<kbd>{item.hint}</kbd>{/if}
				</button>
			{/if}
		{/each}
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
	.ell {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.display {
		font-family: var(--display);
		font-weight: 600;
	}

	/* the pith: a ring with a dot at its core, in a tag's colour */
	.mk {
		--c: var(--faint);
		width: 12px;
		height: 12px;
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
	.icon.lit {
		color: var(--accent);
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
		padding: 16px 10px 10px;
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	/* The sidebar folds into a narrow rail of icons; the note list hides completely, so it must reach zero width. */
	.list.closed {
		visibility: hidden;
		border-right-width: 0;
	}
	.sidebar.rail {
		padding: 16px 8px 10px;
	}
	.sidebar.rail .brand {
		flex-direction: column;
		gap: 8px;
		padding: 0 0 8px;
	}
	.sidebar.rail .brand .display {
		display: none;
	}
	.sidebar.rail .brand .push {
		margin: 0;
	}
	.sidebar.rail .group {
		height: 1px;
		margin: 12px 10px;
		overflow: hidden;
		font-size: 0;
		background: var(--line);
	}
	.sidebar.rail .group.first {
		display: none;
	}
	.sidebar.rail .nav {
		justify-content: center;
		gap: 0;
		height: 40px;
		padding: 0;
	}
	.sidebar.rail .nav .grow,
	.sidebar.rail .nav .count {
		display: none;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 9px;
		padding: 0 10px 8px;
		font-size: 17px;
		letter-spacing: -0.01em;
		white-space: nowrap;
	}
	.brand .push {
		margin-left: auto;
		margin-right: -6px;
	}
	nav {
		flex: 1;
		overflow-y: auto;
		min-height: 0;
	}
	.group {
		margin: 20px 10px 6px;
		font-size: 12px;
		color: var(--muted);
	}
	.group.first {
		margin-top: 14px;
	}
	.group.folders {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 4px;
	}
	.group .plus {
		display: grid;
		place-items: center;
		width: 22px;
		height: 22px;
		margin: -4px -4px -4px 0;
		border-radius: 6px;
		color: var(--muted);
	}
	.group .plus:hover {
		background: var(--hover);
		color: var(--text);
	}
	.frow {
		position: relative;
		padding-left: calc(var(--d) * 16px);
	}
	.frow .nav {
		padding-right: 30px;
	}
	.tw {
		position: absolute;
		right: 4px;
		top: 4px;
		display: grid;
		place-items: center;
		width: 24px;
		height: 24px;
		border-radius: 6px;
		color: var(--faint);
	}
	.tw:hover {
		background: var(--hover);
		color: var(--text);
	}
	.nav.on ~ .tw {
		color: var(--accent-ink);
	}
	.nav.on ~ .tw:hover {
		background: rgba(0, 0, 0, 0.1);
	}
	.tw span {
		display: grid;
		transition: transform 0.12s;
	}
	.tw .rot {
		transform: rotate(90deg);
	}
	.nav.drop {
		outline: 1.5px dashed var(--accent);
		outline-offset: -1.5px;
		background: color-mix(in srgb, var(--accent) 14%, transparent);
	}
	.sidebar.rail .frow,
	.sidebar.rail .group.folders {
		display: none;
	}
	.crumb {
		margin: -4px 16px 8px;
		font-size: 12px;
		color: var(--muted);
	}
	.where {
		display: flex;
		align-items: center;
		gap: 4px;
		margin-top: 6px;
		font-size: 11.5px;
		color: var(--faint);
	}
	.where :global(svg) {
		flex: none;
	}
	.movebox input {
		margin: 4px 16px 8px;
		width: calc(100% - 32px);
		height: 36px;
		padding: 0 12px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--field);
		outline: none;
	}
	.movebox input:focus {
		border-color: var(--accent);
	}
	.moves {
		max-height: 260px;
		overflow-y: auto;
		padding: 0 8px 10px;
	}
	.moves button {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 10px;
		height: 34px;
		padding: 0 10px;
		border-radius: 8px;
		text-align: left;
	}
	.moves button :global(svg) {
		color: var(--muted);
		flex: none;
	}
	.moves button.on {
		background: var(--hover);
		box-shadow: inset 2px 0 0 var(--accent);
	}
	.moves button.create {
		color: var(--accent-text);
	}
	.moves .none {
		margin: 0;
		padding: 14px 10px;
		color: var(--muted);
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
		background: var(--accent);
		color: var(--accent-ink);
	}
	.nav.on :global(svg) {
		color: var(--accent-ink);
	}
	.nav .mk {
		margin: 0 2px;
	}
	.nav.on .mk {
		border-color: var(--accent-ink);
	}
	.nav.on .mk::after {
		background: var(--accent-ink);
	}
	.count {
		color: var(--muted);
		font-size: 12px;
		font-variant-numeric: tabular-nums;
	}
	.nav.on .count {
		color: var(--accent-ink);
		opacity: 0.7;
	}
	.update {
		position: relative;
		display: flex;
		align-items: center;
	}
	.update .nav {
		padding-right: 30px;
		color: var(--accent-text);
	}
	.update .x {
		position: absolute;
		right: 6px;
		display: grid;
		place-items: center;
		width: 22px;
		height: 22px;
		border-radius: 6px;
		color: var(--muted);
	}
	.update .x:hover {
		background: var(--hover);
		color: var(--text);
	}
	.sidebar.rail .update {
		display: none;
	}
	.foot {
		border-top: 1px solid var(--line);
		padding-top: 8px;
		margin-top: 8px;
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
	.tools {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 14px 12px 0;
		flex: none;
	}
	.search {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: 8px;
		height: 34px;
		padding: 0 10px 0 12px;
		border-radius: 17px;
		background: var(--field);
		border: 1px solid transparent;
		color: var(--muted);
		text-align: left;
		transition: border-color 0.12s;
	}
	.search:hover {
		border-color: var(--selected-line);
	}
	.search kbd {
		font-family: var(--sans);
		font-size: 11px;
		padding: 1px 6px;
		border-radius: 5px;
		background: var(--press);
		color: var(--muted);
	}
	.add {
		display: grid;
		place-items: center;
		width: 34px;
		height: 34px;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-ink);
		flex: none;
	}
	.add:hover {
		filter: brightness(1.07);
	}
	.add:active {
		transform: scale(0.94);
	}
	.list header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 14px 8px 8px 18px;
		flex: none;
	}
	.list header h2 {
		margin-right: auto;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	h2 {
		margin: 0;
		font-size: 22px;
		letter-spacing: -0.01em;
		color: var(--muted);
		white-space: nowrap;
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
		display: flex;
		gap: 10px;
		text-align: left;
		padding: 11px 12px;
		border-radius: 10px;
		margin-bottom: 2px;
		border: 1px solid transparent;
	}
	.note .mk {
		margin-top: 3px;
	}
	.note:hover {
		background: var(--hover);
	}
	.note.on {
		background: var(--selected);
		border-color: var(--selected-line);
	}
	.body {
		min-width: 0;
		flex: 1;
	}
	.title {
		display: block;
		font-weight: 500;
		font-size: 13.5px;
		padding-right: 16px;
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
	.chip {
		--c: var(--faint);
		display: inline-flex;
		align-items: center;
		height: 20px;
		margin-top: 7px;
		padding: 0 8px;
		border-radius: 6px;
		line-height: 1;
		font-size: 11.5px;
		color: var(--c);
		background: color-mix(in srgb, var(--c) 16%, transparent);
	}
	.pin {
		position: absolute;
		top: 12px;
		right: 12px;
		color: var(--accent);
		display: grid;
	}
	.when {
		margin: 14px 10px 6px;
		font-size: 12px;
		color: var(--muted);
	}
	.when:first-child {
		margin-top: 4px;
	}
	.sortpop {
		top: 96px;
		right: 12px;
		width: 190px;
	}
	.list {
		position: relative;
	}
	.links {
		display: flex;
		align-items: center;
		gap: 6px;
		flex-wrap: wrap;
		padding: 8px 20px;
		border-top: 1px solid var(--line);
		color: var(--muted);
		font-size: 12px;
		flex: none;
	}
	.links .lead {
		margin-right: 4px;
	}
	.linkchip {
		max-width: 200px;
		height: 24px;
		padding: 0 10px;
		border-radius: 999px;
		background: var(--hover);
		color: var(--accent-text);
		font-size: 12px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.linkchip:hover {
		background: var(--press);
	}
	.dialog.history {
		width: min(760px, 94vw);
	}
	.vbody {
		display: grid;
		grid-template-columns: 220px minmax(0, 1fr);
		gap: 12px;
		height: min(420px, 56vh);
		margin-top: 6px;
	}
	.vlist {
		overflow-y: auto;
		display: grid;
		align-content: start;
		gap: 2px;
	}
	.vrow {
		display: grid;
		gap: 2px;
		padding: 8px 10px;
		border-radius: 8px;
		text-align: left;
		min-width: 0;
	}
	.vrow:hover {
		background: var(--hover);
	}
	.vrow.on {
		background: var(--selected);
		box-shadow: inset 2px 0 0 var(--accent);
	}
	.vwhen {
		font-weight: 500;
	}
	.vprev,
	.vwords {
		color: var(--muted);
		font-size: 12px;
	}
	.vtext {
		margin: 0;
		padding: 12px 14px;
		overflow: auto;
		border-radius: 10px;
		background: var(--field);
		font: 13px/1.6 var(--sans);
		white-space: pre-wrap;
		word-break: break-word;
	}
	.vnone {
		margin: 8px 4px 12px;
		color: var(--muted);
		line-height: 1.5;
	}
	.history .actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		margin-top: 12px;
	}
	.primary:disabled {
		opacity: 0.4;
		cursor: default;
	}
	.dialog.wide {
		width: min(520px, 92vw);
	}
	.prefs {
		display: grid;
		gap: 4px;
		padding-top: 4px;
	}
	.pref {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		padding: 12px 2px;
		border-bottom: 1px solid var(--line);
	}
	.what {
		display: grid;
		gap: 2px;
		min-width: 0;
	}
	.what strong {
		font-weight: 500;
	}
	.what span {
		color: var(--muted);
		font-size: 12.5px;
		line-height: 1.4;
	}
	.what code {
		font-family: var(--mono);
		font-size: 11.5px;
	}
	.seg {
		display: flex;
		padding: 2px;
		gap: 2px;
		border-radius: 9px;
		background: var(--field);
		flex: none;
	}
	.seg button {
		height: 26px;
		padding: 0 11px;
		border-radius: 7px;
		color: var(--muted);
		font-size: 12.5px;
		white-space: nowrap;
	}
	.seg button:hover {
		color: var(--text);
	}
	.seg button.on {
		background: var(--accent);
		color: var(--accent-ink);
	}
	.switch {
		width: 38px;
		height: 22px;
		border-radius: 11px;
		background: var(--field);
		padding: 2px;
		flex: none;
		display: flex;
	}
	.switch span {
		width: 18px;
		height: 18px;
		border-radius: 50%;
		background: var(--muted);
		transition: transform 0.14s;
	}
	.switch.on {
		background: var(--accent);
	}
	.switch.on span {
		background: var(--accent-ink);
		transform: translateX(16px);
	}
	.prefs .folder {
		padding: 14px 2px 0;
	}
	.folder .row {
		display: flex;
		gap: 8px;
	}
	.folder .path {
		flex: 1;
		min-width: 0;
		height: 34px;
		line-height: 34px;
		padding: 0 11px;
		border-radius: 8px;
		background: var(--field);
		border: 1px solid var(--line);
		font-family: var(--mono);
		font-size: 12px;
	}
	.folder .row .primary {
		white-space: nowrap;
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
		flex: none;
	}
	.file {
		display: flex;
		align-items: center;
		gap: 7px;
		min-width: 0;
		height: 26px;
		margin-left: 6px;
		padding: 0 10px;
		border-radius: 7px;
		background: var(--hover);
		color: var(--muted);
		font-family: var(--mono);
		font-size: 11.5px;
	}
	.file span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.file:hover {
		background: var(--press);
		color: var(--text);
	}
	.editor {
		flex: 1;
		min-height: 0;
		padding-top: 16px;
	}
	.badge {
		font-size: 12px;
		color: var(--muted);
		padding-right: 6px;
	}
	.badge + .text {
		margin-left: 2px;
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
	.text {
		white-space: nowrap;
		font-weight: 500;
		transition: background 0.12s, border-color 0.12s, color 0.12s;
	}
	.text:not(.danger) {
		background: var(--raised);
		border: 1px solid var(--selected-line);
	}
	.text:not(.danger):hover {
		background: var(--press);
	}
	.text.danger {
		color: var(--red);
		border: 1px solid color-mix(in srgb, var(--red) 40%, transparent);
	}
	.text.danger:hover {
		background: color-mix(in srgb, var(--red) 14%, transparent);
		border-color: var(--red);
	}
	.text.danger.armed {
		background: var(--red);
		border-color: var(--red);
		color: #fff;
	}
	.status {
		display: flex;
		align-items: center;
		gap: 6px;
		height: 38px;
		padding: 0 20px;
		border-top: 1px solid var(--line);
		color: var(--muted);
		font-size: 12px;
		flex: none;
		white-space: nowrap;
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
		font-weight: 500;
	}
	.primary:hover {
		filter: brightness(1.07);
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
	.tagpop {
		width: 248px;
		padding: 10px;
	}
	.tagpop input,
	.folder input {
		width: 100%;
		height: 34px;
		padding: 0 11px;
		border-radius: 8px;
		border: 1px solid var(--line);
		background: var(--field);
		outline: none;
	}
	.tagpop input:focus,
	.folder input:focus {
		border-color: var(--accent);
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-top: 10px;
		max-height: 132px;
		overflow: auto;
	}
	.popover .tagchip {
		width: auto;
		height: 26px;
		padding: 0 10px;
		border-radius: 999px;
		font-size: 12px;
		color: var(--c);
		background: color-mix(in srgb, var(--c) 16%, transparent);
	}
	.popover .tagchip:hover {
		background: color-mix(in srgb, var(--c) 28%, transparent);
	}
	.folder {
		display: grid;
		gap: 12px;
		padding: 4px 4px 2px;
	}
	.folder p {
		margin: 0;
		color: var(--muted);
		line-height: 1.5;
	}
	.folder .err {
		color: var(--red);
	}
	.folder .actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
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
		background: var(--accent);
		border-color: var(--accent);
	}
	.box.checked :global(svg) {
		color: var(--accent-ink);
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

	/* shortcuts dialog */
	@media (max-width: 760px) {
		.overlay {
			place-items: end center;
		}
		.overlay .dialog {
			width: 100%;
			max-height: 88dvh;
			overflow-y: auto;
			border-radius: 18px 18px 0 0;
			border-bottom: 0;
			padding-bottom: 22px;
		}
		.vbody {
			grid-template-columns: 1fr;
			height: auto;
		}
		.vlist {
			max-height: 160px;
		}
	}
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
		font-size: 16px;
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

	.ctx {
		position: fixed;
		z-index: 40;
		width: 228px;
		padding: 6px;
		background: var(--raised);
		border: 1px solid var(--line);
		border-radius: 12px;
		box-shadow: var(--shadow);
	}
	.ctx button {
		width: 100%;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		height: 32px;
		padding: 0 10px;
		border-radius: 7px;
		text-align: left;
	}
	.ctx button:hover:not(:disabled) {
		background: var(--hover);
	}
	.ctx button:disabled {
		color: var(--faint);
		cursor: default;
	}
	.ctx button.danger {
		color: var(--red);
	}
	.ctx kbd {
		background: none;
		padding: 0;
		color: var(--faint);
		font-size: 11.5px;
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

	.hide {
		display: none !important;
	}
	/* Phone layout: one screen at a time, the sidebar slides in over it. */
	.app.mobile {
		display: block;
		height: 100dvh;
	}
	.app.mobile .list,
	.app.mobile .pane {
		width: 100%;
		height: 100dvh;
		border-right: 0;
	}
	.app.mobile .sidebar {
		position: fixed;
		top: 0;
		bottom: 0;
		left: 0;
		width: min(300px, 86vw);
		z-index: 30;
		transform: translateX(-102%);
		transition: transform 0.2s ease;
		padding-top: 24px;
	}
	.app.mobile .sidebar.open {
		transform: none;
		box-shadow: var(--shadow);
	}
	.app.mobile .sidebar .brand .push {
		display: none;
	}
	.scrim {
		position: fixed;
		inset: 0;
		background: rgba(0, 0, 0, 0.35);
		z-index: 25;
	}
	/* Thumb zone: everything you tap sits in a dock at the bottom; the top is for reading. */
	.app.mobile .list {
		position: relative;
	}
	.app.mobile .list > .tools {
		order: 10;
		padding: 8px 12px 10px;
		gap: 10px;
		border-top: 1px solid var(--line);
		background: var(--list);
	}
	.app.mobile .search {
		height: 48px;
		border-radius: 24px;
		font-size: 15px;
	}
	.app.mobile .add {
		width: 52px;
		height: 52px;
		box-shadow: 0 3px 10px rgba(0, 0, 0, 0.22);
	}
	.app.mobile .pane > .bar {
		order: 10;
		height: 56px;
		padding: 0 6px;
		gap: 2px;
		border-top: 1px solid var(--line);
		background: var(--bg);
	}
	.app.mobile .bar .badge {
		display: none;
	}
	.app.mobile .pane .popover {
		top: auto;
		bottom: 62px;
		right: 8px;
		width: min(280px, calc(100vw - 16px));
	}
	.app.mobile .popover button {
		height: 46px;
	}
	.app.mobile .tagpop input {
		height: 44px;
	}
	.app.mobile .icon,
	.app.mobile .nav,
	.app.mobile .note {
		min-height: 44px;
	}
	.app.mobile .icon {
		min-width: 44px;
	}
	.app.mobile .bar .icon:first-child {
		transform: rotate(180deg);
	}

	/* The PDF export prints this article and nothing else. */
	.print-root {
		display: none;
	}
	@media print {
		:global(html),
		:global(body) {
			height: auto;
			overflow: visible;
			background: #fff;
		}
		.app,
		.overlay,
		.toast {
			display: none !important;
		}
		.print-root {
			display: block;
			color: #1f1e1c;
			font: 11pt/1.65 var(--sans);
		}
		.print-root :global(h1) {
			font-size: 22pt;
			line-height: 1.25;
			margin: 0 0 14pt;
		}
		.print-root :global(h2) {
			font-size: 15pt;
			margin: 18pt 0 6pt;
		}
		.print-root :global(h3) {
			font-size: 12.5pt;
			margin: 14pt 0 4pt;
		}
		.print-root :global(h1),
		.print-root :global(h2),
		.print-root :global(h3) {
			break-after: avoid;
		}
		.print-root :global(p),
		.print-root :global(li) {
			orphans: 3;
			widows: 3;
		}
		.print-root :global(a) {
			color: #946400;
		}
		.print-root :global(img) {
			max-width: 100%;
			break-inside: avoid;
			border-radius: 6pt;
		}
		.print-root :global(code) {
			font-family: var(--mono);
			font-size: 0.92em;
			background: #f1efea;
			padding: 0.1em 0.35em;
			border-radius: 3pt;
		}
		.print-root :global(pre) {
			background: #f1efea;
			padding: 10pt;
			border-radius: 6pt;
			white-space: pre-wrap;
			break-inside: avoid;
		}
		.print-root :global(pre code) {
			background: none;
			padding: 0;
		}
		.print-root :global(blockquote) {
			margin: 0;
			padding-left: 12pt;
			border-left: 3pt solid #f2c14e;
			color: #76736c;
		}
	}
</style>
