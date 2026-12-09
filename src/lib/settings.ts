import { api } from './api';

export type Settings = {
	theme: 'system' | 'light' | 'dark';
	size: 'small' | 'medium' | 'large';
	/** Days a note stays in the trash before it is deleted for good; 0 keeps it forever. */
	trashDays: number;
	sort: 'modified' | 'title';
	/** Look on GitHub for a newer Pith and say so in the sidebar. */
	checkUpdates: boolean;
};

const KEY = 'pith-settings';
export const defaults: Settings = { theme: 'system', size: 'medium', trashDays: 0, sort: 'modified', checkUpdates: true };
/** The whole interface scales, not just the note text. */
export const zoomLevels = { small: 0.9, medium: 1, large: 1.2 };

export function loadSettings(): Settings {
	try {
		return { ...defaults, ...JSON.parse(localStorage.getItem(KEY) ?? '{}') };
	} catch {
		return { ...defaults };
	}
}

export function saveSettings(s: Settings) {
	localStorage.setItem(KEY, JSON.stringify(s));
	applySettings(s);
}

function zoomTo(factor: number) {
	api.setZoom(factor).catch(() => {});
}

export function applySettings(s: Settings) {
	const root = document.documentElement;
	if (s.theme === 'system') root.removeAttribute('data-theme');
	else root.dataset.theme = s.theme;
	zoomTo(zoomLevels[s.size]);
}

// ---- update notice: asks GitHub for the newest release, at most once an hour ----
const UPDATE_KEY = 'pith-update';
type UpdateState = { checked: number; latest: string; dismissed: string };
const loadUpdate = (): UpdateState => {
	try {
		return { checked: 0, latest: '', dismissed: '', ...JSON.parse(localStorage.getItem(UPDATE_KEY) ?? '{}') };
	} catch {
		return { checked: 0, latest: '', dismissed: '' };
	}
};
const saveUpdate = (u: UpdateState) => localStorage.setItem(UPDATE_KEY, JSON.stringify(u));

/** True when `a` is a newer version than `b` (both like 1.2.3). */
export function isNewer(a: string, b: string): boolean {
	const n = (v: string) => v.replace(/^v/, '').split('.').map((x) => parseInt(x, 10) || 0);
	const [x, y] = [n(a), n(b)];
	for (let i = 0; i < 3; i++) {
		if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) > (y[i] ?? 0);
	}
	return false;
}

/** The newer version to announce, or '' when there is none, it was dismissed, or the check is off. */
export async function newerVersion(current: string, enabled: boolean): Promise<string> {
	if (!enabled) return '';
	let u = loadUpdate();
	// ask again after an hour while nothing newer is known (a release can appear any time),
	// and after a day once an update is already announced
	const known = u.latest !== '' && isNewer(u.latest, current);
	if (Date.now() - u.checked > (known ? 24 : 1) * 3600 * 1000) {
		try {
			const res = await fetch('https://api.github.com/repos/LucaMimmo05/pith/releases?per_page=5', {
				headers: { Accept: 'application/vnd.github+json' }
			});
			if (res.ok) {
				const all: { tag_name: string; draft: boolean }[] = await res.json();
				const latest = all.find((r) => !r.draft)?.tag_name.replace(/^v/, '') ?? '';
				u = { ...u, checked: Date.now(), latest };
				saveUpdate(u);
			}
		} catch {
			// offline or rate limited: try again on the next start
		}
	}
	return u.latest && u.latest !== u.dismissed && isNewer(u.latest, current) ? u.latest : '';
}

export function dismissUpdate(version: string) {
	saveUpdate({ ...loadUpdate(), dismissed: version });
}
