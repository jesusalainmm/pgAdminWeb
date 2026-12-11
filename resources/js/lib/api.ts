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
