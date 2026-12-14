import '@inertiajs/core';
import type { ConnectionView, Toast } from './index';

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: {
            name: string;
            status: string | null;
            connection: ConnectionView | null;
            isRoot: boolean;
            epoch: string | null;
            auditing: boolean;
        };
        flashDataType: {
            toast?: Toast;
        };
    }
}
