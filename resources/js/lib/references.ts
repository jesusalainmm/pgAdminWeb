import type { BrowseColumn, BrowseTable, ForeignKeyLink } from '../types';

/**
 * The foreign key a column is by itself. One of several columns can't be chosen a value at a time, so it gets the
 * plain field.
 */
export function referenceOf(table: Pick<BrowseTable, 'foreignKeys'>, column: BrowseColumn): ForeignKeyLink | undefined {
    return table.foreignKeys.find((key) => key.columns.length === 1 && key.columns[0] === column.name);
}
