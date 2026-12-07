import { api } from './api';

export type Settings = {
	theme: 'system' | 'light' | 'dark';
	size: 'small' | 'medium' | 'large';
	/** Days a note stays in the trash before it is deleted for good; 0 keeps it forever. */
	trashDays: number;
	sort: 'modified' | 'title';
};

const KEY = 'pith-settings';
export const defaults: Settings = { theme: 'system', size: 'medium', trashDays: 0, sort: 'modified' };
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
