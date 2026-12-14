import type { DiagramForeignKey, DiagramPositions, DiagramTable } from '../types';

// React Flow puts the ids of nodes and handles inside a CSS selector without escaping them, and a PostgreSQL name
// may hold quotes and backslashes: percent-encoded, none of them reaches it.
export const tableKey = (schema: string, name: string) => `${encodeURIComponent(schema)}/${encodeURIComponent(name)}`;

export const handleId = (side: 'l' | 'r', column: string) => `${side}:${encodeURIComponent(column)}`;
export const handleColumn = (id: string) => decodeURIComponent(id.slice(2));

/** What a table takes on the drawing, as its component renders it. */
export const NODE_WIDTH = 256;
const HEADER_HEIGHT = 40;
const ROW_HEIGHT = 24;
const COLUMN_GAP = 96;
const ROW_GAP = 32;

interface Sized {
    key: string;
    height: number;
}

/**
 * Positions for the tables nobody has placed: the ones pointed at on the left, those pointing at them to their
 * right, and the ones without relations in a grid underneath.
 */
export function autoLayout(tables: DiagramTable[], foreignKeys: DiagramForeignKey[]): DiagramPositions {
    const sized = new Map<string, Sized>(
        tables.map((table) => {
            const key = tableKey(table.schema, table.name);

            return [key, { key, height: HEADER_HEIGHT + ROW_HEIGHT * table.columns.length }];
        }),
    );
    const parents = new Map<string, string[]>();
    const related = new Set<string>();

    for (const foreignKey of foreignKeys) {
        const child = tableKey(foreignKey.schema, foreignKey.table);
        const parent = tableKey(foreignKey.targetSchema, foreignKey.targetTable);

        if (child !== parent && sized.has(child) && sized.has(parent)) {
            parents.set(child, [...(parents.get(child) ?? []), parent]);
            related.add(child).add(parent);
        }
    }

    const depths = new Map<string, number>();
    const visiting = new Set<string>();
    const depthOf = (key: string): number => {
        const known = depths.get(key);

        if (known !== undefined) {
            return known;
        }

        visiting.add(key);

        // A table already on the way down closes a cycle, which is cut there.
        const depth = Math.max(
            0,
            ...(parents.get(key) ?? []).filter((parent) => !visiting.has(parent)).map((parent) => depthOf(parent) + 1),
        );

        visiting.delete(key);
        depths.set(key, depth);

        return depth;
    };

    const levels: Sized[][] = [];

    for (const table of sized.values()) {
        if (related.has(table.key)) {
            (levels[depthOf(table.key)] ??= []).push(table);
        }
    }

    const positions: DiagramPositions = {};
    let bottom = 0;

    levels.filter(Boolean).forEach((level, column) => {
        // Next to what they point at, so fewer lines cross.
        const wanted = ({ key }: Sized) => {
            const placed = (parents.get(key) ?? []).flatMap((parent) => positions[parent]?.[1] ?? []);

            return placed.length === 0 ? 0 : placed.reduce((sum, y) => sum + y, 0) / placed.length;
        };
        let y = 0;

        for (const table of level.toSorted((a, b) => wanted(a) - wanted(b))) {
            positions[table.key] = [column * (NODE_WIDTH + COLUMN_GAP), y];
            y += table.height + ROW_GAP;
        }

        bottom = Math.max(bottom, y);
    });

    const alone = [...sized.values()].filter((table) => !related.has(table.key));
    const across = Math.max(levels.length, Math.ceil(Math.sqrt(alone.length)));
    const filled = Array.from({ length: across }, () => (bottom === 0 ? 0 : bottom + ROW_GAP));

    for (const table of alone) {
        const column = filled.indexOf(Math.min(...filled));

        positions[table.key] = [column * (NODE_WIDTH + COLUMN_GAP), filled[column]];
        filled[column] += table.height + ROW_GAP;
    }

    return positions;
}
