import { useEffect, useRef, type KeyboardEvent } from "react";
import {
  applyMarkToRange,
  clearMarksInRange,
  docToHtml,
  htmlToDoc,
  insertSilenceAt,
  parseDoc,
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

function sameDraft(a: string, b: string): boolean {
  return serializeDoc(parseDoc(a)) === serializeDoc(parseDoc(b));
}

export function ScriptLinearEditor({ value, onChange }: Props) {
  const settings = useAppStore((state) => state.settings);
  const pendingCue = useAppStore((state) => state.pendingCue);
  const clearPendingCue = useAppStore((state) => state.clearPendingCue);
  const setNotice = useAppStore((state) => state.setNotice);
  const language = settings?.uiLanguage ?? "en";
  const t = (path: string) => translate(language, path);

  const rootRef = useRef<HTMLDivElement>(null);
  const docRef = useRef<DocNode[]>(parseDoc(value));
  const suppressInput = useRef(false);
  const selectionRef = useRef<{ start: number; end: number }>({ start: 0, end: 0 });

  const paint = (nodes: DocNode[], restore?: { start: number; end: number }) => {
    const root = rootRef.current;
    if (!root) return;
    docRef.current = nodes;
    suppressInput.current = true;
    root.innerHTML = docToHtml(nodes);
    requestAnimationFrame(() => {
      if (restore) setEditorOffsets(root, restore.start, restore.end);
      suppressInput.current = false;
    });
  };

  const commit = (nodes: DocNode[], restore?: { start: number; end: number }) => {
    paint(nodes, restore);
    onChange(serializeDoc(nodes));
  };

  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    if (sameDraft(serializeDoc(docRef.current), value)) return;
    const nodes = parseDoc(value);
    docRef.current = nodes;
    suppressInput.current = true;
    root.innerHTML = docToHtml(nodes);
    suppressInput.current = false;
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

  const rememberSelection = () => {
    const root = rootRef.current;
    if (!root) return;
    const offsets = getEditorOffsets(root);
    if (offsets) selectionRef.current = offsets;
  };

  const applyCue = (payload: CuePayload) => {
    const root = rootRef.current;
    if (!root) return;
    const live = getEditorOffsets(root) ?? selectionRef.current;
    selectionRef.current = live;
    const { start, end } = live;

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

  const onInput = () => {
    if (suppressInput.current) return;
    const root = rootRef.current;
    if (!root) return;
    const nodes = htmlToDoc(root);
    docRef.current = nodes;
    onChange(serializeDoc(nodes));
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if ((event.metaKey || event.ctrlKey) && event.key === "\\") {
      event.preventDefault();
      rememberSelection();
      const { start, end } = selectionRef.current;
      if (start === end) return;
      commit(clearMarksInRange(docRef.current, start, end), { start, end });
    }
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
      suppressContentEditableWarning
      onInput={onInput}
      onKeyUp={rememberSelection}
      onMouseUp={rememberSelection}
      onKeyDown={onKeyDown}
      onBlur={rememberSelection}
    />
  );
}
