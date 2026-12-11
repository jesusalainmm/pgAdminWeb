import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import AppShell from './components/layout/AppShell';
import { currentEpoch, setEpoch } from './lib/api';
import { watchAppearance } from './lib/appearance';

watchAppearance();

// Set on the first load and on every visit, before a request leaves for the server.
router.on('navigate', (event) => setEpoch(event.detail.page.props.epoch));

void createInertiaApp({
    serverHead: true,
    title: (title) => (title ? `${title} · PostgreAdmin` : 'PostgreAdmin'),
    progress: {
        color: '#1d4ed8',
    },
    // The login lives outside the shell, and so does an error page when nobody is signed in.
    layout: (name, page) => {
        if (name.startsWith('Auth/')) {
            return undefined;
        }

        return name === 'Error' && !page.props.connection ? undefined : AppShell;
    },
    defaults: {
        visitOptions: (_href, options) => {
            const epoch = currentEpoch();

            return { headers: { ...options.headers, ...(epoch ? { 'X-Connection-Epoch': epoch } : {}) } };
        },
    },
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
