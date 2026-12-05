import { useEffect, useRef, type ClipboardEvent, type DragEvent, type KeyboardEvent } from "react";
import {
  applyMarkToRange,
  charBefore,
  clearMarksInRange,
  docToHtml,
  htmlToDoc,
  insertSilenceAt,
  parseDoc,
  replaceRange,
  serializeDoc,
  type CuePayload,
  type DocNode,
} from "../harness/cues";
import { translate } from "../i18n";
import { getEditorOffsets, setEditorOffsets } from "../lib/editorSelection";
import { useAppStore } from "../store/useAppStore";

type Props = {
  value: string;
  onChange: (next: string) => void;
};

type Range = { start: number; end: number };
type Snapshot = { doc: string; sel: Range };

/** Typing within this window is one undo step. */
const TYPING_GROUP_MS = 900;
const HISTORY_LIMIT = 200;

function sameDraft(a: string, b: string): boolean {
  return serializeDoc(parseDoc(a)) === serializeDoc(parseDoc(b));
}

/** Plain text from the clipboard / a drop, with Windows line endings fixed. */
function plainText(data: DataTransfer | null): string {
  return (data?.getData("text/plain") ?? "").replace(/\r\n?/g, "\n");
}

/**
 * The script editor. The DOM is a view of a small document model
 * (harness/cues.ts); every structural edit goes through the model so line
 * breaks, cues and the undo history stay in step with what is shown.
 */
