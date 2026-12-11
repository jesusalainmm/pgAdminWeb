import {
    faCode,
    faCubes,
    faEye,
    faGears,
    faHashtag,
    faLayerGroup,
    faLink,
    faTable,
    faTags,
    type IconDefinition,
} from '@fortawesome/free-solid-svg-icons';
import type { Kind } from '../../types';

export const KIND_ICONS: Record<Kind, IconDefinition> = {
    tables: faTable,
    views: faEye,
    'materialized-views': faLayerGroup,
    'foreign-tables': faLink,
    sequences: faHashtag,
    functions: faCode,
    procedures: faGears,
    types: faCubes,
    domains: faTags,
};
