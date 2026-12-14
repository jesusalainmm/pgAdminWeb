import { indentWithTab } from '@codemirror/commands';
import { PostgreSQL, sql, type SQLNamespace } from '@codemirror/lang-sql';
import { Compartment, EditorState, Prec } from '@codemirror/state';
import { oneDark } from '@codemirror/theme-one-dark';
import { EditorView, keymap, placeholder, tooltips } from '@codemirror/view';
import { basicSetup } from 'codemirror';
import { useEffect, useEffectEvent, useImperativeHandle, useRef, useState, type Ref } from 'react';
import { format } from 'sql-formatter';
import { useDark } from '../../lib/appearance';
import type { Completion } from '../../lib/sql';

export interface SqlEditorHandle {
    /** The selected text and where it starts, or all of it when nothing is selected. */
    target(): { sql: string; from: number };
    /** Lays out the selection, or everything. False when the text can't be read as SQL. */
    format(): boolean;
    /** Puts the cursor at `offset` (in UTF-16 units, as the editor counts). */
    goTo(offset: number): void;
    /** Replaces the whole text; Ctrl+Z brings back what was there. */
    replace(text: string): void;
}

/** Dots in a name would be read as a path into the namespace. */
const escaped = (name: string) => name.replaceAll('.', '\\.');

function language(completion: Completion | null, defaultSchema: string | undefined) {
    const namespace: Record<string, Record<string, string[]>> = {};

    for (const table of completion?.tables ?? []) {
        (namespace[escaped(table.schema)] ??= {})[escaped(table.name)] = table.columns.map(escaped);
    }

    return sql({
        dialect: PostgreSQL,
        upperCaseKeywords: true,
        schema: namespace as SQLNamespace,
        defaultSchema: defaultSchema ?? completion?.defaultSchema ?? undefined,
    });
}

const layout = EditorView.theme({
    '&': { height: '100%', fontSize: '13px' },
    '.cm-scroller': { fontFamily: 'var(--font-mono)', overflow: 'auto' },
});

interface Props {
    value: string;
    onChange: (value: string) => void;
    onRun: () => void;
    completion: Completion | null;
    /** Where unqualified names are completed from, when the page is that of a schema. */
    defaultSchema?: string;
    /** What an empty editor says, when Ctrl+Enter does something other than run a script. */
    hint?: string;
    ref?: Ref<SqlEditorHandle>;
}

export default function SqlEditor({ value, onChange, onRun, completion, defaultSchema, hint, ref }: Props) {
    const host = useRef<HTMLDivElement>(null);
    const view = useRef<EditorView>(null);
    const [initial] = useState(value);
    const [empty] = useState(hint ?? 'Escribe SQL. Ctrl+Enter ejecuta la selección, o todo.');
    const [languages] = useState(() => new Compartment());
    const [themes] = useState(() => new Compartment());
    const dark = useDark();

    const changed = useEffectEvent((text: string) => onChange(text));
    const run = useEffectEvent(() => onRun());

    useEffect(() => {
        if (!host.current) {
            return;
        }

        const editor = new EditorView({
            parent: host.current,
            state: EditorState.create({
                doc: initial,
                extensions: [
                    Prec.highest(
                        keymap.of([
                            {
                                key: 'Mod-Enter',
                                run: () => {
                                    run();

                                    return true;
                                },
                            },
                        ]),
                    ),
                    basicSetup,
                    keymap.of([indentWithTab]),
                    placeholder(empty),
                    // Out of the editor's box, which would clip the completions of a short one.
                    tooltips({ parent: document.body }),
                    EditorView.contentAttributes.of({ 'aria-label': 'Editor SQL' }),
                    EditorView.updateListener.of((update) => {
                        if (update.docChanged) {
                            changed(update.state.doc.toString());
                        }
                    }),
                    layout,
                    languages.of([]),
                    themes.of([]),
                ],
            }),
        });

        view.current = editor;

        return () => {
            view.current = null;
            editor.destroy();
        };
    }, [initial, empty, languages, themes]);

    useEffect(() => {
        view.current?.dispatch({ effects: languages.reconfigure(language(completion, defaultSchema)) });
    }, [languages, completion, defaultSchema]);

    useEffect(() => {
        view.current?.dispatch({ effects: themes.reconfigure(dark ? oneDark : []) });
    }, [themes, dark]);

    useImperativeHandle(ref, () => ({
        target() {
            const state = view.current?.state;

            if (!state) {
                return { sql: '', from: 0 };
            }

            const { from, to } = state.selection.main;

            return from === to ? { sql: state.doc.toString(), from: 0 } : { sql: state.sliceDoc(from, to), from };
        },
        format() {
            const editor = view.current;

            if (!editor) {
                return true;
            }

            const selection = editor.state.selection.main;
            const [from, to] = selection.empty ? [0, editor.state.doc.length] : [selection.from, selection.to];

            try {
                const laidOut = format(editor.state.sliceDoc(from, to), {
                    language: 'postgresql',
                    keywordCase: 'upper',
                    tabWidth: 4,
                });

                editor.dispatch({ changes: { from, to, insert: laidOut } });

                return true;
            } catch {
                return false;
            }
        },
        replace(text) {
            const editor = view.current;

            if (editor) {
                editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: text } });
                editor.focus();
            }
        },
        goTo(offset) {
            const editor = view.current;

            if (editor) {
                const anchor = Math.min(offset, editor.state.doc.length);

                editor.dispatch({ selection: { anchor }, scrollIntoView: true });
                editor.focus();
            }
        },
    }));

    return <div ref={host} className="h-full" />;
}
