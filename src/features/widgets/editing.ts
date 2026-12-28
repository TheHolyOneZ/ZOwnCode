import { create } from "zustand";
import type { OwnId } from "@/lib/arrange";

interface Editing {
  open: boolean;
  id?: OwnId;
  done?: (id: OwnId) => void;
}

export const useEditing = create<Editing>()(() => ({ open: false }));

export const editWidget = (id: OwnId) => useEditing.setState({ open: true, id, done: undefined });
export const makeWidget = (done: (id: OwnId) => void) =>
  useEditing.setState({ open: true, id: undefined, done });
