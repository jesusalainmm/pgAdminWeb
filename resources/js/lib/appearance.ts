import { useSyncExternalStore } from 'react';

export type Appearance = 'light' | 'dark' | 'system';

const KEY = 'appearance';
const listeners = new Set<() => void>();

function read(): Appearance {
    try {
        const saved = localStorage.getItem(KEY);

        return saved === 'light' || saved === 'dark' ? saved : 'system';
    } catch {
        return 'system';
    }
}

function systemPrefersDark(): boolean {
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
}

/** Puts the `dark` class on <html>. The inline script in app.html does the same before the first paint. */
function apply(appearance: Appearance): void {
    const dark = appearance === 'dark' || (appearance === 'system' && systemPrefersDark());

    document.documentElement.classList.toggle('dark', dark);
    document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
}

function notify(): void {
    listeners.forEach((listener) => listener());
}

export function setAppearance(appearance: Appearance): void {
    try {
        localStorage.setItem(KEY, appearance);
    } catch {
        // Private mode: the choice lasts until the page closes.
    }

    apply(appearance);
    notify();
}

/** Follows the operating system while the choice is "system", and other tabs when they change it. */
export function watchAppearance(): void {
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => apply(read()));
    window.addEventListener('storage', (event) => {
        if (event.key === KEY) {
            apply(read());
            notify();
        }
    });
}

function subscribe(listener: () => void): () => void {
    listeners.add(listener);

    return () => listeners.delete(listener);
}

export function useAppearance(): [Appearance, (appearance: Appearance) => void] {
    return [useSyncExternalStore(subscribe, read, () => 'system'), setAppearance];
}

/** Whether the page is dark right now, for what draws its own colours and can't follow the `dark:` classes. */
export function useDark(): boolean {
    return useSyncExternalStore(
        (listener) => {
            const observer = new MutationObserver(listener);

            observer.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });

            return () => observer.disconnect();
        },
        () => document.documentElement.classList.contains('dark'),
        () => false,
    );
}
