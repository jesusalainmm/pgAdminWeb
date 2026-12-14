import { router } from '@inertiajs/react';
import { useRef, useState } from 'react';
import type { ListingQuery } from '../types';

/** The filters of a list the server searches and pages: they live in the address, so the page can be shared. */
export function useListing(url: string, query: ListingQuery) {
    const [filter, setFilter] = useState(query.filter ?? '');
    const timer = useRef<number | undefined>(undefined);

    const visit = (next: { schema?: string | null; filter?: string | null; page?: number }) => {
        const data: Record<string, string | number> = {};
        const schema = next.schema === undefined ? query.schema : next.schema;
        const text = next.filter === undefined ? query.filter : next.filter;

        if (schema) {
            data.schema = schema;
        }

        if (text) {
            data.filter = text;
        }

        if ((next.page ?? 1) > 1) {
            data.page = next.page ?? 1;
        }

        router.get(url, data, { preserveState: true, preserveScroll: true, replace: true });
    };

    return {
        filter,
        /** Asks the server once typing pauses. */
        search: (text: string) => {
            setFilter(text);
            window.clearTimeout(timer.current);
            timer.current = window.setTimeout(() => visit({ filter: text.trim() }), 300);
        },
        visit,
    };
}
