const UNITS = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];

/** 1536 becomes `1,5 KB`. */
export function formatBytes(bytes: number | null | undefined): string {
    if (bytes === null || bytes === undefined) {
        return '—';
    }

    let value = bytes;
    let unit = 0;

    while (value >= 1024 && unit < UNITS.length - 1) {
        value /= 1024;
        unit++;
    }

    return `${value.toLocaleString('es', { maximumFractionDigits: unit === 0 ? 0 : 1 })} ${UNITS[unit]}`;
}

/** An ISO moment as the `datetime-local` input wants it, in the browser's time zone. Empty for "never". */
export function toLocalInput(iso: string | null): string {
    if (!iso || iso === 'infinity') {
        return '';
    }

    const date = new Date(iso);

    if (Number.isNaN(date.getTime())) {
        return '';
    }

    const pad = (value: number) => String(value).padStart(2, '0');

    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** The other way: what a `datetime-local` input holds, as the UTC moment the server stores. */
export function fromLocalInput(value: string): string | null {
    const date = new Date(value);

    return value === '' || Number.isNaN(date.getTime()) ? null : date.toISOString().replace(/\.\d{3}Z$/, 'Z');
}

export function formatMoment(iso: string | null): string {
    if (!iso) {
        return 'Nunca';
    }

    if (iso === 'infinity') {
        return 'Nunca';
    }

    const date = new Date(iso);

    return Number.isNaN(date.getTime()) ? iso : date.toLocaleString('es');
}

/** 3723 becomes `1 h 2 min`; under a minute keeps a decimal. */
export function formatDuration(seconds: number | null | undefined): string {
    if (seconds === null || seconds === undefined) {
        return '—';
    }

    if (seconds < 1) {
        return `${Math.max(0, Math.round(seconds * 1000))} ms`;
    }

    if (seconds < 60) {
        return `${seconds.toLocaleString('es', { maximumFractionDigits: 1 })} s`;
    }

    const whole = Math.floor(seconds);
    const days = Math.floor(whole / 86400);
    const hours = Math.floor((whole % 86400) / 3600);
    const minutes = Math.floor((whole % 3600) / 60);

    if (days > 0) {
        return `${days} d ${hours} h`;
    }

    return hours > 0 ? `${hours} h ${minutes} min` : `${minutes} min ${whole % 60} s`;
}

export function formatCount(value: number | null | undefined): string {
    return value === null || value === undefined ? '—' : value.toLocaleString('es');
}

/** A moment the server gave in seconds since 1970, in the browser's time zone. */
export function formatEpoch(seconds: number | null | undefined): string {
    return seconds === null || seconds === undefined ? '—' : new Date(seconds * 1000).toLocaleString('es');
}
