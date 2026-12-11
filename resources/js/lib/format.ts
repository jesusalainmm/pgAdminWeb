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
