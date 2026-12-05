/**
 * Character offsets inside the script editor. They must match the document
 * model in harness/cues.ts: a silence glyph counts as 1 and so does a <br>
 * (it is a "\n" in the model). The trailing sentinel <br> counts as 0.
 */

/** Elements that stand for exactly one model character. */
function isAtom(node: Node): boolean {
  if (node.nodeType !== Node.ELEMENT_NODE) return false;
  const el = node as HTMLElement;
  if (el.dataset.silence) return true;
  return el.tagName === "BR" && !el.dataset.sentinel;
}

export function getEditorOffsets(root: HTMLElement): { start: number; end: number } | null {
  const selection = window.getSelection();
  if (!selection || selection.rangeCount === 0) return null;
  const range = selection.getRangeAt(0);
  if (!root.contains(range.commonAncestorContainer)) return null;
  const start = offsetFromRoot(root, range.startContainer, range.startOffset);
  const end = offsetFromRoot(root, range.endContainer, range.endOffset);
  if (start == null || end == null) return null;
  return { start: Math.min(start, end), end: Math.max(start, end) };
}

export function setEditorOffsets(root: HTMLElement, start: number, end: number): void {
  const selection = window.getSelection();
  if (!selection) return;
  const a = pointFromOffset(root, start);
  const b = pointFromOffset(root, end);
  if (!a || !b) return;
  const range = document.createRange();
  range.setStart(a.node, a.offset);
  range.setEnd(b.node, b.offset);
  selection.removeAllRanges();
  selection.addRange(range);
}

function offsetFromRoot(root: HTMLElement, target: Node, targetOffset: number): number | null {
  let total = 0;
  const walk = (node: Node): boolean => {
    if (node === target) {
      if (node.nodeType === Node.TEXT_NODE) {
        total += targetOffset;
        return true;
      }
      // Element caret: count completed child slices
      const children = Array.from(node.childNodes);
      for (let i = 0; i < targetOffset && i < children.length; i += 1) {
        total += nodeLength(children[i]!);
      }
      return true;
    }
    if (node.nodeType === Node.TEXT_NODE) {
      total += node.textContent?.length ?? 0;
      return false;
    }
    if (node.nodeType === Node.ELEMENT_NODE) {
      if (isAtom(node)) {
        total += 1;
        return false;
      }
      for (const child of Array.from(node.childNodes)) {
        if (walk(child)) return true;
      }
    }
    return false;
  };
  for (const child of Array.from(root.childNodes)) {
    if (walk(child)) return total;
  }
  return total;
}

function nodeLength(node: Node): number {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent?.length ?? 0;
  if (node.nodeType === Node.ELEMENT_NODE) {
    if (isAtom(node)) return 1;
    let sum = 0;
    for (const child of Array.from(node.childNodes)) sum += nodeLength(child);
    return sum;
  }
  return 0;
}

function pointFromOffset(
  root: HTMLElement,
  offset: number,
): { node: Node; offset: number } | null {
  let remaining = Math.max(0, offset);
  const walk = (node: Node): { node: Node; offset: number } | null => {
    if (node.nodeType === Node.TEXT_NODE) {
      const len = node.textContent?.length ?? 0;
      if (remaining <= len) return { node, offset: remaining };
      remaining -= len;
      return null;
    }
    if (node.nodeType === Node.ELEMENT_NODE) {
      if (isAtom(node)) {
        if (remaining === 0) {
          const parent = node.parentNode ?? root;
          return { node: parent, offset: indexOf(parent, node) };
        }
        remaining -= 1;
        if (remaining === 0) {
          const parent = node.parentNode ?? root;
          return { node: parent, offset: indexOf(parent, node) + 1 };
        }
        return null;
      }
      for (const child of Array.from(node.childNodes)) {
        const hit = walk(child);
        if (hit) return hit;
      }
    }
    return null;
  };
  for (const child of Array.from(root.childNodes)) {
    const hit = walk(child);
    if (hit) return hit;
  }
  return { node: root, offset: root.childNodes.length };
}

function indexOf(parent: Node, child: Node): number {
  return Array.from(parent.childNodes).indexOf(child as ChildNode);
}
