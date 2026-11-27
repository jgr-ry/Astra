// What the palette offers to do with text selected in another app (ADR 0022):
// pure, so what is asked of the AI is tested, not eyeballed. The instruction
// is what the chat shows as the question, and what the AI gets after the text.

import { inEveryLanguage, type Catalog } from "../shared/i18n";

export type SelectionActionId = "summarize" | "translate" | "improve" | "explain";

export interface SelectionAction {
  id: SelectionActionId;
  label: string;
  /** Extra words that find it. */
  keywords: string;
  instruction: string;
  icon: string;
}

export const SELECTION_ACTIONS: SelectionActionId[] = ["summarize", "translate", "improve", "explain"];

const ICONS: Record<SelectionActionId, string> = {
  summarize: "M5 7h14M5 12h10M5 17h6",
  translate: "M4 6h9M8.5 4v2M6 6c0 4 3 7 6 8M11 6c-.5 3-2.5 6-6 8M13 20l4-9 4 9M14.5 17h5",
  improve: "M4 20l4-1 10-10-3-3L5 16l-1 4ZM14 7l3 3M19 3.5v3M17.5 5h3",
  explain: "M9 18h6M10 21h4M12 3a6 6 0 0 0-3.5 10.9c.6.5 1 1.2 1 2.1h5c0-.9.4-1.6 1-2.1A6 6 0 0 0 12 3Z",
};

/** A question of the user's own about the selection. */
export const ASK_ICON = "M5 5h14v10H9l-4 4ZM10 9.3a2 2 0 1 1 2.6 1.9c-.4.1-.6.4-.6.8M12 13.4h.01";

export function selectionActions(catalog: Catalog): SelectionAction[] {
  return SELECTION_ACTIONS.map((id) => ({
    id,
    label: catalog.t(`selection.${id}.label`),
    // In every language ASTRA speaks: "traducir" finds Translate on an English Windows.
    keywords: [catalog.t(`selection.${id}.keywords`), ...inEveryLanguage(`selection.${id}.keywords`)].filter((w, i, all) => all.indexOf(w) === i).join(" "),
    instruction: catalog.t(`selection.${id}.instruction`),
    icon: ICONS[id],
  }));
}
