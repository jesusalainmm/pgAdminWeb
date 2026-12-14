import type { Diagram, DiagramForeignKey, DiagramTable } from '../../types';

export type Aggregate = 'count' | 'countDistinct' | 'sum' | 'average' | 'minimum' | 'maximum';

export type Operator =
    | 'equal'
    | 'notEqual'
    | 'less'
    | 'lessOrEqual'
    | 'greater'
    | 'greaterOrEqual'
    | 'like'
    | 'ilike'
    | 'in'
    | 'isNull'
    | 'isNotNull';

export interface Join {
    /** The id of the earlier table. */
    from: number;
    constraint: string;
    toParent: boolean;
    left: boolean;
}

export interface Source {
    id: number;
    table: DiagramTable;
    /** `null` for the first. */
    join: Join | null;
}

export interface Output {
    id: number;
    source: number;
    /** `null` for `count(*)`. */
    column: string | null;
    aggregate: Aggregate | '';
    alias: string;
    sort: '' | 'ascending' | 'descending';
}

export interface Filter {
    id: number;
    source: number;
    column: string;
    operator: Operator;
    value: string;
}

export interface Choice {
    sources: Source[];
    outputs: Output[];
    filters: Filter[];
    matchAny: boolean;
    distinct: boolean;
    limit: string;
}

export const EMPTY: Choice = {
    sources: [],
    outputs: [],
    filters: [],
    matchAny: false,
    distinct: false,
    limit: '100',
};

export const tableName = (table: DiagramTable) => `${table.schema}.${table.name}`;

/** An id nobody in the list has. */
export const nextId = (items: { id: number }[]) => items.reduce((highest, item) => Math.max(highest, item.id), 0) + 1;

/** What the script calls each table: its name, or `name_2` when it is there twice, as the server writes it. */
export function aliases(sources: Source[]): Map<number, string> {
    const names = new Map<number, string>();
    const taken = new Set<string>();

    for (const { id, table } of sources) {
        let name = table.name;

        for (let number = 2; taken.has(name); number++) {
            name = `${table.name}_${number}`;
        }

        taken.add(name);
        names.set(id, name);
    }

    return names;
}

export interface JoinOption {
    key: string;
    from: number;
    constraint: string;
    toParent: boolean;
    table: DiagramTable;
    label: string;
}

/** The tables a foreign key reaches from the chosen ones, in both directions. */
export function joinOptions(diagram: Diagram, sources: Source[]): JoinOption[] {
    const names = aliases(sources);
    const find = (schema: string, name: string) =>
        diagram.tables.find((table) => table.schema === schema && table.name === name);

    return sources.flatMap((source) => {
        const option = (key: DiagramForeignKey, toParent: boolean): JoinOption[] => {
            const table = toParent ? find(key.targetSchema, key.targetTable) : find(key.schema, key.table);
            // A key already used to join these two would only repeat them.
            const used = sources.some(
                (other) =>
                    other.join?.constraint === key.name &&
                    ((other.join.from === source.id && other.join.toParent === toParent && other.table === table) ||
                        (other.id === source.id && other.join.toParent !== toParent)),
            );

            if (!table || used) {
                return [];
            }

            const holder = toParent ? names.get(source.id) : table.name;
            const referenced = toParent ? table.name : names.get(source.id);

            return [
                {
                    key: `${source.id}/${toParent ? 'p' : 'c'}/${tableName(table)}/${key.name}`,
                    from: source.id,
                    constraint: key.name,
                    toParent,
                    table,
                    label: `${tableName(table)}: ${holder}(${key.columns.join(', ')}) → ${referenced}`,
                },
            ];
        };
        const { schema, name } = source.table;

        return diagram.foreignKeys.flatMap((key) => [
            ...(key.schema === schema && key.table === name ? option(key, true) : []),
            ...(key.targetSchema === schema && key.targetTable === name ? option(key, false) : []),
        ]);
    });
}

/** Without the table `id` and every one that joins through it, with what was chosen from them. */
export function without(choice: Choice, id: number): Choice {
    const gone = new Set([id]);

    // A table only joins earlier ones, so one pass in order finds them all.
    for (const source of choice.sources) {
        if (source.join && gone.has(source.join.from)) {
            gone.add(source.id);
        }
    }

    return {
        ...choice,
        sources: choice.sources.filter((source) => !gone.has(source.id)),
        outputs: choice.outputs.filter((output) => !gone.has(output.source)),
        filters: choice.filters.filter((filter) => !gone.has(filter.source)),
    };
}

/** As the server takes it: tables by their place in the list. */
export function toSelection({ sources, outputs, filters, matchAny, distinct, limit }: Choice) {
    const place = new Map(sources.map((source, index) => [source.id, index]));

    return {
        tables: sources.map(({ table, join }) => ({
            schema: table.schema,
            name: table.name,
            join: join && { ...join, from: place.get(join.from) },
        })),
        columns: outputs.map((output) => ({
            table: place.get(output.source),
            column: output.column,
            aggregate: output.aggregate || null,
            alias: output.alias.trim() || null,
            sort: output.sort || null,
        })),
        filters: filters.map((filter) => ({
            table: place.get(filter.source),
            column: filter.column,
            operator: filter.operator,
            value: filter.operator === 'isNull' || filter.operator === 'isNotNull' ? null : filter.value,
        })),
        matchAny,
        distinct,
        limit: limit.trim() === '' ? null : Number(limit),
    };
}
