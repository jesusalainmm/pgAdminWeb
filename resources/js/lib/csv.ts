/** Reading enough of a CSV file to show it and pair its fields with columns. The server's `COPY` does the real reading. */

/**
 * The first `limit` records of `text`. `whole` says that `text` is the whole file: otherwise its last record may be
 * cut, and is left out.
 */
export function parseCsv(text: string, delimiter: string, limit: number, whole: boolean): string[][] {
    const records: string[][] = [];
    let record: string[] = [];
    let field = '';
    let quoted = false;

    for (let at = 0; at < text.length && records.length < limit; at += 1) {
        const character = text[at];

        if (quoted) {
            if (character !== '"') {
                field += character;
            } else if (text[at + 1] === '"') {
                field += '"';
                at += 1;
            } else {
                quoted = false;
            }
        } else if (character === '"') {
            quoted = true;
        } else if (character === delimiter) {
            record.push(field);
            field = '';
        } else if (character === '\n') {
            record.push(field.endsWith('\r') ? field.slice(0, -1) : field);
            records.push(record);
            record = [];
            field = '';
        } else {
            field += character;
        }
    }

    if (whole && records.length < limit && (field !== '' || record.length > 0)) {
        record.push(field);
        records.push(record);
    }

    return records;
}

/** The separator the first line uses most, outside quotes. */
export function detectDelimiter(text: string): string {
    const counts = new Map([
        [',', 0],
        [';', 0],
        ['\t', 0],
        ['|', 0],
    ]);
    let quoted = false;

    for (const character of text) {
        if (character === '"') {
            quoted = !quoted;
        } else if (!quoted && character === '\n') {
            break;
        } else if (!quoted && counts.has(character)) {
            counts.set(character, (counts.get(character) ?? 0) + 1);
        }
    }

    return [...counts].reduce((best, next) => (next[1] > best[1] ? next : best))[0];
}
