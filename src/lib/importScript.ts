import { open } from "@tauri-apps/plugin-dialog";
import { readFile, readTextFile } from "@tauri-apps/plugin-fs";
import { getDocument, GlobalWorkerOptions } from "pdfjs-dist";
import pdfWorker from "pdfjs-dist/build/pdf.worker.min.mjs?url";

GlobalWorkerOptions.workerSrc = pdfWorker;

export async function pickAndReadScriptFile(): Promise<string | null> {
  const selected = await open({
    multiple: false,
    filters: [
      { name: "Script", extensions: ["txt", "md", "text", "pdf"] },
      { name: "PDF", extensions: ["pdf"] },
      { name: "Text", extensions: ["txt", "md", "text"] },
    ],
  });
  if (typeof selected !== "string") return null;
  const lower = selected.toLowerCase();
  if (lower.endsWith(".pdf")) {
    return extractPdfText(selected);
  }
  return readTextFile(selected);
}

async function extractPdfText(path: string): Promise<string> {
  const bytes = await readFile(path);
  const loadingTask = getDocument({ data: bytes });
  const pdf = await loadingTask.promise;
  const parts: string[] = [];
  for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber += 1) {
    const page = await pdf.getPage(pageNumber);
    const content = await page.getTextContent();
    const line = content.items
      .map((item) => ("str" in item ? item.str : ""))
      .join(" ")
      .replace(/\s+/g, " ")
      .trim();
    if (line) parts.push(line);
  }
  return parts.join("\n\n").trim();
}
