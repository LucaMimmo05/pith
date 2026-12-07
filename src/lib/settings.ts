export type Settings = {
	theme: 'system' | 'light' | 'dark';
	size: 'small' | 'medium' | 'large';
	/** Days a note stays in the trash before it is deleted for good; 0 keeps it forever. */
	trashDays: number;
	sort: 'modified' | 'title';
};

const KEY = 'pith-settings';
export const defaults: Settings = { theme: 'system', size: 'medium', trashDays: 0, sort: 'modified' };
const sizes = { small: '13px', medium: '14px', large: '16px' };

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

export function applySettings(s: Settings) {
	const root = document.documentElement;
	if (s.theme === 'system') root.removeAttribute('data-theme');
	else root.dataset.theme = s.theme;
	root.style.setProperty('--editor-size', sizes[s.size]);
}
