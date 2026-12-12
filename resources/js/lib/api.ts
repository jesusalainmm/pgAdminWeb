import { router } from '@inertiajs/react';

let epoch: string | null = null;

/** Remembers which connection this tab is on, so the server can refuse a request from a stale tab. */
export function setEpoch(value: string | null): void {
    epoch = value;
}

export function currentEpoch(): string | null {
    return epoch;
}

export class ApiError extends Error {
    constructor(
        readonly status: number,
        message: string,
    ) {
        super(message);
    }
}

/** A background GET that answers JSON, such as the navigation tree. */
export async function getJson<T>(url: string, signal?: AbortSignal): Promise<T> {
    const response = await fetch(url, {
        headers: { Accept: 'application/json', ...(epoch ? { 'X-Connection-Epoch': epoch } : {}) },
        credentials: 'same-origin',
        signal,
    });

    // A redirect means the session ended; a 409 means another tab switched the connection.
    if (response.redirected || response.status === 409) {
        router.reload();
        throw new ApiError(response.status, 'La sesión cambió. Recargando…');
    }

    if (!response.ok) {
        throw new ApiError(response.status, response.status === 404 ? 'No se encontró.' : 'No se pudo cargar.');
    }

    return (await response.json()) as T;
}

/** The token a request that changes something must send back, from the cookie the server sets for it. */
function xsrfToken(): string {
    const cookie = document.cookie.split('; ').find((pair) => pair.startsWith('XSRF-TOKEN='));

    return cookie ? decodeURIComponent(cookie.slice('XSRF-TOKEN='.length)) : '';
}

const POST_FAILURES: Record<number, string> = {
    404: 'No se encontró.',
    408: 'El servidor tardó demasiado en responder.',
    413: 'El texto es demasiado grande.',
    503: 'El servidor no está disponible o tardó demasiado.',
};

/** The message of a refused form: the first of its field errors. */
async function refusal(response: Response): Promise<string | undefined> {
    const body = (await response.json().catch(() => null)) as { errors?: Record<string, string[]> } | null;

    return Object.values(body?.errors ?? {})[0]?.[0];
}

/** A background request that changes something and answers JSON, for what must not reload the page. */
export async function sendJson<T>(method: 'POST' | 'DELETE', url: string, body?: unknown): Promise<T> {
    const response = await fetch(url, {
        method,
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-XSRF-TOKEN': xsrfToken(),
            ...(epoch ? { 'X-Connection-Epoch': epoch } : {}),
        },
        credentials: 'same-origin',
        body: body === undefined ? undefined : JSON.stringify(body),
    });

    // The session ended (a redirect to the login, or an expired token) or another tab switched the connection.
    if (response.redirected || response.status === 409 || response.status === 419) {
        router.reload();
        throw new ApiError(response.status, 'La sesión cambió. Recargando…');
    }

    if (!response.ok) {
        const message = response.status === 422 ? await refusal(response) : POST_FAILURES[response.status];

        throw new ApiError(response.status, message ?? 'No se pudo completar la petición.');
    }

    return (await response.json()) as T;
}
