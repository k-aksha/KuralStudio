import { useEffect, useRef, useState } from "react";
import {
  ensureEditableTokens,
  insertCueIntoTokens,
  parseTokens,
  readCuePayload,
  removeToken,
  serializeTokens,
  splitTextTokenAt,
  type CuePayload,
  type ScriptToken,
} from "../harness/cues";
import { translate, type Language } from "../i18n";
import { useAppStore } from "../store/useAppStore";
import { CueChip } from "./CueChip";

type Props = {
  value: string;
  onChange: (next: string) => void;
};

function sameDraft(a: string, b: string): boolean {
  return a === b || a.trimEnd() === b.trimEnd();
}

export function ScriptLinearEditor({ value, onChange }: Props) {
  const settings = useAppStore((state) => state.settings);
  const setCueInsertAt = useAppStore((state) => state.setCueInsertAt);
  const cueInsertAt = useAppStore((state) => state.cueInsertAt);
  const pendingCue = useAppStore((state) => state.pendingCue);
  const clearPendingCue = useAppStore((state) => state.clearPendingCue);
  const language = settings?.uiLanguage ?? "en";
  const [tokens, setTokens] = useState<ScriptToken[]>(() =>
    ensureEditableTokens(parseTokens(value)),
  );
  const [dropIndex, setDropIndex] = useState<number | null>(null);
  const tokensRef = useRef(tokens);
  const activeTextId = useRef<string | null>(null);
  const caretRef = useRef(0);
  const inputRefs = useRef<Record<string, HTMLInputElement | null>>({});
  const cueInsertAtRef = useRef(cueInsertAt);

  tokensRef.current = tokens;
  cueInsertAtRef.current = cueInsertAt;

  // Re-sync only when draft changes from outside (upload / clear).
  useEffect(() => {
    const local = serializeTokens(tokensRef.current);
    if (sameDraft(local, value)) return;
    const next = ensureEditableTokens(parseTokens(value));
    setTokens(next);
    tokensRef.current = next;
  }, [value]);

  useEffect(() => {
    if (!pendingCue) return;
    const at = cueInsertAtRef.current ?? tokensRef.current.length;
    insertAt(at, pendingCue);
    clearPendingCue();
    // insertAt is stable enough for this effect; we intentionally run on pendingCue only.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingCue, clearPendingCue]);

  const commit = (next: ScriptToken[], focusTextId?: string, caret?: number) => {
    const editable = ensureEditableTokens(next);
    setTokens(editable);
    tokensRef.current = editable;
    onChange(serializeTokens(editable));
    if (focusTextId) {
      requestAnimationFrame(() => {
        const node = inputRefs.current[focusTextId];
        if (!node) return;
        node.focus();
        const at = Math.min(caret ?? node.value.length, node.value.length);
        node.setSelectionRange(at, at);
      });
    }
  };

  const insertAt = (index: number, payload: CuePayload) => {
    // Prefer splitting the focused text field at the caret so chips sit in-line.
    if (activeTextId.current) {
      const focused = tokensRef.current.find((token) => token.id === activeTextId.current);
      if (focused?.kind === "text") {
        const next = splitTextTokenAt(
          tokensRef.current,
          focused.id,
          caretRef.current,
          payload,
        );
        const focusId =
          next.find((token, tokenIndex) => {
            const previous = next[tokenIndex - 1];
            return (
              token.kind === "text" &&
              previous?.kind === "cue" &&
              previous.tag === payload.tag
            );
          })?.id ?? next.find((token) => token.kind === "text")?.id;
        setCueInsertAt(index);
        commit(next, focusId, 0);
        setDropIndex(null);
        return;
      }
    }
    const next = insertCueIntoTokens(tokensRef.current, index, payload);
    const focusId = next[Math.min(index + 1, next.length - 1)]?.id;
    setCueInsertAt(index);
    commit(next, focusId && next.find((t) => t.id === focusId)?.kind === "text" ? focusId : undefined, 0);
    setDropIndex(null);
  };

  const updateText = (id: string, text: string, caret: number) => {
    activeTextId.current = id;
    caretRef.current = caret;
    const index = tokensRef.current.findIndex((token) => token.id === id);
    if (index >= 0) setCueInsertAt(index + 1);
    const next = tokensRef.current.map((token) =>
      token.id === id && token.kind === "text" ? { ...token, text } : token,
    );
    // Keep the same text-token ids so React does not remount the input mid-keystroke.
    setTokens(next);
    tokensRef.current = next;
    onChange(serializeTokens(next));
    requestAnimationFrame(() => {
      const node = inputRefs.current[id];
      if (!node) return;
      const at = Math.min(caret, node.value.length);
      node.setSelectionRange(at, at);
    });
  };

  return (
    <div
      className="flex min-h-[16rem] flex-1 flex-col overflow-y-auto rounded-card border border-white/[0.06] bg-panel px-4 py-4"
      onDragOver={(event) => {
        event.preventDefault();
        if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
      }}
      onDrop={(event) => {
        event.preventDefault();
        const payload = readCuePayload(event);
        if (!payload) return;
        insertAt(dropIndex ?? tokens.length, payload);
      }}
    >
      <div className="flex flex-wrap items-center gap-x-1 gap-y-2 content-start">
        <Gap
          active={dropIndex === 0}
          language={language}
          onActivate={() => {
            setDropIndex(0);
            setCueInsertAt(0);
            activeTextId.current = null;
          }}
          onInsert={(payload) => insertAt(0, payload)}
        />

        {tokens.map((token, index) => (
          <div key={token.id} className="contents">
            {token.kind === "cue" ? (
              <CueChip
                cueType={token.cueType}
                tag={token.tag}
                language={language}
                removable
                onRemove={() => commit(removeToken(tokensRef.current, token.id))}
              />
            ) : (
              <AutoText
                id={token.id}
                value={token.text}
                placeholder={
                  index === 0 && token.text.length === 0
                    ? translate(language, "editor.placeholder")
                    : ""
                }
                inputRef={(node) => {
                  inputRefs.current[token.id] = node;
                }}
                onFocus={(caret) => {
                  activeTextId.current = token.id;
                  caretRef.current = caret;
                  setCueInsertAt(index + 1);
                  setDropIndex(index + 1);
                }}
                onChange={(text, caret) => updateText(token.id, text, caret)}
                onCaret={(caret) => {
                  caretRef.current = caret;
                  setCueInsertAt(index + 1);
                }}
              />
            )}
            <Gap
              active={dropIndex === index + 1}
              language={language}
              onActivate={() => {
                setDropIndex(index + 1);
                setCueInsertAt(index + 1);
                activeTextId.current = null;
              }}
              onInsert={(payload) => insertAt(index + 1, payload)}
            />
          </div>
        ))}
      </div>
    </div>
  );
}

function AutoText({
  id,
  value,
  placeholder,
  inputRef,
  onFocus,
  onChange,
  onCaret,
}: {
  id: string;
  value: string;
  placeholder: string;
  inputRef: (node: HTMLInputElement | null) => void;
  onFocus: (caret: number) => void;
  onChange: (text: string, caret: number) => void;
  onCaret: (caret: number) => void;
}) {
  const widthCh = Math.max(placeholder && !value ? placeholder.length : 1, value.length + 1);

  return (
    <input
      ref={inputRef}
      data-token-id={id}
      value={value}
      placeholder={placeholder}
      spellCheck={false}
      onFocus={(event) => onFocus(event.currentTarget.selectionStart ?? value.length)}
      onSelect={(event) => onCaret(event.currentTarget.selectionStart ?? value.length)}
      onKeyUp={(event) => onCaret(event.currentTarget.selectionStart ?? value.length)}
      onClick={(event) => onCaret(event.currentTarget.selectionStart ?? value.length)}
      onChange={(event) => {
        const caret = event.currentTarget.selectionStart ?? event.target.value.length;
        onChange(event.target.value, caret);
      }}
      className="max-w-full bg-transparent text-xl leading-relaxed text-parchment outline-none placeholder:text-muted/40"
      style={{ width: `${widthCh}ch`, minWidth: "1ch" }}
    />
  );
}

function Gap({
  active,
  language,
  onActivate,
  onInsert,
}: {
  active: boolean;
  language: Language;
  onActivate: () => void;
  onInsert: (payload: CuePayload) => void;
}) {
  return (
    <span
      className={`inline-flex h-7 shrink-0 items-center justify-center rounded-pill transition ${
        active
          ? "w-20 border border-dashed border-gold bg-gold/15 px-2 text-gold"
          : "w-1.5 hover:w-3 hover:bg-white/10"
      }`}
      onDragEnter={(event) => {
        event.preventDefault();
        onActivate();
      }}
      onDragOver={(event) => {
        event.preventDefault();
        onActivate();
      }}
      onDrop={(event) => {
        event.preventDefault();
        event.stopPropagation();
        const payload = readCuePayload(event);
        if (payload) onInsert(payload);
      }}
      onClick={onActivate}
    >
      {active ? (
        <span className="truncate text-[9px] font-medium uppercase tracking-[0.12em]">
          {translate(language, "cues.insertHere")}
        </span>
      ) : null}
    </span>
  );
}
