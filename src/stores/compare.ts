import { toast } from "sonner";
import { errorMessage, ipc } from "@/lib/ipc";
import { findModel } from "@/lib/models";
import { fitting } from "@/lib/modes";
import type { Chat, FileInput, ImageInput, ModelInfo, ModelRef } from "@/lib/types";
import { type Draft, useChats } from "./chats";
import { patiently, useCopies } from "./copies";
import { NEW_CHAT, useDrafts } from "./drafts";
import { useUi } from "./ui";

export interface Compare {
  id: string;
  ask: string;
  chatIds: string[];
  at: number;
}

export const MOST_SIDES = 4;
const KEPT = 40;

const same = (a: ModelRef, b: ModelRef) => a.providerId === b.providerId && a.modelId === b.modelId;

export function rivalFor(models: ModelInfo[], taken: ModelRef[]): ModelRef | undefined {
  const free = models.filter((m) => m.caps.tools && !taken.some((t) => same(t, m)));
  const kinds = new Set(taken.map((t) => findModel(models, t)?.providerKind));
  const pick =
    free.find((m) => m.favorite && !kinds.has(m.providerKind)) ??
    free.find((m) => !kinds.has(m.providerKind)) ??
    free.find((m) => m.favorite) ??
    free[0];
  return pick && { providerId: pick.providerId, modelId: pick.modelId };
}

export const compareOf = (list: Compare[], chatId: string | null | undefined) =>
  chatId ? list.find((c) => c.chatIds.includes(chatId)) : undefined;

export function openCompare(id: string) {
  useUi.setState({ compareId: id });
  useUi.getState().setView("compare");
}

export async function startCompare(
  text: string,
  draft: Draft,
  attached: { images: ImageInput[]; files?: FileInput[] },
): Promise<boolean> {
  const models = [draft.model, ...(draft.rivals ?? [])].filter((m): m is ModelRef => !!m);
  const known = useChats.getState().models;
  const apart = draft.projectIds.length > 0 && draft.mode !== "ask";
  if (apart) {
    const problem = await ipc.ownCopyProblem(draft.projectIds).catch(errorMessage);
    if (problem) {
      toast.error(problem, {
        description:
          "To compare, each model needs its own copy of the project. Ask mode works without.",
      });
      return false;
    }
  }
  const made: Chat[] = [];
  try {
    await patiently(
      "Copying the project for each model",
      (async () => {
        for (const model of models) {
          const info = findModel(known, model);
          const effort =
            info && info.efforts.length > 0 && !info.efforts.includes(draft.effort)
              ? (info.efforts.at(-1) ?? draft.effort)
              : draft.effort;
          made.push(
            await ipc.createChat({
              model,
              effort,
              approvalMode: draft.approvalMode,
              mode: fitting(draft.mode, info?.providerKind),
              architectConfig: draft.architectConfig,
              projectIds: draft.projectIds,
              ownCopy: apart ? `${text} ${info?.label ?? model.modelId}` : undefined,
              media: false,
            }),
          );
        }
      })(),
    );
  } catch (e) {
    toast.error(errorMessage(e));
    await ipc.deleteChats(made.map((c) => c.id)).catch(() => {});
    return false;
  }
  if (apart) await useCopies.getState().load();
  const compare: Compare = {
    id: made[0].id,
    ask: text,
    chatIds: made.map((c) => c.id),
    at: Date.now(),
  };
  useChats.setState((s) => ({
    chats: [...made, ...s.chats],
    messages: { ...s.messages, ...Object.fromEntries(made.map((c) => [c.id, []])) },
    draft: { ...s.draft, rivals: undefined },
  }));
  useUi.setState((s) => ({ compares: [compare, ...s.compares].slice(0, KEPT) }));
  useDrafts.getState().setText(NEW_CHAT, "");
  openCompare(compare.id);
  await Promise.all(made.map((c) => tellOne(c.id, text, attached)));
  return true;
}

const tellOne = (
  chatId: string,
  text: string,
  { images, files }: { images: ImageInput[]; files?: FileInput[] },
) =>
  ipc
    .sendMessage(chatId, { text, images, files: files?.length ? files : undefined })
    .catch((e) => void toast.error(errorMessage(e)));

export function tellAll(compare: Compare, text: string) {
  const { chats, queue } = useChats.getState();
  for (const id of compare.chatIds) {
    const status = chats.find((c) => c.id === id)?.status;
    if (status === "running" || status === "waiting") queue(id, { text, images: [], files: [] });
    else void tellOne(id, text, { images: [] });
  }
}

const forget = (id: string) =>
  useUi.setState((s) => ({ compares: s.compares.filter((c) => c.id !== id) }));

export async function keepOne(compare: Compare, chatId: string) {
  const { chats, projects, archiveChats, selectChat } = useChats.getState();
  const chat = chats.find((c) => c.id === chatId);
  if (!chat) return;
  const copies = useCopies.getState().byChat[chatId] ?? [];
  const others = compare.chatIds.filter((id) => id !== chatId && chats.some((c) => c.id === id));
  const show = () => {
    selectChat(chatId);
    useUi.getState().setView("chat");
  };
  if (copies.length > 0) {
    const moved = await useCopies.getState().bring(chatId);
    if (!moved) return;
    if (moved.conflicts.length > 0) {
      show();
      useUi.getState().showPanel("changes");
      toast.warning("The project changed in the same places", {
        description: "Nothing was brought over yet. Settle it here, then bring the changes over.",
      });
      return;
    }
    const name = projects.find((p) => p.id === chat.projectIds[0])?.name ?? "the project";
    toast.success(
      moved.files === 0
        ? `${name} already has these changes`
        : `Brought ${moved.files} ${moved.files === 1 ? "file" : "files"} into ${name}`,
      {
        duration: 10000,
        action: moved.files
          ? { label: "Undo", onClick: () => void useCopies.getState().undo(chatId) }
          : undefined,
      },
    );
  }
  forget(compare.id);
  show();
  if (others.length > 0) await archiveChats(others);
}

export const stopComparing = (compare: Compare) => {
  forget(compare.id);
  useChats.getState().selectChat(compare.chatIds[0]);
  useUi.getState().setView("chat");
};