export function ScriptLinearEditor({ value, onChange }: Props) {
  const settings = useAppStore((state) => state.settings);
  const pendingCue = useAppStore((state) => state.pendingCue);
  const clearPendingCue = useAppStore((state) => state.clearPendingCue);
  const pendingInsert = useAppStore((state) => state.pendingInsert);
  const clearPendingInsert = useAppStore((state) => state.clearPendingInsert);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  const rootRef = useRef<HTMLDivElement>(null);
  const docRef = useRef<DocNode[]>(parseDoc(value));
  const composing = useRef(false);
  const selectionRef = useRef<Range>({ start: 0, end: 0 });
  const history = useRef<{ past: Snapshot[]; future: Snapshot[]; lastTyping: number }>({
    past: [],
    future: [],
    lastTyping: 0,
  });

  const paint = (nodes: DocNode[], restore?: Range) => {
    const root = rootRef.current;
    if (!root) return;
    docRef.current = nodes;
    // Setting innerHTML does not fire "input", so no guard is needed here.
    root.innerHTML = docToHtml(nodes);
    if (restore) {
      selectionRef.current = restore;
      if (document.activeElement === root) setEditorOffsets(root, restore.start, restore.end);
    }
  };

  const snapshot = (): Snapshot => ({
    doc: serializeDoc(docRef.current),
    sel: { ...selectionRef.current },
  });

  /** Save the current state as an undo step. `typing` groups keystrokes. */
  const record = (typing = false) => {
    const h = history.current;
    const now = Date.now();
    if (typing && now - h.lastTyping < TYPING_GROUP_MS) {
      h.lastTyping = now;
      return;
    }
    const snap = snapshot();
    if (h.past[h.past.length - 1]?.doc !== snap.doc) {
      h.past.push(snap);
      if (h.past.length > HISTORY_LIMIT) h.past.shift();
    }
    h.future = [];
    h.lastTyping = typing ? now : 0;
  };

  const restoreSnapshot = (snap: Snapshot) => {
    paint(parseDoc(snap.doc), snap.sel);
    onChange(snap.doc);
  };

  const undo = () => {
    const h = history.current;
    const prev = h.past.pop();
    if (!prev) return;
    h.future.push(snapshot());
    h.lastTyping = 0;
    restoreSnapshot(prev);
  };

  const redo = () => {
    const h = history.current;
    const next = h.future.pop();
    if (!next) return;
    h.past.push(snapshot());
    h.lastTyping = 0;
    restoreSnapshot(next);
  };

  const commit = (nodes: DocNode[], restore?: Range) => {
    record();
    paint(nodes, restore);
    onChange(serializeDoc(nodes));
  };

  const liveSelection = (): Range => {
    const root = rootRef.current;
    const live = root ? getEditorOffsets(root) : null;
    if (live) selectionRef.current = live;
    return selectionRef.current;
  };

  /** Replace the selection with plain text and put the caret after it. */
  const insertPlain = (text: string, range: Range = liveSelection()) => {
    if (!text) return;
    const next = replaceRange(docRef.current, range.start, range.end, text);
    const caret = range.start + text.length;
    commit(next, { start: caret, end: caret });
  };

  // External changes (Clear, upload, history) repaint and are undoable.
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    if (sameDraft(serializeDoc(docRef.current), value)) return;
    record();
    const nodes = parseDoc(value);
    const end = Math.min(selectionRef.current.end, value.length);
    paint(nodes, { start: end, end });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value]);

  useEffect(() => {
    const root = rootRef.current;
    if (!root || root.childNodes.length > 0) return;
    root.innerHTML = docToHtml(docRef.current);
  }, []);

  useEffect(() => {
    if (!pendingCue) return;
    applyCue(pendingCue);
    clearPendingCue();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingCue, clearPendingCue]);

  // Dictated text lands at the caret (or the last caret before focus moved).
  useEffect(() => {
    if (pendingInsert == null) return;
    const range = selectionRef.current;
    const text = pendingInsert.trim();
    clearPendingInsert();
    if (!text) return;
    const before = charBefore(docRef.current, range.start);
    const spaced = before && !/\s/.test(before) ? ` ${text}` : text;
    insertPlain(spaced, range);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingInsert, clearPendingInsert]);

  // Native beforeinput: Enter, the Edit menu's Undo/Redo, and undo grouping.
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const onBeforeInput = (event: InputEvent) => {
      if (event.isComposing || composing.current) return;
      switch (event.inputType) {
        case "historyUndo":
          event.preventDefault();
          undo();
          return;
        case "historyRedo":
          event.preventDefault();
          redo();
          return;
        case "insertParagraph":
        case "insertLineBreak":
          // Browsers would add a <div>; keep lines as "\n" in the model.
          event.preventDefault();
          insertPlain("\n");
          return;
        case "insertFromPaste":
        case "insertFromDrop":
          return; // handled by onPaste / onDrop
        default:
          record(event.inputType.startsWith("insert") || event.inputType.startsWith("delete"));
      }
    };
    root.addEventListener("beforeinput", onBeforeInput);
    return () => root.removeEventListener("beforeinput", onBeforeInput);
  });

  const rememberSelection = () => {
    const root = rootRef.current;
    if (!root) return;
    const offsets = getEditorOffsets(root);
    if (offsets) selectionRef.current = offsets;
  };

  const applyCue = (payload: CuePayload) => {
    const root = rootRef.current;
    if (!root) return;
    const { start, end } = liveSelection();

    if (payload.type === "silence") {
      const at = end;
      commit(insertSilenceAt(docRef.current, at, payload.tag), { start: at + 1, end: at + 1 });
      return;
    }

    if (start === end) {
      setNotice(t("cues.selectFirst"));
      return;
    }

    commit(applyMarkToRange(docRef.current, start, end, payload), { start, end });
  };

  const syncFromDom = () => {
    if (composing.current) return;
    const root = rootRef.current;
    if (!root) return;
    const nodes = htmlToDoc(root);
    docRef.current = nodes;
    rememberSelection();
    onChange(serializeDoc(nodes));
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.nativeEvent.isComposing) return;
    const mod = event.metaKey || event.ctrlKey;
    if (!mod) return;
    const key = event.key.toLowerCase();
    if (key === "z") {
      event.preventDefault();
      if (event.shiftKey) redo();
      else undo();
      return;
    }
    if (key === "y" && event.ctrlKey) {
      event.preventDefault();
      redo();
      return;
    }
    if (event.key === "\\") {
      event.preventDefault();
      const { start, end } = liveSelection();
      if (start === end) return;
      commit(clearMarksInRange(docRef.current, start, end), { start, end });
    }
  };

  // Paste and drop are plain text only: no fonts, colours or <div>s from
  // Word, PDFs or web pages leak into the script.
  const onPaste = (event: ClipboardEvent<HTMLDivElement>) => {
    event.preventDefault();
    insertPlain(plainText(event.clipboardData));
  };

  const onDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    const text = plainText(event.dataTransfer);
    if (!text) return;
    const root = rootRef.current;
    const caret = document.caretRangeFromPoint?.(event.clientX, event.clientY);
    if (root && caret) {
      const selection = window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(caret);
    }
    root?.focus();
    insertPlain(text);
  };

  return (
    <div
      ref={rootRef}
      className="ks-script-editor min-h-[220px] w-full flex-1 overflow-y-auto whitespace-pre-wrap break-words px-1 py-1 text-[17px] leading-8 text-parchment outline-none"
      contentEditable
      role="textbox"
      aria-multiline="true"
      aria-label={t("editor.placeholder")}
      data-placeholder={t("editor.placeholder")}
      spellCheck={false}
      suppressContentEditableWarning
      onInput={syncFromDom}
      onCompositionStart={() => {
        composing.current = true;
        record();
      }}
      onCompositionEnd={() => {
        composing.current = false;
        syncFromDom();
      }}
      onPaste={onPaste}
      onDrop={onDrop}
      onKeyUp={rememberSelection}
      onMouseUp={rememberSelection}
      onKeyDown={onKeyDown}
      onBlur={rememberSelection}
    />
  );
}
