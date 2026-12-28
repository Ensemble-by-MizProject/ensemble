import { replaceDocument, searchDocument, type ReplaceRequest, type SearchDocument, type SearchEdit } from "./projectSearch";

const edits: SearchEdit[] = [];
let count = 0;

self.onmessage = (event: MessageEvent<SearchDocument | ReplaceRequest | { activeId: string }>) => {
  const request = event.data;
  if ("activeId" in request) {
    const payload = new TextEncoder().encode(JSON.stringify({ activeId: request.activeId, edits }));
    self.postMessage({ payload, count, documents: edits.length }, { transfer: [payload.buffer] });
  } else if ("replacement" in request) {
    try {
      const result = replaceDocument(request);
      if (result.edit.before !== result.edit.after) {
        edits.push(result.edit);
        count += result.count;
      }
      self.postMessage(true);
    } catch {
      self.postMessage(false);
    }
  } else {
    self.postMessage(searchDocument(request));
  }
};
