import { Dialog, DialogBackdrop, DialogPanel, DialogTitle } from '@headlessui/react';
import clsx from 'clsx';
import type { ReactNode } from 'react';

interface Props {
    open: boolean;
    onClose: () => void;
    title: ReactNode;
    size?: 'sm' | 'md' | 'lg';
    children: ReactNode;
}

const SIZES = { sm: 'max-w-sm', md: 'max-w-xl', lg: 'max-w-3xl' };

/** A dialog that scrolls inside itself, so a long form stays usable on a phone. */
export default function Modal({ open, onClose, title, size = 'md', children }: Props) {
    return (
        <Dialog open={open} onClose={onClose} className="relative z-40">
            <DialogBackdrop transition className="fixed inset-0 bg-black/40 transition-opacity data-closed:opacity-0" />
            <div className="fixed inset-0 flex items-center justify-center overflow-y-auto p-3 sm:p-4">
                <DialogPanel
                    transition
                    className={clsx(
                        'flex max-h-[calc(100dvh-1.5rem)] w-full flex-col rounded-lg bg-white shadow-xl transition data-closed:scale-95 data-closed:opacity-0 sm:max-h-[calc(100dvh-2rem)] dark:bg-gray-800',
                        SIZES[size],
                    )}
                >
                    <DialogTitle className="shrink-0 border-b border-gray-200 px-5 py-3 text-lg font-semibold dark:border-gray-700">
                        {title}
                    </DialogTitle>
                    {children}
                </DialogPanel>
            </div>
        </Dialog>
    );
}

export function ModalBody({ children }: { children: ReactNode }) {
    return <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">{children}</div>;
}

export function ModalFooter({ children }: { children: ReactNode }) {
    return (
        <div className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-gray-200 px-5 py-3 dark:border-gray-700">
            {children}
        </div>
    );
}

/** Where a refused statement shows: the server says why in its own words. */
export function FormError({ message }: { message?: string }) {
    if (!message) {
        return null;
    }

    return (
        <p
            role="alert"
            className="rounded border border-red-300 bg-red-50 p-3 text-sm break-words text-red-800 dark:border-red-800 dark:bg-red-950 dark:text-red-200"
        >
            {message}
        </p>
    );
}
