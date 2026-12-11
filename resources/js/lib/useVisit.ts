import { router } from '@inertiajs/react';
import { useState } from 'react';

type Method = 'post' | 'put' | 'delete';

/**
 * Sends a change to the server and keeps what came back: validation errors, and whether it is still working.
 * The server answers a refused statement the same way as a failed field, so both end up in `errors`.
 */
export function useVisit() {
    const [errors, setErrors] = useState<Record<string, string>>({});
    const [processing, setProcessing] = useState(false);

    return {
        errors,
        processing,
        clear: () => setErrors({}),
        send: (method: Method, url: string, data: Record<string, unknown>, onSuccess?: () => void) => {
            router.visit(url, {
                method,
                data: data as never,
                preserveScroll: true,
                preserveState: true,
                onStart: () => setProcessing(true),
                onError: (received) => setErrors(received),
                onSuccess: () => {
                    setErrors({});
                    onSuccess?.();
                },
                onFinish: () => setProcessing(false),
            });
        },
    };
}
